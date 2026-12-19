//! A self-contained market and broker for demo mode and tests. Nothing here touches a network.
//!
//! Prices follow a seeded random walk; market orders fill at the touch (ask for buys, bid for
//! sells); marketable limits fill, others rest until the price reaches them. Rules mirror the
//! paper broker where it matters to the desk: a single order may not cross a position through
//! zero, crypto cannot be shorted, `client_order_id` must be unique, and buying power is checked.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use rust_decimal::prelude::*;
use rust_decimal::Decimal;
use tokio::sync::{broadcast, mpsc};

use crate::symbols::guess_class;
use crate::types::*;
use crate::{Broker, BrokerError, Result, StreamHandle};

const START_CASH: i64 = 100_000;
const TICK: Duration = Duration::from_millis(400);

const UNIVERSE: &[(&str, &str, f64)] = &[
    ("AAPL", "Apple Inc.", 232.0),
    ("MSFT", "Microsoft Corporation", 448.0),
    ("NVDA", "NVIDIA Corporation", 141.0),
    ("TSLA", "Tesla, Inc.", 402.0),
    ("AMZN", "Amazon.com, Inc.", 221.0),
    ("META", "Meta Platforms, Inc.", 598.0),
    ("GOOGL", "Alphabet Inc. Class A", 191.0),
    ("AMD", "Advanced Micro Devices, Inc.", 121.0),
    ("SPY", "SPDR S&P 500 ETF Trust", 601.0),
    ("QQQ", "Invesco QQQ Trust", 522.0),
    ("BTC/USD", "Bitcoin", 95_400.0),
    ("ETH/USD", "Ethereum", 3_420.0),
    ("SOL/USD", "Solana", 198.0),
    ("DOGE/USD", "Dogecoin", 0.3512),
];

#[derive(Debug, Clone)]
struct Book {
    mid: f64,
    class: AssetClass,
    spread_bps: f64,
    vol: f64,
    bar: Option<Bar>,
    history: Vec<Bar>,
}

#[derive(Debug, Clone)]
struct Holding {
    qty: Decimal,
    avg: Decimal,
}

#[derive(Debug, Clone)]
enum SimEvent {
    Market(MarketEvent),
    Account(TradeUpdate),
}

struct State {
    rng: u64,
    now: DateTime<Utc>,
    books: HashMap<String, Book>,
    cash: Decimal,
    holdings: HashMap<String, Holding>,
    orders: Vec<Order>,
    last_equity: Decimal,
    watch: HashSet<String>,
    seq: u64,
}

pub struct Simulator {
    state: Arc<Mutex<State>>,
    events: broadcast::Sender<SimEvent>,
}

fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

fn to_dec(x: f64, dp: u32) -> Decimal {
    Decimal::from_f64(x).unwrap_or_default().round_dp(dp)
}

fn price_dp(class: AssetClass, mid: f64) -> u32 {
    if class == AssetClass::Crypto && mid < 10.0 {
        6
    } else if mid < 1.0 {
        4
    } else {
        2
    }
}

impl State {
    fn next(&mut self) -> f64 {
        // xorshift64*; good enough for a demo market, and reproducible from the seed.
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d);
        (v >> 11) as f64 / (1u64 << 53) as f64
    }

    fn gauss(&mut self) -> f64 {
        let u1 = self.next().max(1e-12);
        let u2 = self.next();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }

    fn book(&mut self, symbol: &str) -> &mut Book {
        if !self.books.contains_key(symbol) {
            let class = guess_class(symbol);
            let mid = UNIVERSE
                .iter()
                .find(|(s, _, _)| *s == symbol)
                .map(|(_, _, p)| *p)
                .unwrap_or_else(|| 10.0 + (hash(symbol) % 49_000) as f64 / 100.0);
            // Volatility per 400 ms tick: about 0.07 % a minute for stocks, twice that for crypto.
            let (spread_bps, vol) = if class == AssetClass::Crypto {
                (2.0, 0.00012)
            } else {
                (1.5, 0.00006)
            };
            self.books.insert(
                symbol.to_string(),
                Book {
                    mid,
                    class,
                    spread_bps,
                    vol,
                    bar: None,
                    history: Vec::new(),
                },
            );
        }
        self.books.get_mut(symbol).expect("just inserted")
    }

    fn quote(&mut self, symbol: &str) -> Quote {
        let now = self.now;
        let b = self.book(symbol);
        let half = b.mid * b.spread_bps / 20_000.0;
        let dp = price_dp(b.class, b.mid);
        let tick = Decimal::new(1, dp);
        let bid = to_dec(b.mid - half, dp);
        let mut ask = to_dec(b.mid + half, dp);
        if ask <= bid {
            ask = bid + tick;
        }
        Quote {
            symbol: symbol.to_string(),
            bid,
            ask,
            bid_size: Decimal::from(3),
            ask_size: Decimal::from(4),
            ts: now,
        }
    }

    fn equity(&mut self) -> Decimal {
        let mut e = self.cash;
        let syms: Vec<(String, Decimal)> = self
            .holdings
            .iter()
            .map(|(s, h)| (s.clone(), h.qty))
            .collect();
        for (s, q) in syms {
            let mid = to_dec(self.book(&s).mid, 6);
            e += q * mid;
        }
        e
    }

    /// Advance the market one step and return the events it produced.
    fn step(&mut self, dt: Duration) -> Vec<SimEvent> {
        self.now += chrono::Duration::from_std(dt).unwrap_or_default();
        let now = self.now;
        let watch: Vec<String> = self.watch.iter().cloned().collect();
        let mut out = Vec::new();
        for sym in watch {
            let z = self.gauss();
            let size = (self.next() * 40.0 + 1.0).round();
            let b = self.book(&sym);
            b.mid *= (b.vol * z).exp();
            let px = b.mid;
            let minute = now.timestamp() - now.timestamp() % 60;
            let mut closed = None;
            match &mut b.bar {
                Some(bar) if bar.t == minute => {
                    bar.h = bar.h.max(px);
                    bar.l = bar.l.min(px);
                    bar.c = px;
                    bar.v += size;
                }
                other => {
                    if let Some(done) = other.take() {
                        b.history.push(done.clone());
                        closed = Some(done);
                    }
                    *other = Some(Bar {
                        symbol: sym.clone(),
                        t: minute,
                        o: px,
                        h: px,
                        l: px,
                        c: px,
                        v: size,
                    });
                }
            }
            let live = b.bar.clone();
            let dp = price_dp(b.class, px);
            if let Some(done) = closed {
                out.push(SimEvent::Market(MarketEvent::Bar(done)));
            }
            if let Some(bar) = live {
                out.push(SimEvent::Market(MarketEvent::Bar(bar)));
            }
            let q = self.quote(&sym);
            out.push(SimEvent::Market(MarketEvent::Quote(q)));
            out.push(SimEvent::Market(MarketEvent::Trade(Trade {
                symbol: sym.clone(),
                price: to_dec(px, dp),
                size: Decimal::from_f64(size).unwrap_or_default(),
                ts: now,
            })));
        }
        out.extend(self.match_resting());
        out
    }

    fn match_resting(&mut self) -> Vec<SimEvent> {
        let mut out = Vec::new();
        let open: Vec<usize> = self
            .orders
            .iter()
            .enumerate()
            .filter(|(_, o)| o.status.is_open())
            .map(|(i, _)| i)
            .collect();
        for i in open {
            let (sym, side, limit) = {
                let o = &self.orders[i];
                (o.symbol.clone(), o.side, o.limit_price)
            };
            let q = self.quote(&sym);
            let touch = if side == Side::Buy { q.ask } else { q.bid };
            let fills = match limit {
                Some(l) => (side == Side::Buy && touch <= l) || (side == Side::Sell && touch >= l),
                None => true,
            };
            if fills {
                out.extend(self.fill(i, touch));
            }
        }
        out
    }

    fn fill(&mut self, i: usize, price: Decimal) -> Vec<SimEvent> {
        let now = self.now;
        let (sym, side, qty) = {
            let o = &self.orders[i];
            (o.symbol.clone(), o.side, o.qty - o.filled_qty)
        };
        let signed = if side == Side::Buy { qty } else { -qty };
        let h = self.holdings.entry(sym.clone()).or_insert(Holding {
            qty: Decimal::ZERO,
            avg: Decimal::ZERO,
        });
        let new_qty = h.qty + signed;
        if h.qty.is_zero() || (h.qty.is_sign_positive() == signed.is_sign_positive()) {
            // Opening or adding: weighted average entry.
            let total = h.qty.abs() + qty;
            h.avg = if total.is_zero() {
                price
            } else {
                (h.avg * h.qty.abs() + price * qty) / total
            };
        }
        h.qty = new_qty;
        if h.qty.is_zero() {
            self.holdings.remove(&sym);
        }
        self.cash -= signed * price;
        let o = &mut self.orders[i];
        o.filled_qty = o.qty;
        o.filled_avg_price = Some(price);
        o.status = OrderStatus::Filled;
        o.updated_at = now;
        let pos = self
            .holdings
            .get(&sym)
            .map(|h| h.qty)
            .unwrap_or(Decimal::ZERO);
        vec![SimEvent::Account(TradeUpdate {
            event: "fill".into(),
            order: self.orders[i].clone(),
            price: Some(price),
            qty: Some(qty),
            position_qty: Some(pos),
            at: now,
        })]
    }

    fn submit(&mut self, req: &OrderRequest) -> Result<(Order, Vec<SimEvent>)> {
        if self
            .orders
            .iter()
            .any(|o| o.client_order_id == req.client_order_id)
        {
            return Err(BrokerError::Rejected(
                "client_order_id must be unique".into(),
            ));
        }
        if req.qty <= Decimal::ZERO {
            return Err(BrokerError::Rejected("qty must be > 0".into()));
        }
        let class = guess_class(&req.symbol);
        let held = self
            .holdings
            .get(&req.symbol)
            .map(|h| h.qty)
            .unwrap_or(Decimal::ZERO);
        let signed = if req.side == Side::Buy {
            req.qty
        } else {
            -req.qty
        };
        let after = held + signed;
        if !held.is_zero()
            && !after.is_zero()
            && held.is_sign_positive() != after.is_sign_positive()
        {
            return Err(BrokerError::Rejected(format!(
                "order would cross the position through zero (held {held}, order {signed})"
            )));
        }
        if class == AssetClass::Crypto && after < Decimal::ZERO {
            return Err(BrokerError::Rejected("crypto cannot be sold short".into()));
        }
        if class == AssetClass::UsEquity
            && after < Decimal::ZERO
            && req.qty.fract() != Decimal::ZERO
        {
            return Err(BrokerError::Rejected(
                "fractional orders cannot be sold short".into(),
            ));
        }
        let q = self.quote(&req.symbol);
        let px = if req.side == Side::Buy { q.ask } else { q.bid };
        let opening = after.abs() > held.abs();
        let bp = self.equity()
            * if class == AssetClass::Crypto {
                Decimal::ONE
            } else {
                Decimal::TWO
            };
        let exposure: Decimal = self
            .holdings
            .iter()
            .filter(|(s, _)| **s != req.symbol)
            .map(|(_, h)| (h.qty * h.avg).abs())
            .sum::<Decimal>();
        if opening && exposure + after.abs() * px > bp {
            return Err(BrokerError::Rejected("insufficient buying power".into()));
        }
        self.seq += 1;
        let now = self.now;
        let order = Order {
            id: format!("sim-{}", self.seq),
            client_order_id: req.client_order_id.clone(),
            symbol: req.symbol.clone(),
            side: req.side,
            qty: req.qty,
            filled_qty: Decimal::ZERO,
            filled_avg_price: None,
            limit_price: req.limit_price,
            order_type: req.order_type,
            status: OrderStatus::New,
            created_at: now,
            updated_at: now,
        };
        self.orders.push(order.clone());
        let mut ev = vec![SimEvent::Account(TradeUpdate {
            event: "new".into(),
            order: order.clone(),
            price: None,
            qty: None,
            position_qty: Some(held),
            at: now,
        })];
        let i = self.orders.len() - 1;
        let fills = match (req.order_type, req.limit_price) {
            (OrderType::Market, _) => true,
            (OrderType::Limit, Some(l)) => {
                (req.side == Side::Buy && px <= l) || (req.side == Side::Sell && px >= l)
            }
            (OrderType::Limit, None) => {
                return Err(BrokerError::Rejected(
                    "limit order needs a limit price".into(),
                ))
            }
        };
        if fills {
            ev.extend(self.fill(i, px));
        }
        Ok((self.orders[i].clone(), ev))
    }
}

impl Simulator {
    /// A simulator seeded for reproducible prices; `start_ticking` makes it move in real time.
    pub fn new(seed: u64) -> Arc<Self> {
        let (events, _) = broadcast::channel(4096);
        let state = State {
            rng: seed | 1,
            now: Utc::now(),
            books: HashMap::new(),
            cash: Decimal::from(START_CASH),
            holdings: HashMap::new(),
            orders: Vec::new(),
            last_equity: Decimal::from(START_CASH),
            watch: HashSet::new(),
            seq: 0,
        };
        Arc::new(Self {
            state: Arc::new(Mutex::new(state)),
            events,
        })
    }

    /// Move the market every 400 ms. Requires a tokio runtime.
    pub fn start_ticking(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut t = tokio::time::interval(TICK);
            loop {
                t.tick().await;
                let Some(sim) = me.upgrade() else { return };
                sim.step(TICK);
            }
        });
    }

    /// Advance one step (tests drive the market by hand).
    pub fn step(&self, dt: Duration) {
        let evs = {
            let mut s = self.state.lock().expect("sim lock");
            s.now = s.now.max(Utc::now());
            s.step(dt)
        };
        for e in evs {
            let _ = self.events.send(e);
        }
    }

    pub fn watch(&self, symbol: &str) {
        self.state
            .lock()
            .expect("sim lock")
            .watch
            .insert(symbol.to_string());
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().expect("sim lock"))
    }
}

#[async_trait]
impl Broker for Simulator {
    fn name(&self) -> &'static str {
        "Simulator"
    }

    fn is_simulated(&self) -> bool {
        true
    }

    async fn account(&self) -> Result<Account> {
        Ok(self.with(|s| {
            let equity = s.equity();
            Account {
                id: "simulator".into(),
                status: "ACTIVE".into(),
                equity: equity.round_dp(2),
                last_equity: s.last_equity,
                cash: s.cash.round_dp(2),
                buying_power: (equity * Decimal::TWO).round_dp(2),
                shorting_enabled: true,
                pattern_day_trader: false,
                trading_blocked: false,
                paper: true,
            }
        }))
    }

    async fn clock(&self) -> Result<Clock> {
        let now = Utc::now();
        Ok(Clock {
            is_open: true,
            timestamp: now,
            next_open: now,
            next_close: now + chrono::Duration::hours(6),
        })
    }

    async fn positions(&self) -> Result<Vec<Position>> {
        Ok(self.with(|s| {
            let held: Vec<(String, Holding)> = s
                .holdings
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            held.into_iter()
                .map(|(sym, h)| {
                    let b = s.book(&sym).clone();
                    let px = to_dec(b.mid, price_dp(b.class, b.mid));
                    Position {
                        symbol: sym,
                        qty: h.qty,
                        avg_entry_price: h.avg.round_dp(6),
                        market_value: (h.qty * px).round_dp(2),
                        unrealized_pl: ((px - h.avg) * h.qty).round_dp(2),
                        current_price: px,
                        class: b.class,
                    }
                })
                .collect()
        }))
    }

    async fn open_orders(&self) -> Result<Vec<Order>> {
        Ok(self.with(|s| {
            s.orders
                .iter()
                .filter(|o| o.status.is_open())
                .cloned()
                .collect()
        }))
    }

    async fn recent_orders(&self, limit: usize) -> Result<Vec<Order>> {
        Ok(self.with(|s| s.orders.iter().rev().take(limit).cloned().collect()))
    }

    async fn submit(&self, req: &OrderRequest) -> Result<Order> {
        let (order, evs) = self.with(|s| s.submit(req))?;
        for e in evs {
            let _ = self.events.send(e);
        }
        Ok(order)
    }

    async fn order_by_client_id(&self, id: &str) -> Result<Option<Order>> {
        Ok(self.with(|s| s.orders.iter().find(|o| o.client_order_id == id).cloned()))
    }

    async fn cancel(&self, order_id: &str) -> Result<()> {
        let ev = self.with(|s| {
            let now = s.now;
            let o = s
                .orders
                .iter_mut()
                .find(|o| o.id == order_id && o.status.is_open())?;
            o.status = OrderStatus::Canceled;
            o.updated_at = now;
            Some(SimEvent::Account(TradeUpdate {
                event: "canceled".into(),
                order: o.clone(),
                price: None,
                qty: None,
                position_qty: None,
                at: now,
            }))
        });
        if let Some(e) = ev {
            let _ = self.events.send(e);
        }
        Ok(())
    }

    async fn close_position(&self, symbol: &str) -> Result<Option<Order>> {
        let held = self.with(|s| s.holdings.get(symbol).map(|h| h.qty));
        let Some(q) = held.filter(|q| !q.is_zero()) else {
            return Ok(None);
        };
        let req = OrderRequest {
            client_order_id: format!("close-{}-{}", symbol, uuid::Uuid::new_v4().simple()),
            symbol: symbol.to_string(),
            side: if q > Decimal::ZERO {
                Side::Sell
            } else {
                Side::Buy
            },
            qty: q.abs(),
            order_type: OrderType::Market,
            limit_price: None,
            time_in_force: TimeInForce::Day,
            extended_hours: false,
        };
        self.submit(&req).await.map(Some)
    }

    async fn asset(&self, symbol: &str) -> Result<Asset> {
        let class = guess_class(symbol);
        let name = UNIVERSE
            .iter()
            .find(|(s, _, _)| *s == symbol)
            .map(|(_, n, _)| (*n).to_string())
            .unwrap_or_else(|| format!("{symbol} (simulated)"));
        Ok(Asset {
            symbol: symbol.to_string(),
            name,
            exchange: if class == AssetClass::Crypto {
                "SIM-CRYPTO".into()
            } else {
                "SIM".into()
            },
            class,
            tradable: true,
            shortable: class == AssetClass::UsEquity,
            easy_to_borrow: class == AssetClass::UsEquity,
            fractionable: true,
        })
    }

    async fn search_assets(&self, query: &str, limit: usize) -> Result<Vec<Asset>> {
        let q = query.trim().to_ascii_uppercase();
        let mut out = Vec::new();
        for (sym, _, _) in UNIVERSE {
            if q.is_empty() || sym.starts_with(&q) || sym.replace('/', "").starts_with(&q) {
                out.push(self.asset(sym).await?);
            }
        }
        if out.is_empty()
            && !q.is_empty()
            && q.chars().all(|c| c.is_ascii_alphanumeric() || c == '/')
        {
            out.push(self.asset(&q).await?);
        }
        out.truncate(limit);
        Ok(out)
    }

    async fn bars(
        &self,
        symbol: &str,
        _class: AssetClass,
        tf: Timeframe,
        limit: usize,
    ) -> Result<Vec<Bar>> {
        Ok(self.with(|s| {
            let now = s.now.timestamp();
            let step = tf.seconds();
            let mut px = s.book(symbol).mid;
            let vol = s.book(symbol).vol * (step as f64 / TICK.as_secs_f64()).sqrt();
            let mut bars = Vec::with_capacity(limit);
            let mut t = now - now % step;
            // Walk backwards from the live price so history meets the present.
            for _ in 0..limit {
                let close = px;
                let open = close * (vol * s.gauss()).exp();
                let hi = open.max(close) * (1.0 + vol.abs() * s.next());
                let lo = open.min(close) * (1.0 - vol.abs() * s.next());
                bars.push(Bar {
                    symbol: symbol.to_string(),
                    t,
                    o: open,
                    h: hi,
                    l: lo,
                    c: close,
                    v: (s.next() * 5000.0).round(),
                });
                px = open;
                t -= step;
            }
            bars.reverse();
            bars
        }))
    }

    async fn latest_quote(&self, symbol: &str, _class: AssetClass) -> Result<Option<Quote>> {
        Ok(Some(self.with(|s| s.quote(symbol))))
    }

    async fn stream_market(
        &self,
        symbols: Vec<(String, AssetClass)>,
        tx: mpsc::Sender<MarketEvent>,
    ) -> Result<StreamHandle> {
        let wanted: HashSet<String> = symbols.into_iter().map(|(s, _)| s).collect();
        for s in &wanted {
            self.watch(s);
        }
        let mut rx = self.events.subscribe();
        let _ = tx
            .send(MarketEvent::Connection {
                up: true,
                detail: "simulated market".into(),
            })
            .await;
        let task = tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(SimEvent::Market(ev)) => {
                        let sym = match &ev {
                            MarketEvent::Quote(q) => &q.symbol,
                            MarketEvent::Trade(t) => &t.symbol,
                            MarketEvent::Bar(b) => &b.symbol,
                            MarketEvent::Connection { .. } => continue,
                        };
                        if wanted.contains(sym) && tx.send(ev).await.is_err() {
                            return;
                        }
                    }
                    Ok(SimEvent::Account(_)) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => return,
                }
            }
        });
        Ok(StreamHandle::new(vec![task]))
    }

    async fn stream_account(&self, tx: mpsc::Sender<AccountEvent>) -> Result<StreamHandle> {
        let mut rx = self.events.subscribe();
        let _ = tx
            .send(AccountEvent::Connection {
                up: true,
                detail: "simulated account".into(),
            })
            .await;
        let task = tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(SimEvent::Account(u)) => {
                        if tx.send(AccountEvent::Update(Box::new(u))).await.is_err() {
                            return;
                        }
                    }
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => return,
                }
            }
        });
        Ok(StreamHandle::new(vec![task]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn req(id: &str, sym: &str, side: Side, qty: Decimal) -> OrderRequest {
        OrderRequest {
            client_order_id: id.into(),
            symbol: sym.into(),
            side,
            qty,
            order_type: OrderType::Market,
            limit_price: None,
            time_in_force: TimeInForce::Day,
            extended_hours: false,
        }
    }

    #[tokio::test]
    async fn market_orders_fill_at_the_touch_and_track_position() {
        let sim = Simulator::new(7);
        let q = sim
            .latest_quote("AAPL", AssetClass::UsEquity)
            .await
            .unwrap()
            .unwrap();
        let o = sim
            .submit(&req("a1", "AAPL", Side::Buy, dec!(10)))
            .await
            .unwrap();
        assert_eq!(o.status, OrderStatus::Filled);
        assert_eq!(o.filled_avg_price, Some(q.ask));
        let p = sim.positions().await.unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].qty, dec!(10));
        let o2 = sim
            .submit(&req("a2", "AAPL", Side::Sell, dec!(10)))
            .await
            .unwrap();
        assert_eq!(o2.filled_avg_price, Some(q.bid));
        assert!(sim.positions().await.unwrap().is_empty());
        // Round trip at the touch loses exactly the spread.
        let a = sim.account().await.unwrap();
        assert_eq!(
            a.cash,
            (Decimal::from(START_CASH) - (q.ask - q.bid) * dec!(10)).round_dp(2)
        );
    }

    #[tokio::test]
    async fn shorts_and_covers() {
        let sim = Simulator::new(3);
        sim.submit(&req("s1", "TSLA", Side::Sell, dec!(5)))
            .await
            .unwrap();
        assert_eq!(sim.positions().await.unwrap()[0].qty, dec!(-5));
        let closed = sim.close_position("TSLA").await.unwrap().unwrap();
        assert_eq!(closed.side, Side::Buy);
        assert!(sim.positions().await.unwrap().is_empty());
        assert!(sim.close_position("TSLA").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn broker_rules() {
        let sim = Simulator::new(5);
        sim.submit(&req("r1", "AAPL", Side::Buy, dec!(3)))
            .await
            .unwrap();
        let cross = sim
            .submit(&req("r2", "AAPL", Side::Sell, dec!(5)))
            .await
            .unwrap_err();
        assert!(matches!(cross, BrokerError::Rejected(m) if m.contains("cross")));
        let dup = sim
            .submit(&req("r1", "AAPL", Side::Buy, dec!(1)))
            .await
            .unwrap_err();
        assert!(matches!(dup, BrokerError::Rejected(m) if m.contains("unique")));
        let short_crypto = sim
            .submit(&req("r3", "BTC/USD", Side::Sell, dec!(0.01)))
            .await
            .unwrap_err();
        assert!(matches!(short_crypto, BrokerError::Rejected(m) if m.contains("crypto")));
        let too_big = sim
            .submit(&req("r4", "SPY", Side::Buy, dec!(100000)))
            .await
            .unwrap_err();
        assert!(matches!(too_big, BrokerError::Rejected(m) if m.contains("buying power")));
    }

    #[tokio::test]
    async fn resting_limit_fills_when_price_arrives() {
        let sim = Simulator::new(11);
        sim.watch("ETH/USD");
        let q = sim
            .latest_quote("ETH/USD", AssetClass::Crypto)
            .await
            .unwrap()
            .unwrap();
        let mut r = req("l1", "ETH/USD", Side::Buy, dec!(0.1));
        r.order_type = OrderType::Limit;
        r.limit_price = Some(q.ask * dec!(10)); // far above: marketable, fills now
        assert_eq!(sim.submit(&r).await.unwrap().status, OrderStatus::Filled);
        let mut r2 = req("l2", "ETH/USD", Side::Buy, dec!(0.1));
        r2.order_type = OrderType::Limit;
        r2.limit_price = Some(dec!(1)); // far below: rests
        let o = sim.submit(&r2).await.unwrap();
        assert!(o.status.is_open());
        assert_eq!(sim.open_orders().await.unwrap().len(), 1);
        sim.cancel(&o.id).await.unwrap();
        assert!(sim.open_orders().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn stream_delivers_quotes_for_watched_symbols() {
        let sim = Simulator::new(9);
        let (tx, mut rx) = mpsc::channel(64);
        let _h = sim
            .stream_market(vec![("NVDA".into(), AssetClass::UsEquity)], tx)
            .await
            .unwrap();
        assert!(matches!(
            rx.recv().await,
            Some(MarketEvent::Connection { up: true, .. })
        ));
        sim.step(TICK);
        // The forwarding task runs on the runtime; wait for it rather than polling once.
        let quote = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Some(MarketEvent::Quote(q)) = rx.recv().await {
                    return q;
                }
            }
        })
        .await
        .expect("a quote within 2 s");
        assert_eq!(quote.symbol, "NVDA");
        assert!(quote.is_sane());
        let bars = sim
            .bars("NVDA", AssetClass::UsEquity, Timeframe::Min1, 50)
            .await
            .unwrap();
        assert_eq!(bars.len(), 50);
        assert!(bars.windows(2).all(|w| w[0].t < w[1].t));
    }
}
