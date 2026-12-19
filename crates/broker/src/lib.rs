//! Broker abstraction for Click Trading.
//!
//! - [`alpaca::AlpacaPaper`]: Alpaca's **paper** environment. The host is a compile-time constant;
//!   there is no live adapter and no way to configure another endpoint.
//! - [`sim::Simulator`]: a self-contained market and broker for demo mode and tests.
//!
//! Errors distinguish a definite rejection (the order certainly does not exist) from an unknown
//! outcome (a timeout or a server error after the request left), which callers must resolve by
//! looking the order up by its `client_order_id` instead of retrying.

pub mod alpaca;
pub mod sim;
pub mod symbols;
pub mod types;

use async_trait::async_trait;
use thiserror::Error;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

pub use types::*;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BrokerError {
    /// The broker refused the request; nothing happened.
    #[error("{0}")]
    Rejected(String),
    #[error("not authorised: {0}")]
    Auth(String),
    #[error("not found: {0}")]
    NotFound(String),
    /// The request may or may not have taken effect (timeout, connection drop, 5xx).
    #[error("no definite answer from the broker: {0}")]
    Unknown(String),
    #[error("unexpected response: {0}")]
    Decode(String),
    #[error("{0}")]
    Unsupported(String),
}

impl BrokerError {
    pub fn is_unknown_outcome(&self) -> bool {
        matches!(self, BrokerError::Unknown(_))
    }
}

pub type Result<T> = std::result::Result<T, BrokerError>;

/// Background stream tasks; dropping the handle stops them.
pub struct StreamHandle {
    tasks: Vec<JoinHandle<()>>,
}

impl StreamHandle {
    pub fn new(tasks: Vec<JoinHandle<()>>) -> Self {
        Self { tasks }
    }
    pub fn empty() -> Self {
        Self { tasks: Vec::new() }
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

#[async_trait]
pub trait Broker: Send + Sync {
    /// Human name, e.g. "Alpaca paper".
    fn name(&self) -> &'static str;
    /// True for the simulator: no real account behind it.
    fn is_simulated(&self) -> bool;

    async fn account(&self) -> Result<Account>;
    async fn clock(&self) -> Result<Clock>;
    async fn positions(&self) -> Result<Vec<Position>>;
    async fn open_orders(&self) -> Result<Vec<Order>>;
    async fn recent_orders(&self, limit: usize) -> Result<Vec<Order>>;
    async fn submit(&self, req: &OrderRequest) -> Result<Order>;
    async fn order_by_client_id(&self, client_order_id: &str) -> Result<Option<Order>>;
    async fn cancel(&self, order_id: &str) -> Result<()>;
    /// Close the whole position in `symbol` at market. `Ok(None)` if there was none.
    async fn close_position(&self, symbol: &str) -> Result<Option<Order>>;
    async fn asset(&self, symbol: &str) -> Result<Asset>;
    async fn search_assets(&self, query: &str, limit: usize) -> Result<Vec<Asset>>;
    async fn bars(
        &self,
        symbol: &str,
        class: AssetClass,
        tf: Timeframe,
        limit: usize,
    ) -> Result<Vec<Bar>>;
    async fn latest_quote(&self, symbol: &str, class: AssetClass) -> Result<Option<Quote>>;
    /// Stream quotes, trades and minute bars for `symbols`, replacing any earlier subscription
    /// held by the returned handle.
    async fn stream_market(
        &self,
        symbols: Vec<(String, AssetClass)>,
        tx: mpsc::Sender<MarketEvent>,
    ) -> Result<StreamHandle>;
    /// Stream order updates for the account.
    async fn stream_account(&self, tx: mpsc::Sender<AccountEvent>) -> Result<StreamHandle>;
}
