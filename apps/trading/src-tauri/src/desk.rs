//! The desk: one actor that owns the broker connection, the journal, the arming state and the
//! pad. Everything arrives as a [`Msg`]; slow broker calls run on spawned tasks that report back
//! as messages, so a click is never stuck behind a network request.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use broker::alpaca::{AlpacaPaper, Credentials};
use broker::sim::Simulator;
use broker::symbols::guess_class;
use broker::{
    Account, AccountEvent, Asset, AssetClass, Broker, BrokerError, Clock, MarketEvent, Order,
    OrderRequest, OrderStatus, OrderType, Position, Quote, Side, StreamHandle, Timeframe, Trade,
    TradeUpdate,
};
use chrono::Utc;
use clicker::ipc::{DeviceSummary, LightFrame};
use journal::{Journal, OrderIntent};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, oneshot, RwLock};

use crate::actions::{self, Action, Context, Plan, RiskConfig, Size};
use crate::keys;
use crate::lights::{self, Blip, LightInputs};
use crate::pad::{PadIn, PadOut};
use crate::settings::{exports_dir, DeskSettings, Venue};

pub type SharedBroker = Arc<RwLock<Arc<dyn Broker>>>;
type Reply = oneshot::Sender<Result<Value, String>>;

const REFRESH_EVERY: Duration = Duration::from_secs(5);
const DATA_LOSS_DISARM: Duration = Duration::from_secs(4);
const RESOLVE_FOR: Duration = Duration::from_secs(30);
/// Screen refresh rate cap for market-driven changes (people's actions refresh at once).
const EMIT_EVERY: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub enum UiCmd {
    Snapshot,
    SetCredentials {
        key_id: String,
        secret: String,
    },
    ClearCredentials,
    UseVenue(Venue),
    Select(String),
    Arm,
    Disarm,
    SetSize(Size),
    Act {
        action: Action,
        trigger: String,
    },
    CancelOrder(String),
    CancelAll,
    SetRisk(RiskConfig),
    /// What each physical key does and its colour (dragging and the hover menu both use this).
    SetKeys {
        keymap: [Action; 3],
        colors: [Option<String>; 3],
    },
    SetWatchlist(Vec<String>),
    SetPrefs {
        theme: String,
        release_pad_when_unfocused: bool,
        timeframe: String,
    },
    ImportStockbot(String),
    Export,
}

pub enum Msg {
    Ui(UiCmd, Reply),
    Market(MarketEvent),
    Account(AccountEvent),
    Pad(PadIn),
    Focus(bool),
    Tick,
    VenueReady(Result<(Arc<dyn Broker>, Account), String>, Venue, u64),
    Refreshed(Box<Refresh>),
    AssetLoaded(String, Result<Asset, String>),
    QuoteLoaded(Quote),
    PrevClose(String, f64),
    MarketStream {
        generation: u64,
        result: std::result::Result<StreamHandle, String>,
    },
    AccountStream {
        generation: u64,
        result: std::result::Result<StreamHandle, String>,
    },
    OrderDone {
        cid: String,
        result: std::result::Result<Order, BrokerError>,
    },
    FlattenDone {
        symbol: String,
        result: std::result::Result<Option<Order>, String>,
        intent: Box<OrderIntent>,
    },
    Resolve {
        cid: String,
        result: std::result::Result<Option<Order>, BrokerError>,
        started: Instant,
    },
}

pub struct Refresh {
    account: Option<Account>,
    clock: Option<Clock>,
    positions: Option<Vec<Position>>,
    orders: Option<Vec<Order>>,
    error: Option<String>,
}

// -- what the UI sees -------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct VenueView {
    pub kind: Venue,
    pub name: String,
    pub simulated: bool,
    pub connecting: bool,
    pub market_up: bool,
    pub account_up: bool,
    pub detail: String,
    pub has_keys: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WatchItem {
    pub symbol: String,
    pub last: Option<String>,
    pub change: Option<f64>,
    pub position: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PadView {
    pub widget: bool,
    pub device: Option<DeviceSummary>,
    pub claimed: bool,
    pub pressed: [bool; 3],
    pub lights: Option<LightFrame>,
    /// The clicker is locked with the quick-lock gesture: its keys do nothing, lights are off.
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeskView {
    pub venue: VenueView,
    pub account: Option<Account>,
    #[serde(with = "rust_decimal::serde::str_option")]
    pub day_pnl: Option<Decimal>,
    pub clock: Option<Clock>,
    pub extended_hours: bool,
    pub symbol: String,
    pub asset: Option<Asset>,
    pub quote: Option<Quote>,
    pub last_trade: Option<Trade>,
    pub quote_age_ms: Option<i64>,
    pub stale: bool,
    /// The selected symbol's position, marked to live prices.
    pub position: Option<Position>,
    /// What the live P&L is marked at: "mid", "last" or "broker".
    pub position_mark: Option<&'static str>,
    pub positions: Vec<Position>,
    #[serde(with = "rust_decimal::serde::str_option")]
    pub equity_live: Option<Decimal>,
    #[serde(with = "rust_decimal::serde::str")]
    pub session_realized: Decimal,
    pub open_orders: Vec<Order>,
    pub recent: Vec<journal::OrderRow>,
    pub armed: bool,
    pub safe_reason: Option<String>,
    pub pending: usize,
    pub unknown: Vec<String>,
    pub settings: DeskSettings,
    pub watchlist: Vec<WatchItem>,
    pub pad: PadView,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct Flash {
    kind: &'static str,
    text: String,
}

// -- the actor --------------------------------------------------------------------------------

struct Pending {
    symbol: String,
}

pub struct Desk {
    app: AppHandle,
    tx: mpsc::Sender<Msg>,
    shared: SharedBroker,
    settings: DeskSettings,
    broker: Option<Arc<dyn Broker>>,
    venue_kind: Venue,
    connecting: bool,
    journal: Option<Journal>,
    market_stream: Option<StreamHandle>,
    account_stream: Option<StreamHandle>,
    /// Bumped on every (re)subscription; late handles from older generations are dropped.
    generation: u64,
    /// Bumped on every venue switch (for the account stream).
    venue_gen: u64,
    streamed: Vec<String>,
    market_up: bool,
    market_down_since: Option<Instant>,
    account_up: bool,
    detail: String,
    account: Option<Account>,
    clock: Option<Clock>,
    assets: HashMap<String, Asset>,
    asset_loading: HashSet<String>,
    quotes: HashMap<String, Quote>,
    trades: HashMap<String, Trade>,
    prev_close: HashMap<String, f64>,
    positions: Vec<Position>,
    open_orders: Vec<Order>,
    armed: bool,
    safe_reason: Option<String>,
    last_order_at: Option<Instant>,
    last_activity: Instant,
    pending: HashMap<String, Pending>,
    unknown: Vec<String>,
    blip: Option<(Blip, Instant)>,
    pad_out: mpsc::Sender<PadOut>,
    pad: PadView,
    focused: bool,
    last_refresh: Option<Instant>,
    error: Option<String>,
    /// Cached so a screen refresh never touches the credential store.
    has_keys: bool,
    /// Cached journal rows, reloaded only after the journal changes.
    recent: Vec<journal::OrderRow>,
    recent_dirty: bool,
    /// P&L locked in by closing fills since this venue connected.
    session_realized: Decimal,
    realized_by_order: HashMap<String, Decimal>,
    dirty: bool,
    last_emit: Instant,
}

impl Desk {
    pub fn new(
        app: AppHandle,
        tx: mpsc::Sender<Msg>,
        shared: SharedBroker,
        pad_out: mpsc::Sender<PadOut>,
    ) -> Self {
        let settings = DeskSettings::load();
        Self {
            app,
            tx,
            shared,
            venue_kind: settings.venue,
            settings,
            broker: None,
            connecting: false,
            journal: None,
            market_stream: None,
            account_stream: None,
            generation: 0,
            venue_gen: 0,
            streamed: vec![],
            market_up: false,
            market_down_since: None,
            account_up: false,
            detail: "Starting".into(),
            account: None,
            clock: None,
            assets: HashMap::new(),
            asset_loading: HashSet::new(),
            quotes: HashMap::new(),
            trades: HashMap::new(),
            prev_close: HashMap::new(),
            positions: vec![],
            open_orders: vec![],
            armed: false,
            safe_reason: Some("Arm the desk to trade".into()),
            last_order_at: None,
            last_activity: Instant::now(),
            pending: HashMap::new(),
            unknown: vec![],
            blip: None,
            pad_out,
            pad: PadView {
                widget: false,
                device: None,
                claimed: false,
                pressed: [false; 3],
                lights: None,
                locked: false,
            },
            focused: true,
            last_refresh: None,
            error: None,
            has_keys: keys::load().is_some(),
            recent: vec![],
            recent_dirty: true,
            session_realized: Decimal::ZERO,
            realized_by_order: HashMap::new(),
            dirty: true,
            last_emit: Instant::now(),
        }
    }

    /// `prio` carries what a person did (clicks, hotkeys, pad keys, focus); it is always served
    /// before the market-data firehose on `rx`, so a press is never queued behind quotes.
    pub async fn run(mut self, mut rx: mpsc::Receiver<Msg>, mut prio: mpsc::Receiver<Msg>) {
        self.start_venue(self.settings.venue);
        let tick_tx = self.tx.clone();
        tauri::async_runtime::spawn(async move {
            let mut t = tokio::time::interval(Duration::from_millis(100));
            loop {
                t.tick().await;
                if tick_tx.send(Msg::Tick).await.is_err() {
                    return;
                }
            }
        });
        loop {
            let urgent = tokio::select! {
                biased;
                m = prio.recv() => match m { Some(m) => { self.handle(m); true } None => break },
                m = rx.recv() => match m { Some(m) => { self.handle(m); false } None => break },
            };
            // Drain whatever else is waiting (people first), then refresh the screen once.
            let mut handled_urgent = urgent;
            for _ in 0..512 {
                if let Ok(m) = prio.try_recv() {
                    self.handle(m);
                    handled_urgent = true;
                } else if let Ok(m) = rx.try_recv() {
                    self.handle(m);
                } else {
                    break;
                }
            }
            if self.dirty && (handled_urgent || self.last_emit.elapsed() >= EMIT_EVERY) {
                self.emit();
            }
        }
        if let Some(j) = &self.journal {
            let _ = j.end_session();
        }
    }

    fn spawn<F>(&self, fut: F)
    where
        F: std::future::Future<Output = Msg> + Send + 'static,
    {
        let tx = self.tx.clone();
        tauri::async_runtime::spawn(async move {
            let msg = fut.await;
            let _ = tx.send(msg).await;
        });
    }

    fn flash(&self, kind: &'static str, text: impl Into<String>) {
        let _ = self.app.emit(
            "flash",
            Flash {
                kind,
                text: text.into(),
            },
        );
    }

    fn journal_event(&self, kind: &str, symbol: Option<&str>, data: Value) {
        if let Some(j) = &self.journal {
            let _ = j.event(kind, symbol, &data);
        }
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save() {
            self.error = Some(format!("Could not save settings: {e}"));
        }
        self.dirty = true;
    }

    // -- venue --------------------------------------------------------------------------------

    fn start_venue(&mut self, kind: Venue) {
        self.disarm("Switching venue");
        self.market_stream = None;
        self.account_stream = None;
        self.generation += 1;
        self.venue_gen += 1;
        self.streamed.clear();
        self.broker = None;
        self.account = None;
        self.positions.clear();
        self.open_orders.clear();
        self.quotes.clear();
        self.trades.clear();
        self.assets.clear();
        self.asset_loading.clear();
        self.prev_close.clear();
        self.market_up = false;
        self.account_up = false;
        self.venue_kind = kind;
        self.session_realized = Decimal::ZERO;
        self.realized_by_order.clear();
        self.connecting = true;
        self.detail = "Connecting…".into();
        self.dirty = true;
        let creds = keys::load();
        self.has_keys = creds.is_some();
        let gen = self.venue_gen;
        self.spawn(async move {
            let made: Result<(Arc<dyn Broker>, Account), String> = match (kind, creds) {
                (Venue::Alpaca, Some(c)) => match AlpacaPaper::new(c) {
                    Ok(b) => {
                        let b: Arc<dyn Broker> = Arc::new(b);
                        match b.account().await {
                            Ok(a) => Ok((b, a)),
                            Err(e) => Err(format!("Alpaca paper: {e}")),
                        }
                    }
                    Err(e) => Err(e.to_string()),
                },
                (Venue::Alpaca, None) => Err("No Alpaca paper keys saved yet".into()),
                (Venue::Simulator, _) => {
                    let sim = Simulator::new(0x5eed_c11c);
                    sim.start_ticking();
                    let b: Arc<dyn Broker> = sim;
                    let a = b.account().await.map_err(|e| e.to_string());
                    a.map(|a| (b, a))
                }
            };
            Msg::VenueReady(made, kind, gen)
        });
    }

    fn venue_ready(
        &mut self,
        result: Result<(Arc<dyn Broker>, Account), String>,
        kind: Venue,
        gen: u64,
    ) {
        if gen != self.venue_gen {
            return; // a newer switch superseded this one
        }
        self.connecting = false;
        match result {
            Ok((b, account)) => {
                self.detail = format!("{} connected", b.name());
                self.account = Some(account);
                self.broker = Some(b.clone());
                let shared = self.shared.clone();
                let b2 = b.clone();
                tauri::async_runtime::spawn(async move {
                    *shared.write().await = b2;
                });
                let venue = if b.is_simulated() {
                    "simulator"
                } else {
                    "alpaca-paper"
                };
                match Journal::open(
                    &crate::settings::data_dir().join("journal.db"),
                    venue,
                    env!("CARGO_PKG_VERSION"),
                ) {
                    Ok(j) => self.journal = Some(j),
                    Err(e) => self.error = Some(format!("Journal unavailable: {e}")),
                }
                self.error = None;
                if !self.armed {
                    self.safe_reason = Some("Arm the desk to trade".into());
                }
                self.start_account_stream();
                self.restream();
                self.refresh();
                self.load_symbol(&self.settings.symbol.clone());
                for s in self.settings.watchlist.clone() {
                    self.load_prev_close(&s);
                }
            }
            Err(e) => {
                self.detail = e.clone();
                self.error = Some(e);
                if kind == Venue::Alpaca {
                    // Fall back to the simulator so the app stays usable, and say so.
                    self.flash(
                        "warn",
                        "Could not reach Alpaca paper; running the simulator instead.",
                    );
                    self.start_venue(Venue::Simulator);
                }
            }
        }
        self.dirty = true;
    }

    /// Forward a stream's events into the desk as messages.
    fn forward<T: Send + 'static>(&self, mut rx: mpsc::Receiver<T>, wrap: fn(T) -> Msg) {
        let main = self.tx.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(ev) = rx.recv().await {
                if main.send(wrap(ev)).await.is_err() {
                    return;
                }
            }
        });
    }

    fn start_account_stream(&mut self) {
        let Some(b) = self.broker.clone() else { return };
        let (tx, rx) = mpsc::channel(256);
        self.forward(rx, Msg::Account);
        let generation = self.venue_gen;
        self.spawn(async move {
            let result = b.stream_account(tx).await.map_err(|e| e.to_string());
            Msg::AccountStream { generation, result }
        });
    }

    /// (Re)subscribe market data for the selected symbol, every open position (so its P&L is
    /// live) and the watchlist, in that order of priority.
    fn restream(&mut self) {
        let Some(b) = self.broker.clone() else { return };
        let mut syms: Vec<String> = vec![self.settings.symbol.clone()];
        let held = self.positions.iter().map(|p| &p.symbol);
        for s in held.chain(self.settings.watchlist.iter()) {
            if !syms.contains(s) {
                syms.push(s.clone());
            }
        }
        if syms == self.streamed && self.market_stream.is_some() {
            return;
        }
        self.streamed = syms.clone();
        // Dropping the old handle closes its sockets before the new subscription opens.
        self.market_stream = None;
        self.generation += 1;
        let generation = self.generation;
        let list: Vec<(String, AssetClass)> =
            syms.iter().map(|s| (s.clone(), guess_class(s))).collect();
        let (tx, rx) = mpsc::channel(4096);
        self.forward(rx, Msg::Market);
        self.spawn(async move {
            let result = b.stream_market(list, tx).await.map_err(|e| e.to_string());
            Msg::MarketStream { generation, result }
        });
    }

    fn refresh(&mut self) {
        let Some(b) = self.broker.clone() else { return };
        self.last_refresh = Some(Instant::now());
        self.spawn(async move {
            let (account, clock, positions, orders) =
                tokio::join!(b.account(), b.clock(), b.positions(), b.open_orders());
            let error = [account.as_ref().err(), positions.as_ref().err()]
                .into_iter()
                .flatten()
                .next()
                .map(|e| e.to_string());
            Msg::Refreshed(Box::new(Refresh {
                account: account.ok(),
                clock: clock.ok(),
                positions: positions.ok(),
                orders: orders.ok(),
                error,
            }))
        });
    }

    fn load_symbol(&mut self, symbol: &str) {
        let Some(b) = self.broker.clone() else { return };
        if !self.assets.contains_key(symbol) && self.asset_loading.insert(symbol.to_string()) {
            let s = symbol.to_string();
            let b2 = b.clone();
            self.spawn(async move {
                let r = b2.asset(&s).await.map_err(|e| e.to_string());
                Msg::AssetLoaded(s, r)
            });
        }
        let s = symbol.to_string();
        self.spawn(async move {
            match b.latest_quote(&s, guess_class(&s)).await {
                Ok(Some(q)) => Msg::QuoteLoaded(q),
                _ => Msg::Tick,
            }
        });
    }

    fn load_prev_close(&self, symbol: &str) {
        let Some(b) = self.broker.clone() else { return };
        let s = symbol.to_string();
        self.spawn(async move {
            match b.bars(&s, guess_class(&s), Timeframe::Day1, 3).await {
                Ok(bars) if bars.len() >= 2 => Msg::PrevClose(s, bars[bars.len() - 2].c),
                _ => Msg::Tick,
            }
        });
    }

    // -- arming -------------------------------------------------------------------------------

    fn arm(&mut self) -> Result<(), String> {
        if self.broker.is_none() {
            return Err("Not connected to a venue yet".into());
        }
        if !self.unknown.is_empty() {
            return Err("An earlier order's outcome is still being checked".into());
        }
        if !self.market_up {
            return Err("Waiting for market data".into());
        }
        if let Some(a) = &self.account {
            if a.trading_blocked {
                return Err("Trading is blocked on this account".into());
            }
        }
        self.armed = true;
        self.safe_reason = None;
        self.last_activity = Instant::now();
        self.journal_event("arm", Some(&self.settings.symbol.clone()), Value::Null);
        self.dirty = true;
        Ok(())
    }

    fn disarm(&mut self, reason: &str) {
        if self.armed {
            self.journal_event("disarm", None, json!({ "reason": reason }));
            if reason != "Disarmed" {
                self.flash("info", format!("Desk is safe: {reason}"));
            }
        }
        self.armed = false;
        self.safe_reason = Some(reason.to_string());
        self.dirty = true;
    }

    // -- orders -------------------------------------------------------------------------------

    fn position_qty(&self, symbol: &str) -> Decimal {
        self.positions
            .iter()
            .find(|p| p.symbol == symbol)
            .map(|p| p.qty)
            .unwrap_or(Decimal::ZERO)
    }

    /// Live price for marking a position: the quote mid while fresh, else the last trade, else
    /// the broker's price from the last refresh.
    fn live_mark(&self, p: &Position) -> (Decimal, &'static str) {
        let fresh_ms = self.settings.risk.stale_quote_ms as i64 * 3;
        if let Some(q) = self.quotes.get(&p.symbol) {
            if q.is_sane() && (Utc::now() - q.ts).num_milliseconds() <= fresh_ms {
                return (q.mid(), "mid");
            }
        }
        if let Some(t) = self.trades.get(&p.symbol) {
            return (t.price, "last");
        }
        (p.current_price, "broker")
    }

    /// Positions re-marked to live prices: value and unrealized P&L move with every quote.
    fn live_positions(&self) -> Vec<Position> {
        self.positions
            .iter()
            .map(|p| {
                let (mark, _) = self.live_mark(p);
                let mut p = p.clone();
                p.current_price = mark;
                p.market_value = (p.qty * mark).round_dp(2);
                p.unrealized_pl = ((mark - p.avg_entry_price) * p.qty).round_dp(2);
                p
            })
            .collect()
    }

    /// Account equity moved by how far positions have travelled since the broker last valued
    /// them.
    fn live_equity(&self) -> Option<Decimal> {
        let a = self.account.as_ref()?;
        let drift: Decimal = self
            .positions
            .iter()
            .map(|p| p.qty * self.live_mark(p).0 - p.market_value)
            .sum();
        Some((a.equity + drift).round_dp(2))
    }

    fn day_pnl(&self) -> Option<Decimal> {
        let last = self.account.as_ref()?.last_equity;
        self.live_equity().map(|e| e - last)
    }

    /// Every press is journaled, accepted or refused, with the reason.
    fn act(&mut self, action: Action, trigger: &str) -> Result<String, String> {
        let r = self.act_inner(action, trigger);
        let (kind, detail) = match &r {
            Ok(m) => ("press", m.clone()),
            Err(e) => ("press_refused", e.clone()),
        };
        let symbol = self.settings.symbol.clone();
        self.journal_event(
            kind,
            Some(&symbol),
            json!({ "action": action, "trigger": trigger, "armed": self.armed, "detail": detail }),
        );
        r
    }

    fn act_inner(&mut self, action: Action, trigger: &str) -> Result<String, String> {
        let symbol = self.settings.symbol.clone();
        self.last_activity = Instant::now();
        if !self.armed {
            return Err("The desk is safe. Arm it to trade.".into());
        }
        let broker = self.broker.clone().ok_or("Not connected")?;
        let journal = self.journal.as_ref().ok_or("Journal unavailable")?;
        if !self.unknown.is_empty() {
            return Err("Waiting to confirm an earlier order".into());
        }
        if action != Action::Flatten {
            if let Some(t) = self.last_order_at {
                if t.elapsed() < Duration::from_millis(self.settings.risk.min_gap_ms) {
                    return Err("Too fast: pressed again within the minimum gap".into());
                }
            }
            if self.pending.values().any(|p| p.symbol == symbol) {
                return Err("An order for this symbol is still in flight".into());
            }
        }
        let asset = self
            .assets
            .get(&symbol)
            .cloned()
            .ok_or("Still loading this instrument")?;
        let quote = self.quotes.get(&symbol).cloned();
        let pos = self.position_qty(&symbol);
        let now = Utc::now();
        let ctx = Context {
            asset: &asset,
            quote: quote.as_ref(),
            now,
            position_qty: pos,
            market_open: self.clock.as_ref().map(|c| c.is_open).unwrap_or(false),
            extended_hours: actions::in_extended_window(now),
            shorting_enabled: self
                .account
                .as_ref()
                .map(|a| a.shorting_enabled)
                .unwrap_or(false),
            day_pnl: self.day_pnl().unwrap_or(Decimal::ZERO),
        };
        let plan = actions::plan(action, self.settings.size, &self.settings.risk, &ctx)
            .map_err(|r| r.0)?;
        let last = self.trades.get(&symbol).map(|t| t.price.to_string());
        let intent_base =
            |cid: String, side: &str, qty: String, ot: &str, lp: Option<String>| OrderIntent {
                client_order_id: cid,
                symbol: symbol.clone(),
                action: format!("{action:?}").to_lowercase(),
                side: side.into(),
                qty,
                order_type: ot.into(),
                limit_price: lp,
                trigger: trigger.into(),
                bid: quote.as_ref().map(|q| q.bid.to_string()),
                ask: quote.as_ref().map(|q| q.ask.to_string()),
                last: last.clone(),
                position_before: Some(pos.to_string()),
            };
        match plan {
            Plan::Order(spec) => {
                let cid = journal.next_client_order_id().map_err(|e| e.to_string())?;
                let side = match spec.side {
                    Side::Buy => "buy",
                    Side::Sell => "sell",
                };
                let ot = match spec.order_type {
                    OrderType::Market => "market",
                    OrderType::Limit => "limit",
                };
                let intent = intent_base(
                    cid.clone(),
                    side,
                    spec.qty.to_string(),
                    ot,
                    spec.limit_price.map(|p| p.to_string()),
                );
                journal.intent(&intent).map_err(|e| e.to_string())?;
                let req = OrderRequest {
                    client_order_id: cid.clone(),
                    symbol: spec.symbol.clone(),
                    side: spec.side,
                    qty: spec.qty,
                    order_type: spec.order_type,
                    limit_price: spec.limit_price,
                    time_in_force: spec.time_in_force,
                    extended_hours: spec.extended_hours,
                };
                self.pending.insert(
                    cid.clone(),
                    Pending {
                        symbol: symbol.clone(),
                    },
                );
                self.last_order_at = Some(Instant::now());
                let summary = format!(
                    "{} {} {}{}",
                    side.to_uppercase(),
                    spec.qty.normalize(),
                    spec.symbol,
                    if spec.reduces { " (reduce)" } else { "" }
                );
                self.spawn(async move {
                    let result = broker.submit(&req).await;
                    Msg::OrderDone { cid, result }
                });
                self.dirty = true;
                Ok(summary)
            }
            Plan::Flatten => {
                let orders: Vec<String> = self
                    .open_orders
                    .iter()
                    .filter(|o| o.symbol == symbol)
                    .map(|o| o.id.clone())
                    .collect();
                if pos.is_zero() && orders.is_empty() {
                    return Ok(format!("Already flat in {symbol}"));
                }
                let side = if pos > Decimal::ZERO { "sell" } else { "buy" };
                let intent =
                    intent_base(String::new(), side, pos.abs().to_string(), "market", None);
                self.pending.insert(
                    format!("flatten:{symbol}"),
                    Pending {
                        symbol: symbol.clone(),
                    },
                );
                self.last_order_at = Some(Instant::now());
                let sym = symbol.clone();
                self.spawn(async move {
                    for id in &orders {
                        if let Err(e) = broker.cancel(id).await {
                            return Msg::FlattenDone {
                                symbol: sym,
                                result: Err(format!("cancel failed: {e}")),
                                intent: Box::new(intent),
                            };
                        }
                    }
                    let result = if pos.is_zero() {
                        Ok(None)
                    } else {
                        broker.close_position(&sym).await.map_err(|e| e.to_string())
                    };
                    Msg::FlattenDone {
                        symbol: sym,
                        result,
                        intent: Box::new(intent),
                    }
                });
                self.dirty = true;
                Ok(format!("Flattening {symbol}"))
            }
        }
    }

    fn order_done(&mut self, cid: String, result: std::result::Result<Order, BrokerError>) {
        match result {
            Ok(o) => {
                if let Some(j) = &self.journal {
                    let avg = o.filled_avg_price.map(|p| p.to_string());
                    let _ = j.order_update(
                        &cid,
                        Some(&o.id),
                        status_str(o.status),
                        Some(&o.filled_qty.to_string()),
                        avg.as_deref(),
                        None,
                    );
                }
                if !o.status.is_open() {
                    self.pending.remove(&cid);
                }
                self.upsert_order(o);
            }
            Err(e) if e.is_unknown_outcome() => {
                if let Some(j) = &self.journal {
                    let _ = j.order_update(&cid, None, "unknown", None, None, Some(&e.to_string()));
                }
                self.pending.remove(&cid);
                self.unknown.push(cid.clone());
                self.disarm("An order's outcome is unknown; checking with the broker");
                self.resolve(cid, Instant::now());
            }
            Err(e) => {
                if let Some(j) = &self.journal {
                    let _ =
                        j.order_update(&cid, None, "rejected", None, None, Some(&e.to_string()));
                }
                self.pending.remove(&cid);
                self.blip = Some((Blip::Reject, Instant::now()));
                if matches!(e, BrokerError::Auth(_)) {
                    self.disarm("The broker rejected the keys");
                }
                self.flash("reject", format!("Rejected: {e}"));
            }
        }
        self.refresh();
        self.dirty = true;
    }

    fn resolve(&self, cid: String, started: Instant) {
        let Some(b) = self.broker.clone() else { return };
        self.spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let result = b.order_by_client_id(&cid).await;
            Msg::Resolve {
                cid,
                result,
                started,
            }
        });
    }

    fn resolved(
        &mut self,
        cid: String,
        result: std::result::Result<Option<Order>, BrokerError>,
        started: Instant,
    ) {
        match result {
            Ok(Some(o)) => {
                if let Some(j) = &self.journal {
                    let avg = o.filled_avg_price.map(|p| p.to_string());
                    let _ = j.order_update(
                        &cid,
                        Some(&o.id),
                        status_str(o.status),
                        Some(&o.filled_qty.to_string()),
                        avg.as_deref(),
                        None,
                    );
                }
                self.unknown.retain(|c| c != &cid);
                self.flash(
                    "info",
                    format!("Confirmed: the order exists ({})", status_str(o.status)),
                );
                self.upsert_order(o);
                self.refresh();
            }
            Ok(None) if started.elapsed() >= RESOLVE_FOR => {
                if let Some(j) = &self.journal {
                    let _ = j.order_update(
                        &cid,
                        None,
                        "not_placed",
                        None,
                        None,
                        Some("broker has no order with this id"),
                    );
                }
                self.unknown.retain(|c| c != &cid);
                self.flash("info", "Confirmed: that order was never placed.");
            }
            _ => self.resolve(cid, started),
        }
        self.dirty = true;
    }

    fn flatten_done(
        &mut self,
        symbol: String,
        result: std::result::Result<Option<Order>, String>,
        intent: OrderIntent,
    ) {
        self.pending.remove(&format!("flatten:{symbol}"));
        match result {
            Ok(Some(o)) => {
                if let Some(j) = &self.journal {
                    let mut i = intent;
                    i.client_order_id = o.client_order_id.clone();
                    i.qty = o.qty.to_string();
                    if !j.known_order(&i.client_order_id).unwrap_or(true) {
                        let _ = j.intent(&i);
                    }
                    let _ = j.order_update(
                        &o.client_order_id,
                        Some(&o.id),
                        status_str(o.status),
                        Some(&o.filled_qty.to_string()),
                        None,
                        None,
                    );
                }
                self.flash("info", format!("Closing {} {}", o.qty.normalize(), symbol));
                self.upsert_order(o);
            }
            Ok(None) => self.flash("info", format!("Cancelled open orders in {symbol}")),
            Err(e) => {
                self.blip = Some((Blip::Reject, Instant::now()));
                self.flash("reject", format!("Flatten failed: {e}"));
            }
        }
        self.refresh();
        self.dirty = true;
    }

    fn upsert_order(&mut self, o: Order) {
        self.open_orders.retain(|x| x.id != o.id);
        if o.status.is_open() {
            self.open_orders.insert(0, o);
        }
    }

    /// P&L locked in by this fill: the quantity that reduces the current position, times the
    /// distance from its average entry. `None` when the fill opens or adds.
    fn realized_from(&self, u: &TradeUpdate) -> Option<Decimal> {
        let p = self.positions.iter().find(|p| p.symbol == u.order.symbol)?;
        actions::realized_pnl(p.qty, p.avg_entry_price, u.order.side, u.qty?, u.price?)
    }

    fn on_trade_update(&mut self, u: TradeUpdate) {
        let cid = u.order.client_order_id.clone();
        if let Some(j) = &self.journal {
            if j.known_order(&cid).unwrap_or(false) {
                let avg = u.order.filled_avg_price.map(|p| p.to_string());
                let _ = j.order_update(
                    &cid,
                    Some(&u.order.id),
                    status_str(u.order.status),
                    Some(&u.order.filled_qty.to_string()),
                    avg.as_deref(),
                    None,
                );
                if matches!(u.event.as_str(), "fill" | "partial_fill") {
                    if let (Some(q), Some(p)) = (u.qty, u.price) {
                        let pq = u.position_qty.map(|x| x.to_string());
                        let _ = j.fill(&cid, &q.to_string(), &p.to_string(), pq.as_deref());
                    }
                }
            }
        }
        // Realized P&L: the part of a fill that closes an existing position, against its entry.
        if matches!(u.event.as_str(), "fill" | "partial_fill") {
            if let Some(r) = self.realized_from(&u) {
                self.session_realized += r;
                *self.realized_by_order.entry(cid.clone()).or_default() += r;
                self.journal_event(
                    "realized",
                    Some(&u.order.symbol.clone()),
                    json!({ "client_order_id": cid, "pnl": r.round_dp(2).to_string() }),
                );
            }
        }
        match u.event.as_str() {
            "fill" => {
                self.blip = Some((Blip::Fill, Instant::now()));
                let side = if u.order.side == Side::Buy {
                    "Bought"
                } else {
                    "Sold"
                };
                let px = u
                    .price
                    .or(u.order.filled_avg_price)
                    .map(|p| p.normalize().to_string())
                    .unwrap_or_default();
                let realized = self
                    .realized_by_order
                    .remove(&cid)
                    .map(|r| format!(" · {} realized", money(r)))
                    .unwrap_or_default();
                self.flash(
                    "fill",
                    format!(
                        "{side} {} {} @ {px}{realized}",
                        u.order.filled_qty.normalize(),
                        u.order.symbol
                    ),
                );
            }
            "rejected" => {
                self.blip = Some((Blip::Reject, Instant::now()));
                self.flash(
                    "reject",
                    format!(
                        "Rejected by the broker: {} {}",
                        u.order.symbol,
                        u.order.qty.normalize()
                    ),
                );
            }
            _ => {}
        }
        if !u.order.status.is_open() {
            self.pending.remove(&cid);
        }
        if let Some(pq) = u.position_qty {
            let sym = u.order.symbol.clone();
            match self.positions.iter_mut().find(|p| p.symbol == sym) {
                Some(p) if pq.is_zero() => {
                    let s = p.symbol.clone();
                    self.positions.retain(|x| x.symbol != s);
                }
                Some(p) => p.qty = pq,
                None => {}
            }
        }
        self.upsert_order(u.order);
        self.refresh();
        self.dirty = true;
    }

    // -- pad ----------------------------------------------------------------------------------

    fn labels(&self) -> [String; 3] {
        self.settings.keymap.map(|a| a.label().to_string())
    }

    fn want_claim(&self) -> bool {
        self.focused || !self.settings.release_pad_when_unfocused
    }

    fn on_pad(&mut self, ev: PadIn) {
        match ev {
            PadIn::Connected(dev) => {
                self.pad.widget = true;
                self.pad.device = dev.clone();
                if dev.is_some() && self.want_claim() {
                    let _ = self.pad_out.try_send(PadOut::Claim(self.labels()));
                }
            }
            PadIn::Disconnected => {
                self.pad = PadView {
                    widget: false,
                    device: None,
                    claimed: false,
                    pressed: [false; 3],
                    lights: None,
                    locked: false,
                };
            }
            PadIn::Device(dev) => {
                let plugged = dev.is_some() && self.pad.device.is_none();
                self.pad.device = dev;
                if plugged && self.want_claim() {
                    let _ = self.pad_out.try_send(PadOut::Claim(self.labels()));
                }
            }
            PadIn::Claimed => {
                self.pad.claimed = true;
                self.pad.lights = None; // force a resend
            }
            PadIn::Released(reason) => {
                let was = self.pad.claimed;
                self.pad.claimed = false;
                self.pad.pressed = [false; 3];
                if was && reason != "released by Click Trading" {
                    self.flash("warn", format!("Pad keys released: {reason}"));
                }
            }
            PadIn::Key { key, pressed } => {
                let others_held = another_key_held(&self.pad.pressed, key);
                if let Some(p) = self.pad.pressed.get_mut(key as usize) {
                    *p = pressed;
                }
                if pressed && others_held {
                    // Several keys at once is a gesture (the quick lock), never a trade.
                    if self.armed {
                        self.disarm("Several clicker keys were pressed at once");
                    }
                } else if pressed {
                    if let Some(&action) = self.settings.keymap.get(key as usize) {
                        match self.act(action, "pad") {
                            Ok(msg) => self.flash("sent", msg),
                            Err(e) => {
                                self.blip = Some((Blip::Reject, Instant::now()));
                                self.flash("refused", e);
                            }
                        }
                    }
                }
            }
            PadIn::Locked(locked) => {
                self.pad.locked = locked;
                self.pad.pressed = [false; 3];
                if locked {
                    self.disarm("The clicker was locked");
                    self.flash(
                        "info",
                        "Clicker locked. Press all three keys together twice to unlock it.",
                    );
                } else {
                    self.flash("info", "Clicker unlocked.");
                }
            }
            PadIn::Error(e) => self.flash("warn", format!("Pad: {e}")),
        }
        self.dirty = true;
    }

    fn update_lights(&mut self) {
        if !self.pad.claimed {
            return;
        }
        let blip = self.blip.and_then(|(b, at)| {
            let ttl = if b == Blip::Fill { 900 } else { 1500 };
            (at.elapsed() < Duration::from_millis(ttl)).then_some(b)
        });
        let frame = lights::frame(&LightInputs {
            armed: self.armed,
            position_qty: self.position_qty(&self.settings.symbol),
            pending: !self.pending.is_empty(),
            stale: self.is_stale(),
            blip,
            keymap: self.settings.keymap,
            custom: self
                .settings
                .key_colors
                .each_ref()
                .map(|c| lights::parse_color(c.as_deref())),
        });
        if self.pad.lights != Some(frame) {
            self.pad.lights = Some(frame);
            let _ = self.pad_out.try_send(PadOut::Lights(frame));
            self.dirty = true;
        }
    }

    fn is_stale(&self) -> bool {
        if !self.market_up {
            return true;
        }
        match self.quotes.get(&self.settings.symbol) {
            Some(q) => {
                (Utc::now() - q.ts).num_milliseconds() > self.settings.risk.stale_quote_ms as i64
            }
            None => true,
        }
    }

    // -- dispatch -----------------------------------------------------------------------------

    fn handle(&mut self, msg: Msg) {
        // Anything that can write order rows to the journal makes the cached rows stale.
        if matches!(
            msg,
            Msg::Ui(UiCmd::Act { .. }, _)
                | Msg::Pad(PadIn::Key { .. })
                | Msg::Account(AccountEvent::Update(_))
                | Msg::OrderDone { .. }
                | Msg::FlattenDone { .. }
                | Msg::Resolve { .. }
                | Msg::VenueReady(..)
        ) {
            self.recent_dirty = true;
        }
        match msg {
            Msg::Ui(cmd, reply) => {
                let r = self.ui(cmd);
                let _ = reply.send(r);
                self.dirty = true;
            }
            Msg::Market(ev) => self.on_market(ev),
            Msg::Account(AccountEvent::Update(u)) => self.on_trade_update(*u),
            Msg::Account(AccountEvent::Connection { up, detail }) => {
                self.account_up = up;
                if !up {
                    self.detail = format!("Order updates: {detail}");
                }
                self.dirty = true;
            }
            Msg::Pad(ev) => self.on_pad(ev),
            Msg::Focus(f) => {
                self.focused = f;
                if !f && self.settings.risk.disarm_on_blur && self.armed {
                    self.disarm("The window lost focus");
                }
                if self.settings.release_pad_when_unfocused && self.pad.widget {
                    let _ = self.pad_out.try_send(if f {
                        PadOut::Claim(self.labels())
                    } else {
                        PadOut::Release
                    });
                }
            }
            Msg::Tick => self.tick(),
            Msg::VenueReady(r, kind, gen) => self.venue_ready(r, kind, gen),
            Msg::Refreshed(r) => {
                let r = *r;
                if let Some(a) = r.account {
                    self.account = Some(a);
                }
                if let Some(c) = r.clock {
                    self.clock = Some(c);
                }
                if let Some(p) = r.positions {
                    let unstreamed = p.iter().any(|x| !self.streamed.contains(&x.symbol));
                    self.positions = p;
                    if unstreamed {
                        self.restream();
                    }
                }
                if let Some(o) = r.orders {
                    self.open_orders = o;
                }
                if let Some(e) = r.error {
                    self.error = Some(e);
                }
                self.dirty = true;
            }
            Msg::AssetLoaded(s, r) => {
                self.asset_loading.remove(&s);
                match r {
                    Ok(a) => {
                        self.assets.insert(s, a);
                    }
                    Err(e) => self.flash("warn", format!("{s}: {e}")),
                }
                self.dirty = true;
            }
            Msg::QuoteLoaded(q) => {
                let newer = self.quotes.get(&q.symbol).is_none_or(|old| q.ts > old.ts);
                if newer {
                    self.quotes.insert(q.symbol.clone(), q);
                    self.dirty = true;
                }
            }
            Msg::PrevClose(s, c) => {
                self.prev_close.insert(s, c);
                self.dirty = true;
            }
            Msg::MarketStream { generation, result } => {
                if generation == self.generation {
                    match result {
                        Ok(h) => self.market_stream = Some(h),
                        Err(e) => self.error = Some(format!("Market data: {e}")),
                    }
                }
            }
            Msg::AccountStream { generation, result } => {
                if generation == self.venue_gen {
                    match result {
                        Ok(h) => self.account_stream = Some(h),
                        Err(e) => self.detail = format!("Order updates: {e}"),
                    }
                }
            }
            Msg::OrderDone { cid, result } => self.order_done(cid, result),
            Msg::FlattenDone {
                symbol,
                result,
                intent,
            } => self.flatten_done(symbol, result, *intent),
            Msg::Resolve {
                cid,
                result,
                started,
            } => self.resolved(cid, result, started),
        }
        self.update_lights();
    }

    fn holds(&self, symbol: &str) -> bool {
        self.positions.iter().any(|p| p.symbol == symbol)
    }

    fn on_market(&mut self, ev: MarketEvent) {
        match ev {
            MarketEvent::Quote(q) => {
                // A held symbol moves live P&L and equity even when it is not on screen.
                let sel = q.symbol == self.settings.symbol || self.holds(&q.symbol);
                self.quotes.insert(q.symbol.clone(), q);
                if sel {
                    self.dirty = true;
                }
            }
            MarketEvent::Trade(t) => {
                let sel = t.symbol == self.settings.symbol || self.holds(&t.symbol);
                self.trades.insert(t.symbol.clone(), t);
                if sel {
                    self.dirty = true;
                }
            }
            MarketEvent::Bar(b) => {
                if b.symbol == self.settings.symbol {
                    let _ = self.app.emit("bar", &b);
                }
            }
            MarketEvent::Connection { up, detail } => {
                self.market_up = up;
                self.market_down_since = if up {
                    None
                } else {
                    self.market_down_since.or(Some(Instant::now()))
                };
                self.detail = detail;
                self.dirty = true;
            }
        }
    }

    fn tick(&mut self) {
        if self.broker.is_some()
            && self
                .last_refresh
                .is_none_or(|t| t.elapsed() >= REFRESH_EVERY)
        {
            self.refresh();
        }
        if self.armed {
            if self
                .market_down_since
                .is_some_and(|t| t.elapsed() >= DATA_LOSS_DISARM)
            {
                self.disarm("Lost the market data feed");
            }
            let idle = Duration::from_secs(self.settings.risk.idle_disarm_minutes as u64 * 60);
            if self.settings.risk.idle_disarm_minutes > 0 && self.last_activity.elapsed() >= idle {
                self.disarm("Idle for too long");
            }
            if let Some(pnl) = self.day_pnl() {
                if pnl <= -self.settings.risk.daily_loss_limit {
                    self.disarm("The daily loss limit was reached");
                }
            }
        }
        if self
            .blip
            .is_some_and(|(_, at)| at.elapsed() > Duration::from_millis(1600))
        {
            self.blip = None;
        }
        // Keep the quote-age readout moving.
        if self.last_emit.elapsed() >= Duration::from_millis(500) {
            self.dirty = true;
        }
    }

    fn ui(&mut self, cmd: UiCmd) -> Result<Value, String> {
        match cmd {
            UiCmd::Snapshot => Ok(serde_json::to_value(self.view()).map_err(|e| e.to_string())?),
            UiCmd::SetCredentials { key_id, secret } => {
                let key_id = key_id.trim().to_string();
                let secret = secret.trim().to_string();
                if key_id.is_empty() || secret.is_empty() {
                    return Err("Enter both the key ID and the secret".into());
                }
                let warn = keys::looks_like_live_key(&key_id);
                keys::store(&Credentials { key_id, secret })?;
                self.settings.venue = Venue::Alpaca;
                self.save_settings();
                self.start_venue(Venue::Alpaca);
                Ok(json!({ "live_key_warning": warn }))
            }
            UiCmd::ClearCredentials => {
                keys::clear()?;
                self.settings.venue = Venue::Simulator;
                self.save_settings();
                self.start_venue(Venue::Simulator);
                Ok(Value::Null)
            }
            UiCmd::UseVenue(v) => {
                if v == Venue::Alpaca && keys::load().is_none() {
                    return Err("Add your Alpaca paper keys first".into());
                }
                self.settings.venue = v;
                self.save_settings();
                self.start_venue(v);
                Ok(Value::Null)
            }
            UiCmd::Select(symbol) => {
                let s = symbol.trim().to_ascii_uppercase();
                if s.is_empty() {
                    return Err("Empty symbol".into());
                }
                if s != self.settings.symbol {
                    self.disarm("Changed symbol");
                    self.settings.symbol = s.clone();
                    self.save_settings();
                    self.restream();
                    self.load_symbol(&s);
                }
                Ok(Value::Null)
            }
            UiCmd::Arm => self.arm().map(|_| Value::Null),
            UiCmd::Disarm => {
                self.disarm("Disarmed");
                Ok(Value::Null)
            }
            UiCmd::SetSize(size) => {
                if size.value <= Decimal::ZERO {
                    return Err("Size must be above zero".into());
                }
                self.settings.size = size;
                self.save_settings();
                Ok(Value::Null)
            }
            UiCmd::Act { action, trigger } => self.act(action, &trigger).map(Value::String),
            UiCmd::CancelOrder(id) => {
                let b = self.broker.clone().ok_or("Not connected")?;
                self.spawn(async move {
                    let _ = b.cancel(&id).await;
                    Msg::Tick
                });
                self.refresh();
                Ok(Value::Null)
            }
            UiCmd::CancelAll => {
                let b = self.broker.clone().ok_or("Not connected")?;
                let ids: Vec<String> = self.open_orders.iter().map(|o| o.id.clone()).collect();
                self.spawn(async move {
                    for id in ids {
                        let _ = b.cancel(&id).await;
                    }
                    Msg::Tick
                });
                self.refresh();
                Ok(Value::Null)
            }
            UiCmd::SetRisk(r) => {
                if r.max_order_notional <= Decimal::ZERO
                    || r.max_position_notional <= Decimal::ZERO
                    || r.max_order_qty <= Decimal::ZERO
                {
                    return Err("Limits must be above zero".into());
                }
                self.settings.risk = r;
                self.save_settings();
                Ok(Value::Null)
            }
            UiCmd::SetKeys { keymap, colors } => {
                let colors = colors
                    .map(|c| c.and_then(|s| lights::parse_color(Some(&s)).map(|rgb| rgb.hex())));
                let layout_changed = keymap != self.settings.keymap;
                // Muscle memory no longer matches the keys: never stay armed through that.
                if layout_changed && self.armed {
                    self.disarm("The key layout changed");
                }
                self.settings.keymap = keymap;
                self.settings.key_colors = colors;
                self.save_settings();
                self.journal_event(
                    "keys_changed",
                    None,
                    json!({ "keymap": self.settings.keymap, "colors": self.settings.key_colors }),
                );
                if self.pad.claimed && layout_changed {
                    let _ = self.pad_out.try_send(PadOut::Claim(self.labels()));
                }
                self.pad.lights = None; // resend with the new colours
                Ok(Value::Null)
            }
            UiCmd::SetWatchlist(list) => {
                let mut clean: Vec<String> = Vec::new();
                for s in list {
                    let s = s.trim().to_ascii_uppercase();
                    if !s.is_empty() && !clean.contains(&s) {
                        clean.push(s);
                    }
                }
                clean.truncate(29);
                self.settings.watchlist = clean;
                self.save_settings();
                self.restream();
                for s in self.settings.watchlist.clone() {
                    if !self.prev_close.contains_key(&s) {
                        self.load_prev_close(&s);
                    }
                }
                Ok(Value::Null)
            }
            UiCmd::SetPrefs {
                theme,
                release_pad_when_unfocused,
                timeframe,
            } => {
                self.settings.theme = theme;
                self.settings.release_pad_when_unfocused = release_pad_when_unfocused;
                self.settings.timeframe = timeframe;
                self.save_settings();
                Ok(Value::Null)
            }
            UiCmd::ImportStockbot(path) => {
                let list = crate::stockbot::import_watchlist(std::path::Path::new(&path))?;
                let n = list.len();
                let mut merged = self.settings.watchlist.clone();
                for s in list {
                    if !merged.contains(&s) {
                        merged.push(s);
                    }
                }
                self.settings.stockbot_path = Some(path);
                self.ui(UiCmd::SetWatchlist(merged))?;
                Ok(json!(n))
            }
            UiCmd::Export => {
                let j = self.journal.as_ref().ok_or("Journal unavailable")?;
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
                let csv = exports_dir().join(format!("orders-{stamp}.csv"));
                let jsonl = exports_dir().join(format!("events-{stamp}.jsonl"));
                let n = j.export_csv(&csv).map_err(|e| e.to_string())?;
                let m = j.export_jsonl(&jsonl).map_err(|e| e.to_string())?;
                Ok(
                    json!({ "csv": csv.display().to_string(), "jsonl": jsonl.display().to_string(), "orders": n, "events": m, "folder": exports_dir().display().to_string() }),
                )
            }
        }
    }

    fn view(&self) -> DeskView {
        let sym = &self.settings.symbol;
        let quote = self.quotes.get(sym).cloned();
        let now = Utc::now();
        let live = self.live_positions();
        DeskView {
            venue: VenueView {
                kind: self.venue_kind,
                name: self
                    .broker
                    .as_ref()
                    .map(|b| b.name().to_string())
                    .unwrap_or_else(|| match self.venue_kind {
                        Venue::Alpaca => "Alpaca paper".into(),
                        Venue::Simulator => "Simulator".into(),
                    }),
                simulated: self
                    .broker
                    .as_ref()
                    .map(|b| b.is_simulated())
                    .unwrap_or(self.venue_kind == Venue::Simulator),
                connecting: self.connecting,
                market_up: self.market_up,
                account_up: self.account_up,
                detail: self.detail.clone(),
                has_keys: self.has_keys,
            },
            account: self.account.clone(),
            day_pnl: self.day_pnl(),
            clock: self.clock.clone(),
            extended_hours: actions::in_extended_window(now),
            symbol: sym.clone(),
            asset: self.assets.get(sym).cloned(),
            quote_age_ms: quote.as_ref().map(|q| (now - q.ts).num_milliseconds()),
            quote,
            last_trade: self.trades.get(sym).cloned(),
            stale: self.is_stale(),
            position: live.iter().find(|p| &p.symbol == sym).cloned(),
            position_mark: self
                .positions
                .iter()
                .find(|p| &p.symbol == sym)
                .map(|p| self.live_mark(p).1),
            positions: live.clone(),
            equity_live: self.live_equity(),
            session_realized: self.session_realized.round_dp(2),
            open_orders: self.open_orders.clone(),
            recent: self.recent.clone(),
            armed: self.armed,
            safe_reason: self.safe_reason.clone(),
            pending: self.pending.len(),
            unknown: self.unknown.clone(),
            settings: self.settings.clone(),
            watchlist: self
                .settings
                .watchlist
                .iter()
                .map(|s| {
                    let last = self
                        .trades
                        .get(s)
                        .map(|t| t.price)
                        .or_else(|| self.quotes.get(s).map(|q| q.mid()));
                    let change = match (last, self.prev_close.get(s)) {
                        (Some(l), Some(&pc)) if pc > 0.0 => {
                            l.to_string().parse::<f64>().ok().map(|l| l / pc - 1.0)
                        }
                        _ => None,
                    };
                    WatchItem {
                        symbol: s.clone(),
                        last: last.map(|l| l.to_string()),
                        change,
                        position: self
                            .positions
                            .iter()
                            .find(|p| &p.symbol == s)
                            .map(|p| p.qty.to_string()),
                    }
                })
                .collect(),
            pad: self.pad.clone(),
            error: self.error.clone(),
        }
    }

    fn emit(&mut self) {
        if self.recent_dirty {
            self.recent = self
                .journal
                .as_ref()
                .and_then(|j| j.recent_orders(40).ok())
                .unwrap_or_default();
            self.recent_dirty = false;
        }
        let _ = self.app.emit("desk", self.view());
        self.dirty = false;
        self.last_emit = Instant::now();
    }
}

/// "+$12.30" / "−$4.05" for toasts.
fn money(v: Decimal) -> String {
    let v = v.round_dp(2);
    let sign = if v > Decimal::ZERO {
        "+"
    } else if v < Decimal::ZERO {
        "−"
    } else {
        ""
    };
    format!("{sign}${:.2}", v.abs())
}

fn status_str(s: OrderStatus) -> &'static str {
    match s {
        OrderStatus::New => "new",
        OrderStatus::Accepted => "accepted",
        OrderStatus::PendingNew => "pending_new",
        OrderStatus::PartiallyFilled => "partially_filled",
        OrderStatus::Filled => "filled",
        OrderStatus::Canceled => "canceled",
        OrderStatus::Expired => "expired",
        OrderStatus::Rejected => "rejected",
        OrderStatus::PendingCancel => "pending_cancel",
        OrderStatus::Replaced => "replaced",
        OrderStatus::Other => "other",
    }
}

/// Is a key other than `key` held right now? A pad press while another key is held is a
/// gesture (all three keys together is the quick lock), never a trade.
fn another_key_held(pressed: &[bool; 3], key: u8) -> bool {
    pressed
        .iter()
        .enumerate()
        .any(|(i, &p)| p && i != key as usize)
}

#[cfg(test)]
mod tests {
    use super::another_key_held;

    #[test]
    fn a_press_with_another_key_held_is_a_gesture_not_a_trade() {
        // One key at a time trades.
        assert!(!another_key_held(&[false, false, false], 0));
        // The key's own earlier state does not count (a repeat of the same key).
        assert!(!another_key_held(&[true, false, false], 0));
        // Any other key held: the press is part of a gesture.
        assert!(another_key_held(&[true, false, false], 1));
        assert!(another_key_held(&[false, true, true], 0));
    }
}
