//! Click Trading's journal: every session, key press, order intent, broker answer and fill.
//!
//! `events` and `fills` are append-only. `orders` is a projection (one row per order, updated as
//! the broker reports progress) kept for fast display and export; the full history of every
//! change is in `events`. Money is stored as decimal strings, never floats.

use std::path::Path;

use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum JournalError {
    #[error("journal database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("journal file: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, JournalError>;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    started_at TEXT NOT NULL,
    ended_at TEXT,
    venue TEXT NOT NULL,
    app_version TEXT NOT NULL,
    seq INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    ts TEXT NOT NULL,
    kind TEXT NOT NULL,
    symbol TEXT,
    data TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS orders (
    client_order_id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    created_at TEXT NOT NULL,
    venue TEXT NOT NULL,
    symbol TEXT NOT NULL,
    action TEXT NOT NULL,
    side TEXT NOT NULL,
    qty TEXT NOT NULL,
    order_type TEXT NOT NULL,
    limit_price TEXT,
    trigger TEXT NOT NULL,
    bid TEXT,
    ask TEXT,
    last TEXT,
    position_before TEXT,
    broker_order_id TEXT,
    status TEXT NOT NULL,
    filled_qty TEXT NOT NULL DEFAULT '0',
    avg_price TEXT,
    error TEXT,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS fills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    client_order_id TEXT NOT NULL,
    ts TEXT NOT NULL,
    qty TEXT NOT NULL,
    price TEXT NOT NULL,
    position_qty TEXT
);
CREATE INDEX IF NOT EXISTS events_session ON events(session_id);
CREATE INDEX IF NOT EXISTS orders_created ON orders(created_at);
CREATE INDEX IF NOT EXISTS fills_order ON fills(client_order_id);
"#;

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// What the desk decided to send, with the market as it was at the moment of the click.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderIntent {
    pub client_order_id: String,
    pub symbol: String,
    /// `buy`, `sell` or `flatten`.
    pub action: String,
    pub side: String,
    pub qty: String,
    pub order_type: String,
    pub limit_price: Option<String>,
    /// What caused it: `pad`, `click`, `hotkey`.
    pub trigger: String,
    pub bid: Option<String>,
    pub ask: Option<String>,
    pub last: Option<String>,
    pub position_before: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderRow {
    pub client_order_id: String,
    pub created_at: String,
    pub venue: String,
    pub symbol: String,
    pub action: String,
    pub side: String,
    pub qty: String,
    pub order_type: String,
    pub limit_price: Option<String>,
    pub trigger: String,
    pub bid: Option<String>,
    pub ask: Option<String>,
    pub status: String,
    pub filled_qty: String,
    pub avg_price: Option<String>,
    pub error: Option<String>,
    pub updated_at: String,
}

pub struct Journal {
    conn: Connection,
    session: String,
    venue: String,
}

impl Journal {
    /// Open (creating if needed) the journal at `path` and start a new session.
    pub fn open(path: &Path, venue: &str, app_version: &str) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::start(Connection::open(path)?, venue, app_version)
    }

    pub fn open_in_memory(venue: &str, app_version: &str) -> Result<Self> {
        Self::start(Connection::open_in_memory()?, venue, app_version)
    }

    fn start(conn: Connection, venue: &str, app_version: &str) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(SCHEMA)?;
        let session = uuid::Uuid::now_v7().simple().to_string();
        conn.execute(
            "INSERT INTO sessions (id, started_at, venue, app_version) VALUES (?1, ?2, ?3, ?4)",
            params![session, now(), venue, app_version],
        )?;
        let j = Self {
            conn,
            session,
            venue: venue.to_string(),
        };
        j.event(
            "session_start",
            None,
            &serde_json::json!({ "venue": venue, "app_version": app_version }),
        )?;
        Ok(j)
    }

    pub fn session_id(&self) -> &str {
        &self.session
    }

    /// A unique, readable id for the next order: `ct-<yymmdd>-<session>-<n>`.
    /// The broker refuses a repeated id, which makes resubmission harmless.
    pub fn next_client_order_id(&self) -> Result<String> {
        let seq: i64 = self.conn.query_row(
            "UPDATE sessions SET seq = seq + 1 WHERE id = ?1 RETURNING seq",
            params![self.session],
            |r| r.get(0),
        )?;
        let date = Utc::now().format("%y%m%d");
        Ok(format!(
            "ct-{date}-{}-{seq}",
            &self.session[self.session.len() - 6..]
        ))
    }

    pub fn event(&self, kind: &str, symbol: Option<&str>, data: &Value) -> Result<()> {
        self.conn.execute(
            "INSERT INTO events (session_id, ts, kind, symbol, data) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![self.session, now(), kind, symbol, data.to_string()],
        )?;
        Ok(())
    }

    pub fn intent(&self, i: &OrderIntent) -> Result<()> {
        let ts = now();
        self.conn.execute(
            "INSERT INTO orders (client_order_id, session_id, created_at, venue, symbol, action, side, qty, order_type,
                                 limit_price, trigger, bid, ask, last, position_before, status, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 'intent', ?3)",
            params![
                i.client_order_id,
                self.session,
                ts,
                self.venue,
                i.symbol,
                i.action,
                i.side,
                i.qty,
                i.order_type,
                i.limit_price,
                i.trigger,
                i.bid,
                i.ask,
                i.last,
                i.position_before
            ],
        )?;
        self.event(
            "order_intent",
            Some(&i.symbol),
            &serde_json::to_value(i).unwrap_or(Value::Null),
        )
    }

    /// Record what the broker says about an order (accepted, partially filled, rejected, ...).
    pub fn order_update(
        &self,
        client_order_id: &str,
        broker_order_id: Option<&str>,
        status: &str,
        filled_qty: Option<&str>,
        avg_price: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE orders SET broker_order_id = COALESCE(?2, broker_order_id), status = ?3,
                    filled_qty = COALESCE(?4, filled_qty), avg_price = COALESCE(?5, avg_price),
                    error = COALESCE(?6, error), updated_at = ?7
             WHERE client_order_id = ?1",
            params![
                client_order_id,
                broker_order_id,
                status,
                filled_qty,
                avg_price,
                error,
                now()
            ],
        )?;
        self.event(
            "order_update",
            None,
            &serde_json::json!({ "client_order_id": client_order_id, "broker_order_id": broker_order_id, "status": status,
                                 "filled_qty": filled_qty, "avg_price": avg_price, "error": error }),
        )
    }

    pub fn fill(
        &self,
        client_order_id: &str,
        qty: &str,
        price: &str,
        position_qty: Option<&str>,
    ) -> Result<()> {
        // A fill can arrive twice (stream reconnect replays); keep one copy.
        let dup: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM fills WHERE client_order_id = ?1 AND qty = ?2 AND price = ?3 AND COALESCE(position_qty, '') = COALESCE(?4, '')",
                params![client_order_id, qty, price, position_qty],
                |r| r.get(0),
            )
            .optional()?;
        if dup.is_some() {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO fills (client_order_id, ts, qty, price, position_qty) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![client_order_id, now(), qty, price, position_qty],
        )?;
        Ok(())
    }

    pub fn known_order(&self, client_order_id: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM orders WHERE client_order_id = ?1",
                params![client_order_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn recent_orders(&self, limit: usize) -> Result<Vec<OrderRow>> {
        let mut st = self.conn.prepare(
            "SELECT client_order_id, created_at, venue, symbol, action, side, qty, order_type, limit_price, trigger,
                    bid, ask, status, filled_qty, avg_price, error, updated_at
             FROM orders ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit as i64], |r| {
            Ok(OrderRow {
                client_order_id: r.get(0)?,
                created_at: r.get(1)?,
                venue: r.get(2)?,
                symbol: r.get(3)?,
                action: r.get(4)?,
                side: r.get(5)?,
                qty: r.get(6)?,
                order_type: r.get(7)?,
                limit_price: r.get(8)?,
                trigger: r.get(9)?,
                bid: r.get(10)?,
                ask: r.get(11)?,
                status: r.get(12)?,
                filled_qty: r.get(13)?,
                avg_price: r.get(14)?,
                error: r.get(15)?,
                updated_at: r.get(16)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// One CSV row per order with fill summary and slippage against the touch at click time.
    /// Readable by spreadsheets and by DuckDB (`read_csv_auto`). Returns the number of rows.
    pub fn export_csv(&self, path: &Path) -> Result<usize> {
        let mut st = self.conn.prepare(
            "SELECT o.created_at, o.session_id, o.venue, o.client_order_id, o.broker_order_id, o.symbol, o.action, o.side,
                    o.qty, o.order_type, o.limit_price, o.trigger, o.bid, o.ask, o.last, o.position_before, o.status,
                    o.filled_qty, o.avg_price, o.error, o.updated_at,
                    CASE WHEN o.avg_price IS NULL THEN NULL
                         WHEN o.side = 'buy' AND o.ask IS NOT NULL THEN CAST(o.avg_price AS REAL) - CAST(o.ask AS REAL)
                         WHEN o.side = 'sell' AND o.bid IS NOT NULL THEN CAST(o.bid AS REAL) - CAST(o.avg_price AS REAL)
                    END AS slippage_per_unit
             FROM orders o ORDER BY o.created_at",
        )?;
        let headers = [
            "created_at",
            "session_id",
            "venue",
            "client_order_id",
            "broker_order_id",
            "symbol",
            "action",
            "side",
            "qty",
            "order_type",
            "limit_price",
            "trigger",
            "bid_at_click",
            "ask_at_click",
            "last_at_click",
            "position_before",
            "status",
            "filled_qty",
            "avg_fill_price",
            "error",
            "updated_at",
            "slippage_per_unit",
        ];
        let mut out = String::new();
        out.push_str(&headers.join(","));
        out.push('\n');
        let mut n = 0;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let cells: Vec<String> = (0..headers.len())
                .map(|i| match r.get_ref(i) {
                    Ok(rusqlite::types::ValueRef::Null) | Err(_) => String::new(),
                    Ok(rusqlite::types::ValueRef::Integer(v)) => v.to_string(),
                    Ok(rusqlite::types::ValueRef::Real(v)) => format!("{v:.8}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_string(),
                    Ok(rusqlite::types::ValueRef::Text(t)) => csv_cell(&String::from_utf8_lossy(t)),
                    Ok(rusqlite::types::ValueRef::Blob(_)) => String::new(),
                })
                .collect();
            out.push_str(&cells.join(","));
            out.push('\n');
            n += 1;
        }
        write_atomic(path, &out)?;
        Ok(n)
    }

    /// Every event as one JSON object per line. Returns the number of lines.
    pub fn export_jsonl(&self, path: &Path) -> Result<usize> {
        let mut st = self
            .conn
            .prepare("SELECT ts, session_id, kind, symbol, data FROM events ORDER BY id")?;
        let mut out = String::new();
        let mut n = 0;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let data: String = r.get(4)?;
            let line = serde_json::json!({
                "ts": r.get::<_, String>(0)?,
                "session_id": r.get::<_, String>(1)?,
                "kind": r.get::<_, String>(2)?,
                "symbol": r.get::<_, Option<String>>(3)?,
                "data": serde_json::from_str::<Value>(&data).unwrap_or(Value::String(data)),
            });
            out.push_str(&line.to_string());
            out.push('\n');
            n += 1;
        }
        write_atomic(path, &out)?;
        Ok(n)
    }

    pub fn end_session(&self) -> Result<()> {
        self.event("session_end", None, &Value::Null)?;
        self.conn.execute(
            "UPDATE sessions SET ended_at = ?2 WHERE id = ?1",
            params![self.session, now()],
        )?;
        Ok(())
    }
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn write_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent(j: &Journal, side: &str) -> OrderIntent {
        OrderIntent {
            client_order_id: j.next_client_order_id().unwrap(),
            symbol: "AAPL".into(),
            action: if side == "buy" {
                "buy".into()
            } else {
                "sell".into()
            },
            side: side.into(),
            qty: "10".into(),
            order_type: "market".into(),
            limit_price: None,
            trigger: "pad".into(),
            bid: Some("187.10".into()),
            ask: Some("187.12".into()),
            last: Some("187.11".into()),
            position_before: Some("0".into()),
        }
    }

    #[test]
    fn ids_are_unique_and_sequential() {
        let j = Journal::open_in_memory("sim", "test").unwrap();
        let a = j.next_client_order_id().unwrap();
        let b = j.next_client_order_id().unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with("ct-") && a.ends_with("-1") && b.ends_with("-2"));
    }

    #[test]
    fn order_lifecycle_and_csv_slippage() {
        let dir =
            std::env::temp_dir().join(format!("journal-test-{}", uuid::Uuid::new_v4().simple()));
        let j = Journal::open(&dir.join("j.db"), "sim", "test").unwrap();
        let buy = intent(&j, "buy");
        j.intent(&buy).unwrap();
        j.order_update(
            &buy.client_order_id,
            Some("b-1"),
            "accepted",
            None,
            None,
            None,
        )
        .unwrap();
        j.fill(&buy.client_order_id, "10", "187.15", Some("10"))
            .unwrap();
        j.fill(&buy.client_order_id, "10", "187.15", Some("10"))
            .unwrap(); // replayed: ignored
        j.order_update(
            &buy.client_order_id,
            None,
            "filled",
            Some("10"),
            Some("187.15"),
            None,
        )
        .unwrap();
        let sell = intent(&j, "sell");
        j.intent(&sell).unwrap();
        j.order_update(
            &sell.client_order_id,
            None,
            "rejected",
            None,
            None,
            Some("insufficient qty"),
        )
        .unwrap();

        let rows = j.recent_orders(10).unwrap();
        assert_eq!(rows.len(), 2);
        let filled = rows
            .iter()
            .find(|r| r.client_order_id == buy.client_order_id)
            .unwrap();
        assert_eq!(filled.status, "filled");
        assert_eq!(filled.avg_price.as_deref(), Some("187.15"));
        assert!(j.known_order(&sell.client_order_id).unwrap());

        let csv = dir.join("orders.csv");
        assert_eq!(j.export_csv(&csv).unwrap(), 2);
        let text = std::fs::read_to_string(&csv).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("created_at,session_id,venue,client_order_id"));
        // Bought at 187.15 against an ask of 187.12: 3 cents of slippage per share.
        assert!(lines[1].ends_with(",0.03"), "{}", lines[1]);
        assert!(lines[2].contains("insufficient qty"));

        let jl = dir.join("events.jsonl");
        let n = j.export_jsonl(&jl).unwrap();
        assert!(n >= 6);
        for line in std::fs::read_to_string(&jl).unwrap().lines() {
            let v: Value = serde_json::from_str(line).unwrap();
            assert!(v["kind"].is_string());
        }
        j.end_session().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn csv_escaping() {
        assert_eq!(csv_cell("plain"), "plain");
        assert_eq!(csv_cell("a,b"), "\"a,b\"");
        assert_eq!(csv_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
    }
}
