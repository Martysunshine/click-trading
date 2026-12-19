//! Alpaca **paper** adapter.
//!
//! Every endpoint below is a compile-time constant pointing at Alpaca's paper environment or its
//! market-data service. There is deliberately no constructor that takes a base URL: this crate
//! cannot place a live order. Market data uses the free IEX feed for stocks.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use reqwest::{Method, StatusCode};
use rust_decimal::Decimal;
use serde_json::{json, Value};
use tokio::sync::{mpsc, RwLock};
use tokio_tungstenite::tungstenite::Message;

use crate::symbols::{canonical, path_form};
use crate::types::*;
use crate::{Broker, BrokerError, Result, StreamHandle};

pub const TRADING_HOST: &str = "https://paper-api.alpaca.markets";
pub const TRADING_STREAM: &str = "wss://paper-api.alpaca.markets/stream";
pub const DATA_HOST: &str = "https://data.alpaca.markets";
pub const STOCK_STREAM: &str = "wss://stream.data.alpaca.markets/v2/iex";
pub const CRYPTO_STREAM: &str = "wss://stream.data.alpaca.markets/v1beta3/crypto/us";
pub const TEST_STREAM: &str = "wss://stream.data.alpaca.markets/v2/test";

/// The free plan streams at most 30 stock symbols.
pub const MAX_STOCK_STREAM_SYMBOLS: usize = 30;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone)]
pub struct Credentials {
    pub key_id: String,
    pub secret: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let tail: String = self
            .key_id
            .chars()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        write!(f, "Credentials(key …{tail})")
    }
}

pub struct AlpacaPaper {
    http: reqwest::Client,
    creds: Credentials,
    /// Active assets, loaded once for symbol search.
    assets: RwLock<Option<Arc<Vec<Asset>>>>,
}

impl AlpacaPaper {
    pub fn new(creds: Credentials) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("click-trading/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| BrokerError::Unsupported(e.to_string()))?;
        Ok(Self {
            http,
            creds,
            assets: RwLock::new(None),
        })
    }

    async fn call(
        &self,
        method: Method,
        url: String,
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<(StatusCode, Value)> {
        let mut req = self
            .http
            .request(method, &url)
            .header("APCA-API-KEY-ID", &self.creds.key_id)
            .header("APCA-API-SECRET-KEY", &self.creds.secret)
            .query(query);
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| BrokerError::Unknown(net_error(&e)))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| BrokerError::Unknown(net_error(&e)))?;
        let value = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or(Value::String(text))
        };
        Ok((status, value))
    }

    /// Map HTTP status to the error taxonomy. 4xx are definite; 5xx are unknown outcomes.
    fn check(status: StatusCode, v: Value) -> Result<Value> {
        if status.is_success() {
            return Ok(v);
        }
        let msg = v
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| v.to_string());
        Err(match status.as_u16() {
            // 401: bad keys. 403 is how Alpaca refuses an order (buying power, shorting, PDT).
            401 => BrokerError::Auth(msg),
            404 => BrokerError::NotFound(msg),
            400..=499 => BrokerError::Rejected(msg),
            _ => BrokerError::Unknown(format!("HTTP {status}: {msg}")),
        })
    }

    async fn get(&self, url: String, query: &[(&str, String)]) -> Result<Value> {
        let (s, v) = self.call(Method::GET, url, query, None).await?;
        Self::check(s, v)
    }

    async fn load_assets(&self) -> Result<Arc<Vec<Asset>>> {
        if let Some(a) = self.assets.read().await.clone() {
            return Ok(a);
        }
        let mut all = Vec::new();
        for class in ["us_equity", "crypto"] {
            let v = self
                .get(
                    format!("{TRADING_HOST}/v2/assets"),
                    &[("status", "active".into()), ("asset_class", class.into())],
                )
                .await?;
            if let Some(arr) = v.as_array() {
                all.extend(arr.iter().filter_map(parse_asset).filter(|a| a.tradable));
            }
        }
        let arc = Arc::new(all);
        *self.assets.write().await = Some(arc.clone());
        Ok(arc)
    }
}

fn net_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "timed out".into()
    } else if e.is_connect() {
        "could not connect".into()
    } else {
        e.to_string()
    }
}

// -- JSON helpers ------------------------------------------------------------------------------

/// Alpaca sends numbers as strings in trading responses and as numbers in market data.
pub fn dec(v: &Value) -> Option<Decimal> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n
            .to_string()
            .parse()
            .ok()
            .or_else(|| n.as_f64().and_then(|f| Decimal::try_from(f).ok())),
        _ => None,
    }
}

fn dec0(v: &Value) -> Decimal {
    dec(v).unwrap_or(Decimal::ZERO)
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn ts(v: &Value) -> DateTime<Utc> {
    v.as_str()
        .and_then(|x| DateTime::parse_from_rfc3339(x).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now)
}

fn class_of(v: &Value) -> AssetClass {
    match v.as_str() {
        Some("us_equity") => AssetClass::UsEquity,
        Some("crypto") => AssetClass::Crypto,
        _ => AssetClass::Other,
    }
}

fn f(v: &Value) -> f64 {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|x| x.parse().ok()))
        .unwrap_or(0.0)
}

pub fn parse_asset(v: &Value) -> Option<Asset> {
    let class = class_of(&v["class"]);
    Some(Asset {
        symbol: canonical(v["symbol"].as_str()?, class),
        name: s(&v["name"]),
        exchange: s(&v["exchange"]),
        class,
        tradable: v["tradable"].as_bool().unwrap_or(false),
        shortable: v["shortable"].as_bool().unwrap_or(false),
        easy_to_borrow: v["easy_to_borrow"].as_bool().unwrap_or(false),
        fractionable: v["fractionable"].as_bool().unwrap_or(false),
    })
}

pub fn parse_order(v: &Value) -> Result<Order> {
    let side = match v["side"].as_str() {
        Some("buy") => Side::Buy,
        Some("sell") => Side::Sell,
        other => return Err(BrokerError::Decode(format!("order side {other:?}"))),
    };
    let order_type = match v["type"].as_str().or_else(|| v["order_type"].as_str()) {
        Some("limit") => OrderType::Limit,
        _ => OrderType::Market,
    };
    let class = class_of(&v["asset_class"]);
    Ok(Order {
        id: s(&v["id"]),
        client_order_id: s(&v["client_order_id"]),
        symbol: canonical(&s(&v["symbol"]), class),
        side,
        qty: dec0(&v["qty"]),
        filled_qty: dec0(&v["filled_qty"]),
        filled_avg_price: dec(&v["filled_avg_price"]),
        limit_price: dec(&v["limit_price"]),
        order_type,
        status: OrderStatus::parse(v["status"].as_str().unwrap_or("")),
        created_at: ts(&v["created_at"]),
        updated_at: ts(&v["updated_at"]),
    })
}

pub fn parse_position(v: &Value) -> Position {
    let class = class_of(&v["asset_class"]);
    let mut qty = dec0(&v["qty"]);
    if v["side"].as_str() == Some("short") && qty > Decimal::ZERO {
        qty = -qty;
    }
    Position {
        symbol: canonical(&s(&v["symbol"]), class),
        qty,
        avg_entry_price: dec0(&v["avg_entry_price"]),
        market_value: dec0(&v["market_value"]),
        unrealized_pl: dec0(&v["unrealized_pl"]),
        current_price: dec0(&v["current_price"]),
        class,
    }
}

pub fn parse_account(v: &Value) -> Account {
    Account {
        id: s(&v["id"]),
        status: s(&v["status"]),
        equity: dec0(&v["equity"]),
        last_equity: dec0(&v["last_equity"]),
        cash: dec0(&v["cash"]),
        buying_power: dec0(&v["buying_power"]),
        shorting_enabled: v["shorting_enabled"].as_bool().unwrap_or(false),
        pattern_day_trader: v["pattern_day_trader"].as_bool().unwrap_or(false),
        trading_blocked: v["trading_blocked"].as_bool().unwrap_or(false),
        paper: true,
    }
}

fn parse_bar(symbol: &str, v: &Value) -> Bar {
    Bar {
        symbol: symbol.to_string(),
        t: ts(&v["t"]).timestamp(),
        o: f(&v["o"]),
        h: f(&v["h"]),
        l: f(&v["l"]),
        c: f(&v["c"]),
        v: f(&v["v"]),
    }
}

fn parse_quote(symbol: &str, v: &Value) -> Quote {
    Quote {
        symbol: symbol.to_string(),
        bid: dec0(&v["bp"]),
        ask: dec0(&v["ap"]),
        bid_size: dec0(&v["bs"]),
        ask_size: dec0(&v["as"]),
        ts: ts(&v["t"]),
    }
}

/// One market-data stream message (an element of the JSON array the server sends).
pub fn parse_stream_item(v: &Value) -> Option<MarketEvent> {
    let sym = v["S"].as_str()?;
    match v["T"].as_str()? {
        "q" => Some(MarketEvent::Quote(parse_quote(sym, v))),
        "t" => Some(MarketEvent::Trade(Trade {
            symbol: sym.to_string(),
            price: dec0(&v["p"]),
            size: dec0(&v["s"]),
            ts: ts(&v["t"]),
        })),
        "b" | "u" => Some(MarketEvent::Bar(parse_bar(sym, v))),
        _ => None,
    }
}

pub fn parse_trade_update(data: &Value) -> Result<TradeUpdate> {
    Ok(TradeUpdate {
        event: s(&data["event"]),
        order: parse_order(&data["order"])?,
        price: dec(&data["price"]),
        qty: dec(&data["qty"]),
        position_qty: dec(&data["position_qty"]),
        at: ts(&data["timestamp"]),
    })
}

fn order_body(req: &OrderRequest) -> Value {
    let mut b = json!({
        "symbol": req.symbol,
        "qty": req.qty.normalize().to_string(),
        "side": match req.side { Side::Buy => "buy", Side::Sell => "sell" },
        "type": match req.order_type { OrderType::Market => "market", OrderType::Limit => "limit" },
        "time_in_force": match req.time_in_force { TimeInForce::Day => "day", TimeInForce::Gtc => "gtc", TimeInForce::Ioc => "ioc" },
        "client_order_id": req.client_order_id,
    });
    if let Some(p) = req.limit_price {
        b["limit_price"] = json!(p.normalize().to_string());
    }
    if req.extended_hours {
        b["extended_hours"] = json!(true);
    }
    b
}

// -- the adapter -------------------------------------------------------------------------------

#[async_trait]
impl Broker for AlpacaPaper {
    fn name(&self) -> &'static str {
        "Alpaca paper"
    }

    fn is_simulated(&self) -> bool {
        false
    }

    async fn account(&self) -> Result<Account> {
        let v = self.get(format!("{TRADING_HOST}/v2/account"), &[]).await?;
        Ok(parse_account(&v))
    }

    async fn clock(&self) -> Result<Clock> {
        let v = self.get(format!("{TRADING_HOST}/v2/clock"), &[]).await?;
        Ok(Clock {
            is_open: v["is_open"].as_bool().unwrap_or(false),
            timestamp: ts(&v["timestamp"]),
            next_open: ts(&v["next_open"]),
            next_close: ts(&v["next_close"]),
        })
    }

    async fn positions(&self) -> Result<Vec<Position>> {
        let v = self
            .get(format!("{TRADING_HOST}/v2/positions"), &[])
            .await?;
        Ok(v.as_array()
            .map(|a| a.iter().map(parse_position).collect())
            .unwrap_or_default())
    }

    async fn open_orders(&self) -> Result<Vec<Order>> {
        let v = self
            .get(
                format!("{TRADING_HOST}/v2/orders"),
                &[
                    ("status", "open".into()),
                    ("limit", "200".into()),
                    ("direction", "desc".into()),
                ],
            )
            .await?;
        v.as_array()
            .map(|a| a.iter().map(parse_order).collect())
            .unwrap_or(Ok(vec![]))
    }

    async fn recent_orders(&self, limit: usize) -> Result<Vec<Order>> {
        let v = self
            .get(
                format!("{TRADING_HOST}/v2/orders"),
                &[
                    ("status", "all".into()),
                    ("limit", limit.min(500).to_string()),
                    ("direction", "desc".into()),
                ],
            )
            .await?;
        v.as_array()
            .map(|a| a.iter().map(parse_order).collect())
            .unwrap_or(Ok(vec![]))
    }

    async fn submit(&self, req: &OrderRequest) -> Result<Order> {
        let (status, v) = self
            .call(
                Method::POST,
                format!("{TRADING_HOST}/v2/orders"),
                &[],
                Some(order_body(req)),
            )
            .await?;
        let v = Self::check(status, v)?;
        parse_order(&v)
    }

    async fn order_by_client_id(&self, client_order_id: &str) -> Result<Option<Order>> {
        match self
            .get(
                format!("{TRADING_HOST}/v2/orders:by_client_order_id"),
                &[("client_order_id", client_order_id.into())],
            )
            .await
        {
            Ok(v) => parse_order(&v).map(Some),
            Err(BrokerError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn cancel(&self, order_id: &str) -> Result<()> {
        let (s, v) = self
            .call(
                Method::DELETE,
                format!("{TRADING_HOST}/v2/orders/{order_id}"),
                &[],
                None,
            )
            .await?;
        match Self::check(s, v) {
            Ok(_) => Ok(()),
            // Already filled or cancelled: nothing left to cancel.
            Err(BrokerError::Rejected(m)) if m.contains("filled") || m.contains("cancel") => Ok(()),
            Err(BrokerError::NotFound(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn close_position(&self, symbol: &str) -> Result<Option<Order>> {
        let (s, v) = self
            .call(
                Method::DELETE,
                format!("{TRADING_HOST}/v2/positions/{}", path_form(symbol)),
                &[],
                None,
            )
            .await?;
        match Self::check(s, v) {
            Ok(v) => parse_order(&v).map(Some),
            Err(BrokerError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn asset(&self, symbol: &str) -> Result<Asset> {
        let v = self
            .get(
                format!("{TRADING_HOST}/v2/assets/{}", path_form(symbol)),
                &[],
            )
            .await?;
        parse_asset(&v).ok_or_else(|| BrokerError::Decode("asset".into()))
    }

    async fn search_assets(&self, query: &str, limit: usize) -> Result<Vec<Asset>> {
        let q = query.trim().to_ascii_uppercase();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let all = self.load_assets().await?;
        let ql = query.trim().to_ascii_lowercase();
        let mut hits: Vec<(u8, &Asset)> = all
            .iter()
            .filter_map(|a| {
                let sym = a.symbol.as_str();
                let rank = if sym == q || path_form(sym) == q {
                    0
                } else if sym.starts_with(&q) {
                    1
                } else if a.name.to_ascii_lowercase().contains(&ql) {
                    2
                } else {
                    return None;
                };
                Some((rank, a))
            })
            .collect();
        hits.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then(a.1.symbol.len().cmp(&b.1.symbol.len()))
                .then(a.1.symbol.cmp(&b.1.symbol))
        });
        Ok(hits
            .into_iter()
            .take(limit)
            .map(|(_, a)| a.clone())
            .collect())
    }

    async fn bars(
        &self,
        symbol: &str,
        class: AssetClass,
        tf: Timeframe,
        limit: usize,
    ) -> Result<Vec<Bar>> {
        let lookback_days = match tf {
            Timeframe::Min1 | Timeframe::Min5 => 6,
            Timeframe::Min15 => 20,
            Timeframe::Hour1 => 60,
            Timeframe::Day1 => 800,
        };
        let start = (Utc::now() - chrono::Duration::days(lookback_days))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let mut q = vec![
            ("timeframe", tf.as_str().to_string()),
            ("limit", limit.min(10_000).to_string()),
            ("sort", "desc".into()),
            ("start", start),
        ];
        let mut bars: Vec<Bar> = match class {
            AssetClass::Crypto => {
                q.push(("symbols", symbol.to_string()));
                let v = self
                    .get(format!("{DATA_HOST}/v1beta3/crypto/us/bars"), &q)
                    .await?;
                v["bars"][symbol]
                    .as_array()
                    .map(|a| a.iter().map(|b| parse_bar(symbol, b)).collect())
                    .unwrap_or_default()
            }
            _ => {
                q.push(("feed", "iex".into()));
                q.push(("adjustment", "raw".into()));
                let v = self
                    .get(format!("{DATA_HOST}/v2/stocks/{symbol}/bars"), &q)
                    .await?;
                v["bars"]
                    .as_array()
                    .map(|a| a.iter().map(|b| parse_bar(symbol, b)).collect())
                    .unwrap_or_default()
            }
        };
        bars.reverse();
        Ok(bars)
    }

    async fn latest_quote(&self, symbol: &str, class: AssetClass) -> Result<Option<Quote>> {
        let q = match class {
            AssetClass::Crypto => {
                let v = self
                    .get(
                        format!("{DATA_HOST}/v1beta3/crypto/us/latest/quotes"),
                        &[("symbols", symbol.to_string())],
                    )
                    .await?;
                v["quotes"].get(symbol).map(|x| parse_quote(symbol, x))
            }
            _ => {
                let v = self
                    .get(
                        format!("{DATA_HOST}/v2/stocks/{symbol}/quotes/latest"),
                        &[("feed", "iex".into())],
                    )
                    .await?;
                v.get("quote").map(|x| parse_quote(symbol, x))
            }
        };
        Ok(q.filter(Quote::is_sane))
    }

    async fn stream_market(
        &self,
        symbols: Vec<(String, AssetClass)>,
        tx: mpsc::Sender<MarketEvent>,
    ) -> Result<StreamHandle> {
        let mut by_url: HashMap<&'static str, Vec<String>> = HashMap::new();
        for (sym, class) in symbols {
            let url = match class {
                AssetClass::Crypto => CRYPTO_STREAM,
                _ if sym == "FAKEPACA" => TEST_STREAM,
                _ => STOCK_STREAM,
            };
            let list = by_url.entry(url).or_default();
            if !list.contains(&sym) {
                list.push(sym);
            }
        }
        let mut tasks = Vec::new();
        for (url, mut syms) in by_url {
            if url == STOCK_STREAM {
                syms.truncate(MAX_STOCK_STREAM_SYMBOLS);
            }
            let creds = self.creds.clone();
            let tx = tx.clone();
            tasks.push(tokio::spawn(run_market_stream(url, creds, syms, tx)));
        }
        Ok(StreamHandle::new(tasks))
    }

    async fn stream_account(&self, tx: mpsc::Sender<AccountEvent>) -> Result<StreamHandle> {
        let creds = self.creds.clone();
        Ok(StreamHandle::new(vec![tokio::spawn(run_account_stream(
            creds, tx,
        ))]))
    }
}

// -- websockets --------------------------------------------------------------------------------

fn frame_text(m: Message) -> Option<String> {
    match m {
        Message::Text(t) => Some(t.to_string()),
        Message::Binary(b) => String::from_utf8(b.to_vec()).ok(),
        _ => None,
    }
}

async fn backoff(attempt: &mut u32) {
    let secs = (1u64 << (*attempt).min(5)).min(30);
    *attempt += 1;
    tokio::time::sleep(Duration::from_secs(secs)).await;
}

async fn run_market_stream(
    url: &'static str,
    creds: Credentials,
    symbols: Vec<String>,
    tx: mpsc::Sender<MarketEvent>,
) {
    let mut attempt = 0u32;
    loop {
        if tx.is_closed() {
            return;
        }
        match market_session(url, &creds, &symbols, &tx, &mut attempt).await {
            Ok(()) => {}
            Err(e) => {
                let _ = tx
                    .send(MarketEvent::Connection {
                        up: false,
                        detail: e,
                    })
                    .await;
            }
        }
        backoff(&mut attempt).await;
    }
}

async fn market_session(
    url: &str,
    creds: &Credentials,
    symbols: &[String],
    tx: &mpsc::Sender<MarketEvent>,
    attempt: &mut u32,
) -> std::result::Result<(), String> {
    let (ws, _) = tokio_tungstenite::connect_async(url)
        .await
        .map_err(|e| format!("connect: {e}"))?;
    let (mut sink, mut stream) = ws.split();
    let auth = json!({ "action": "auth", "key": creds.key_id, "secret": creds.secret });
    sink.send(Message::Text(auth.to_string().into()))
        .await
        .map_err(|e| e.to_string())?;
    let mut subscribed = false;
    while let Some(msg) = tokio::time::timeout(Duration::from_secs(60), stream.next())
        .await
        .map_err(|_| "no data for 60 s".to_string())?
    {
        let msg = msg.map_err(|e| e.to_string())?;
        if let Message::Ping(p) = &msg {
            let _ = sink.send(Message::Pong(p.clone())).await;
            continue;
        }
        let Some(text) = frame_text(msg) else {
            continue;
        };
        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        for item in items {
            match item["T"].as_str() {
                Some("success") if item["msg"] == "authenticated" && !subscribed => {
                    let sub = json!({ "action": "subscribe", "trades": symbols, "quotes": symbols, "bars": symbols, "updatedBars": symbols });
                    sink.send(Message::Text(sub.to_string().into()))
                        .await
                        .map_err(|e| e.to_string())?;
                    subscribed = true;
                }
                Some("subscription") => {
                    *attempt = 0;
                    let _ = tx
                        .send(MarketEvent::Connection {
                            up: true,
                            detail: format!("streaming {}", symbols.join(", ")),
                        })
                        .await;
                }
                Some("error") => {
                    let detail = format!(
                        "{} ({})",
                        item["msg"].as_str().unwrap_or("error"),
                        item["code"]
                    );
                    return Err(detail);
                }
                _ => {
                    if let Some(ev) = parse_stream_item(&item) {
                        if tx.send(ev).await.is_err() {
                            return Ok(());
                        }
                    }
                }
            }
        }
    }
    Err("stream closed".into())
}

async fn run_account_stream(creds: Credentials, tx: mpsc::Sender<AccountEvent>) {
    let mut attempt = 0u32;
    loop {
        if tx.is_closed() {
            return;
        }
        if let Err(e) = account_session(&creds, &tx, &mut attempt).await {
            let _ = tx
                .send(AccountEvent::Connection {
                    up: false,
                    detail: e,
                })
                .await;
        }
        backoff(&mut attempt).await;
    }
}

async fn account_session(
    creds: &Credentials,
    tx: &mpsc::Sender<AccountEvent>,
    attempt: &mut u32,
) -> std::result::Result<(), String> {
    let (ws, _) = tokio_tungstenite::connect_async(TRADING_STREAM)
        .await
        .map_err(|e| format!("connect: {e}"))?;
    let (mut sink, mut stream) = ws.split();
    let auth = json!({ "action": "auth", "key": creds.key_id, "secret": creds.secret });
    sink.send(Message::Text(auth.to_string().into()))
        .await
        .map_err(|e| e.to_string())?;
    // The trading stream is quiet when nothing happens; ping it so a dead link is noticed.
    let mut ping = tokio::time::interval(Duration::from_secs(20));
    loop {
        tokio::select! {
            _ = ping.tick() => {
                sink.send(Message::Ping(Vec::new().into())).await.map_err(|e| e.to_string())?;
            }
            msg = stream.next() => {
                let Some(msg) = msg else { return Err("stream closed".into()) };
                let msg = msg.map_err(|e| e.to_string())?;
                if let Message::Ping(p) = &msg {
                    let _ = sink.send(Message::Pong(p.clone())).await;
                    continue;
                }
                let Some(text) = frame_text(msg) else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                match v["stream"].as_str() {
                    Some("authorization") => {
                        if v["data"]["status"] != "authorized" {
                            return Err(format!("not authorised: {}", v["data"]));
                        }
                        let listen = json!({ "action": "listen", "data": { "streams": ["trade_updates"] } });
                        sink.send(Message::Text(listen.to_string().into())).await.map_err(|e| e.to_string())?;
                    }
                    Some("listening") => {
                        *attempt = 0;
                        let _ = tx.send(AccountEvent::Connection { up: true, detail: "order updates live".into() }).await;
                    }
                    Some("trade_updates") => {
                        if let Ok(u) = parse_trade_update(&v["data"]) {
                            if tx.send(AccountEvent::Update(Box::new(u))).await.is_err() {
                                return Ok(());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn endpoints_are_paper_only() {
        assert!(TRADING_HOST.starts_with("https://paper-api."));
        assert!(TRADING_STREAM.starts_with("wss://paper-api."));
        // No live trading host anywhere in this crate's sources.
        let live = ["https://", "api.alpaca.markets"].concat();
        for src in [
            include_str!("alpaca.rs"),
            include_str!("lib.rs"),
            include_str!("sim.rs"),
        ] {
            for line in src.lines() {
                assert!(
                    !line.contains(&live) || line.contains("paper-api"),
                    "live host found: {line}"
                );
            }
        }
    }

    #[test]
    fn parses_an_order() {
        let v: Value = serde_json::from_str(
            r#"{"id":"o1","client_order_id":"ct-1","symbol":"AAPL","asset_class":"us_equity","side":"sell",
                "qty":"10","filled_qty":"4","filled_avg_price":"187.25","limit_price":null,"type":"market",
                "status":"partially_filled","created_at":"2026-12-19T15:30:00.123456Z","updated_at":"2026-12-19T15:30:01Z"}"#,
        )
        .unwrap();
        let o = parse_order(&v).unwrap();
        assert_eq!(o.side, Side::Sell);
        assert_eq!(o.qty, dec!(10));
        assert_eq!(o.filled_qty, dec!(4));
        assert_eq!(o.filled_avg_price, Some(dec!(187.25)));
        assert_eq!(o.status, OrderStatus::PartiallyFilled);
        assert!(o.status.is_open());
    }

    #[test]
    fn parses_short_and_crypto_positions() {
        let short: Value = serde_json::from_str(
            r#"{"symbol":"TSLA","asset_class":"us_equity","qty":"-5","side":"short","avg_entry_price":"400",
                "market_value":"-1990","unrealized_pl":"10","current_price":"398"}"#,
        )
        .unwrap();
        assert_eq!(parse_position(&short).qty, dec!(-5));
        let short2: Value = serde_json::from_str(
            r#"{"symbol":"TSLA","asset_class":"us_equity","qty":"5","side":"short"}"#,
        )
        .unwrap();
        assert_eq!(parse_position(&short2).qty, dec!(-5));
        let crypto: Value = serde_json::from_str(
            r#"{"symbol":"BTCUSD","asset_class":"crypto","qty":"0.0012","side":"long"}"#,
        )
        .unwrap();
        let p = parse_position(&crypto);
        assert_eq!(p.symbol, "BTC/USD");
        assert_eq!(p.qty, dec!(0.0012));
    }

    #[test]
    fn parses_stream_items() {
        let q: Value = serde_json::from_str(r#"{"T":"q","S":"AAPL","bp":187.1,"ap":187.12,"bs":2,"as":3,"t":"2026-12-19T15:30:00Z"}"#).unwrap();
        match parse_stream_item(&q) {
            Some(MarketEvent::Quote(q)) => {
                assert_eq!(q.bid, dec!(187.1));
                assert_eq!(q.mid(), dec!(187.11));
            }
            other => panic!("{other:?}"),
        }
        let b: Value = serde_json::from_str(r#"{"T":"b","S":"BTC/USD","o":1,"h":2,"l":0.5,"c":1.5,"v":10,"t":"2026-12-19T15:30:00Z"}"#).unwrap();
        assert!(matches!(parse_stream_item(&b), Some(MarketEvent::Bar(b)) if b.c == 1.5));
    }

    #[test]
    fn order_body_shape() {
        let req = OrderRequest {
            client_order_id: "ct-x".into(),
            symbol: "BTC/USD".into(),
            side: Side::Buy,
            qty: dec!(0.0010),
            order_type: OrderType::Limit,
            limit_price: Some(dec!(95000.50)),
            time_in_force: TimeInForce::Gtc,
            extended_hours: false,
        };
        let b = order_body(&req);
        assert_eq!(b["qty"], "0.001");
        assert_eq!(b["limit_price"], "95000.5");
        assert_eq!(b["time_in_force"], "gtc");
        assert!(b.get("extended_hours").is_none());
    }

    #[test]
    fn http_status_taxonomy() {
        assert!(matches!(
            AlpacaPaper::check(
                StatusCode::FORBIDDEN,
                json!({"message":"insufficient buying power"})
            ),
            Err(BrokerError::Rejected(_))
        ));
        assert!(matches!(
            AlpacaPaper::check(StatusCode::UNAUTHORIZED, json!({"message":"unauthorized."})),
            Err(BrokerError::Auth(_))
        ));
        assert!(AlpacaPaper::check(StatusCode::BAD_GATEWAY, json!({}))
            .unwrap_err()
            .is_unknown_outcome());
        assert!(matches!(
            AlpacaPaper::check(StatusCode::NOT_FOUND, json!({"message":"order not found"})),
            Err(BrokerError::NotFound(_))
        ));
    }

    #[test]
    fn credentials_never_print_the_secret() {
        let c = Credentials {
            key_id: "PKABCDEFGH1234".into(),
            secret: "supersecret".into(),
        };
        let d = format!("{c:?}");
        assert!(!d.contains("supersecret") && !d.contains("PKABCDEFGH") && d.contains("1234"));
    }
}
