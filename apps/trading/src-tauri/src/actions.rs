//! What one press of Buy, Sell or Flatten turns into. Pure functions, fully unit-tested.
//!
//! Rules (in order):
//! - Buy while short covers, Sell while long reduces, and **one press never flips** a position:
//!   the order is capped at the size of the position it reduces. Press again to open the other way.
//! - Reducing a position is always allowed (subject to having a usable price). Opening or adding
//!   needs: a fresh, sane quote; a spread inside the limit; the order, quantity and resulting
//!   position inside the caps; the day's loss above the limit; shorting rules for sells.
//! - Stocks trade whole shares. Crypto trades units to 6 decimals and is never sold short.
//! - Stocks: market orders while the market is open; marketable limit orders flagged extended-hours
//!   in the pre/post-market window; refused when the market is fully closed (no queued orders).

use chrono::{DateTime, Utc};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use broker::{Asset, AssetClass, OrderType, Quote, Side, TimeInForce};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Buy,
    Sell,
    Flatten,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Buy => "BUY",
            Action::Sell => "SELL",
            Action::Flatten => "FLAT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SizeMode {
    /// Shares for stocks, units for crypto.
    Units,
    /// US dollars, converted at the touch.
    Notional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub mode: SizeMode,
    #[serde(with = "rust_decimal::serde::str")]
    pub value: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RiskConfig {
    #[serde(with = "rust_decimal::serde::str")]
    pub max_order_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub max_order_notional: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub max_position_notional: Decimal,
    /// Opening orders stop once the day's P&L is at or below minus this amount.
    #[serde(with = "rust_decimal::serde::str")]
    pub daily_loss_limit: Decimal,
    /// Refuse to open when the spread is wider than this (basis points of the mid).
    #[serde(with = "rust_decimal::serde::str")]
    pub max_spread_bps: Decimal,
    /// How far through the touch a marketable limit order may go (basis points).
    #[serde(with = "rust_decimal::serde::str")]
    pub limit_slippage_bps: Decimal,
    pub stale_quote_ms: u64,
    pub min_gap_ms: u64,
    pub idle_disarm_minutes: u32,
    pub disarm_on_blur: bool,
}

impl Default for RiskConfig {
    fn default() -> Self {
        Self {
            max_order_qty: Decimal::from(500),
            max_order_notional: Decimal::from(10_000),
            max_position_notional: Decimal::from(25_000),
            daily_loss_limit: Decimal::from(1_000),
            max_spread_bps: Decimal::from(50),
            limit_slippage_bps: Decimal::from(10),
            stale_quote_ms: 5_000,
            min_gap_ms: 250,
            idle_disarm_minutes: 15,
            disarm_on_blur: true,
        }
    }
}

/// Everything the decision depends on, captured at the moment of the press.
#[derive(Debug, Clone)]
pub struct Context<'a> {
    pub asset: &'a Asset,
    pub quote: Option<&'a Quote>,
    pub now: DateTime<Utc>,
    /// Signed: negative = short.
    pub position_qty: Decimal,
    pub market_open: bool,
    pub extended_hours: bool,
    pub shorting_enabled: bool,
    /// Today's P&L (equity minus yesterday's closing equity).
    pub day_pnl: Decimal,
}

/// An order to send (the desk adds the `client_order_id`).
#[derive(Debug, Clone, PartialEq)]
pub struct OrderSpec {
    pub symbol: String,
    pub side: Side,
    pub qty: Decimal,
    pub order_type: OrderType,
    pub limit_price: Option<Decimal>,
    pub time_in_force: TimeInForce,
    pub extended_hours: bool,
    /// True if this order moves the position towards zero.
    pub reduces: bool,
    pub reference_price: Decimal,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    Order(OrderSpec),
    /// Cancel open orders for the symbol and close the position at market.
    Flatten,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn refuse<T>(msg: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal(msg.into()))
}

/// The smallest price increment Alpaca accepts for the price level.
pub fn tick(price: Decimal) -> Decimal {
    if price >= Decimal::ONE {
        Decimal::new(1, 2)
    } else {
        Decimal::new(1, 4)
    }
}

fn round_to_tick(p: Decimal, up: bool) -> Decimal {
    let t = tick(p);
    let n = p / t;
    let n = if up { n.ceil() } else { n.floor() };
    (n * t).normalize()
}

fn qty_from_size(size: Size, asset: &Asset, price: Decimal) -> Decimal {
    let raw = match size.mode {
        SizeMode::Units => size.value,
        SizeMode::Notional => {
            if price.is_zero() {
                Decimal::ZERO
            } else {
                size.value / price
            }
        }
    };
    match asset.class {
        AssetClass::Crypto => raw.round_dp_with_strategy(6, RoundingStrategy::ToZero),
        _ => raw.trunc(),
    }
    .normalize()
}

pub fn plan(action: Action, size: Size, risk: &RiskConfig, ctx: &Context) -> Result<Plan, Refusal> {
    if action == Action::Flatten {
        return Ok(Plan::Flatten);
    }
    let asset = ctx.asset;
    if !asset.tradable {
        return refuse(format!("{} is not tradable", asset.symbol));
    }
    let side = if action == Action::Buy {
        Side::Buy
    } else {
        Side::Sell
    };
    let pos = ctx.position_qty;
    let reducing =
        (side == Side::Buy && pos < Decimal::ZERO) || (side == Side::Sell && pos > Decimal::ZERO);

    let Some(q) = ctx.quote.filter(|q| q.is_sane()) else {
        return refuse("No usable price yet for this symbol");
    };
    let age_ms = (ctx.now - q.ts).num_milliseconds();
    if age_ms > risk.stale_quote_ms as i64 {
        return refuse(format!(
            "The last price is {:.1} s old; waiting for fresh data",
            age_ms as f64 / 1000.0
        ));
    }
    let touch = if side == Side::Buy { q.ask } else { q.bid };

    // Order routing for the asset class and the market session.
    let (order_type, tif, ext) = match asset.class {
        AssetClass::Crypto => (OrderType::Market, TimeInForce::Gtc, false),
        _ if ctx.market_open => (OrderType::Market, TimeInForce::Day, false),
        _ if ctx.extended_hours => (OrderType::Limit, TimeInForce::Day, true),
        _ => return refuse("The US stock market is closed"),
    };

    let wanted = qty_from_size(size, asset, touch);
    if wanted <= Decimal::ZERO {
        return refuse(match asset.class {
            AssetClass::Crypto => "Size rounds down to zero units",
            _ => "Size is less than one share",
        });
    }

    let qty = if reducing {
        wanted.min(pos.abs())
    } else {
        // Opening or adding: every check applies.
        if ctx.day_pnl <= -risk.daily_loss_limit {
            return refuse(format!(
                "Daily loss limit reached ({}); only closing is allowed today",
                ctx.day_pnl.round_dp(2)
            ));
        }
        let mid = q.mid();
        if !mid.is_zero() {
            let spread_bps = (q.ask - q.bid) / mid * Decimal::from(10_000);
            if spread_bps > risk.max_spread_bps {
                return refuse(format!(
                    "Spread is {} bps, above the {} bps limit",
                    spread_bps.round_dp(1),
                    risk.max_spread_bps
                ));
            }
        }
        if side == Side::Sell {
            if asset.class == AssetClass::Crypto {
                return refuse("Crypto cannot be sold short");
            }
            if !ctx.shorting_enabled {
                return refuse("Shorting is not enabled on this account");
            }
            if !asset.shortable || !asset.easy_to_borrow {
                return refuse(format!("{} is not available to short", asset.symbol));
            }
        }
        if wanted > risk.max_order_qty {
            return refuse(format!(
                "Order of {wanted} is above the {} unit limit",
                risk.max_order_qty
            ));
        }
        let notional = wanted * touch;
        if notional > risk.max_order_notional {
            return refuse(format!(
                "Order value ${} is above the ${} limit",
                notional.round_dp(2),
                risk.max_order_notional
            ));
        }
        let after = (pos.abs() + wanted) * touch;
        if after > risk.max_position_notional {
            return refuse(format!(
                "Position would be ${}, above the ${} limit",
                after.round_dp(2),
                risk.max_position_notional
            ));
        }
        wanted
    };

    let limit_price = (order_type == OrderType::Limit).then(|| {
        let slip = risk.limit_slippage_bps / Decimal::from(10_000);
        match side {
            Side::Buy => round_to_tick(q.ask * (Decimal::ONE + slip), true),
            Side::Sell => round_to_tick(q.bid * (Decimal::ONE - slip), false),
        }
    });

    Ok(Plan::Order(OrderSpec {
        symbol: asset.symbol.clone(),
        side,
        qty,
        order_type,
        limit_price,
        time_in_force: tif,
        extended_hours: ext,
        reduces: reducing,
        reference_price: touch,
    }))
}

/// P&L locked in by a fill against a position (signed qty, average entry). Only the part of the
/// fill that reduces the position counts; a fill that opens or adds returns `None`.
pub fn realized_pnl(
    position_qty: Decimal,
    avg_entry: Decimal,
    side: Side,
    fill_qty: Decimal,
    fill_price: Decimal,
) -> Option<Decimal> {
    let reduces = (position_qty > Decimal::ZERO && side == Side::Sell)
        || (position_qty < Decimal::ZERO && side == Side::Buy);
    if !reduces {
        return None;
    }
    let closed = fill_qty.min(position_qty.abs());
    let direction = if position_qty > Decimal::ZERO {
        Decimal::ONE
    } else {
        Decimal::NEGATIVE_ONE
    };
    Some((fill_price - avg_entry) * closed * direction)
}

/// US pre-market and after-hours: weekdays 04:00-20:00 New York time.
pub fn in_extended_window(now: DateTime<Utc>) -> bool {
    use chrono::{Datelike, Timelike, Weekday};
    let ny = now.with_timezone(&chrono_tz::America::New_York);
    !matches!(ny.weekday(), Weekday::Sat | Weekday::Sun) && (4..20).contains(&ny.hour())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn stock(sym: &str) -> Asset {
        Asset {
            symbol: sym.into(),
            name: sym.into(),
            exchange: "NASDAQ".into(),
            class: AssetClass::UsEquity,
            tradable: true,
            shortable: true,
            easy_to_borrow: true,
            fractionable: true,
        }
    }

    fn coin() -> Asset {
        Asset {
            class: AssetClass::Crypto,
            shortable: false,
            easy_to_borrow: false,
            ..stock("BTC/USD")
        }
    }

    fn quote(bid: Decimal, ask: Decimal, now: DateTime<Utc>) -> Quote {
        Quote {
            symbol: "X".into(),
            bid,
            ask,
            bid_size: dec!(1),
            ask_size: dec!(1),
            ts: now,
        }
    }

    struct T {
        asset: Asset,
        q: Quote,
        now: DateTime<Utc>,
        pos: Decimal,
        open: bool,
        ext: bool,
        pnl: Decimal,
    }

    impl T {
        fn new(asset: Asset, bid: Decimal, ask: Decimal) -> Self {
            let now = Utc::now();
            Self {
                asset,
                q: quote(bid, ask, now),
                now,
                pos: dec!(0),
                open: true,
                ext: false,
                pnl: dec!(0),
            }
        }
        fn ctx(&self) -> Context<'_> {
            Context {
                asset: &self.asset,
                quote: Some(&self.q),
                now: self.now,
                position_qty: self.pos,
                market_open: self.open,
                extended_hours: self.ext,
                shorting_enabled: true,
                day_pnl: self.pnl,
            }
        }
        fn run(&self, a: Action, size: Size) -> Result<Plan, Refusal> {
            plan(a, size, &RiskConfig::default(), &self.ctx())
        }
    }

    fn units(v: Decimal) -> Size {
        Size {
            mode: SizeMode::Units,
            value: v,
        }
    }

    fn order(p: Result<Plan, Refusal>) -> OrderSpec {
        match p {
            Ok(Plan::Order(o)) => o,
            other => panic!("expected an order, got {other:?}"),
        }
    }

    #[test]
    fn buy_when_flat_opens_long_at_market() {
        let t = T::new(stock("AAPL"), dec!(187.10), dec!(187.12));
        let o = order(t.run(Action::Buy, units(dec!(10))));
        assert_eq!(
            (o.side, o.qty, o.order_type, o.time_in_force),
            (Side::Buy, dec!(10), OrderType::Market, TimeInForce::Day)
        );
        assert!(!o.reduces);
        assert_eq!(o.reference_price, dec!(187.12));
    }

    #[test]
    fn one_press_never_flips() {
        let mut t = T::new(stock("AAPL"), dec!(100), dec!(100.02));
        t.pos = dec!(-3);
        let o = order(t.run(Action::Buy, units(dec!(10))));
        assert_eq!((o.side, o.qty, o.reduces), (Side::Buy, dec!(3), true));
        t.pos = dec!(4);
        let o = order(t.run(Action::Sell, units(dec!(10))));
        assert_eq!((o.side, o.qty, o.reduces), (Side::Sell, dec!(4), true));
    }

    #[test]
    fn sell_when_flat_opens_a_short_only_if_allowed() {
        let mut t = T::new(stock("TSLA"), dec!(400), dec!(400.05));
        let o = order(t.run(Action::Sell, units(dec!(5))));
        assert_eq!((o.side, o.qty, o.reduces), (Side::Sell, dec!(5), false));
        t.asset.easy_to_borrow = false;
        assert!(t
            .run(Action::Sell, units(dec!(5)))
            .unwrap_err()
            .0
            .contains("not available to short"));
        let c = T::new(coin(), dec!(95000), dec!(95001));
        assert!(c
            .run(Action::Sell, units(dec!(0.01)))
            .unwrap_err()
            .0
            .contains("short"));
    }

    #[test]
    fn reducing_is_allowed_past_the_loss_limit_and_caps() {
        let mut t = T::new(stock("NVDA"), dec!(140), dec!(140.02));
        t.pnl = dec!(-5000);
        assert!(t
            .run(Action::Buy, units(dec!(1)))
            .unwrap_err()
            .0
            .contains("Daily loss"));
        t.pos = dec!(1000);
        let o = order(t.run(Action::Sell, units(dec!(1000))));
        assert!(o.reduces);
        assert_eq!(o.qty, dec!(1000));
    }

    #[test]
    fn caps_on_opening() {
        let t = T::new(stock("SPY"), dec!(600), dec!(600.05));
        assert!(t
            .run(Action::Buy, units(dec!(501)))
            .unwrap_err()
            .0
            .contains("unit limit"));
        assert!(t
            .run(Action::Buy, units(dec!(20)))
            .unwrap_err()
            .0
            .contains("Order value"));
        let mut t2 = T::new(stock("SPY"), dec!(600), dec!(600.05));
        t2.pos = dec!(30);
        assert!(t2
            .run(Action::Buy, units(dec!(15)))
            .unwrap_err()
            .0
            .contains("Position would be"));
    }

    #[test]
    fn stale_wide_and_missing_quotes_block_orders() {
        let mut t = T::new(stock("AMD"), dec!(120), dec!(120.02));
        t.q.ts = t.now - chrono::Duration::seconds(30);
        assert!(t
            .run(Action::Buy, units(dec!(1)))
            .unwrap_err()
            .0
            .contains("old"));
        let wide = T::new(stock("AMD"), dec!(100), dec!(101));
        assert!(wide
            .run(Action::Buy, units(dec!(1)))
            .unwrap_err()
            .0
            .contains("Spread"));
        let mut none = T::new(stock("AMD"), dec!(0), dec!(0));
        none.q.bid = dec!(0);
        assert!(none
            .run(Action::Buy, units(dec!(1)))
            .unwrap_err()
            .0
            .contains("No usable price"));
    }

    #[test]
    fn notional_sizing_and_rounding() {
        let t = T::new(stock("AAPL"), dec!(187.10), dec!(187.12));
        let o = order(t.run(
            Action::Buy,
            Size {
                mode: SizeMode::Notional,
                value: dec!(1000),
            },
        ));
        assert_eq!(o.qty, dec!(5)); // 1000 / 187.12 = 5.34 -> whole shares
        assert!(t
            .run(
                Action::Buy,
                Size {
                    mode: SizeMode::Notional,
                    value: dec!(100)
                }
            )
            .unwrap_err()
            .0
            .contains("less than one share"));
        let c = T::new(coin(), dec!(95000), dec!(95010));
        let o = order(c.run(
            Action::Buy,
            Size {
                mode: SizeMode::Notional,
                value: dec!(500),
            },
        ));
        assert_eq!(o.qty, dec!(0.005262)); // 500 / 95010, 6 dp toward zero
        assert_eq!(
            (o.order_type, o.time_in_force),
            (OrderType::Market, TimeInForce::Gtc)
        );
    }

    #[test]
    fn session_routing_for_stocks() {
        let mut t = T::new(stock("MSFT"), dec!(448.10), dec!(448.20));
        t.open = false;
        t.ext = true;
        let o = order(t.run(Action::Buy, units(dec!(2))));
        assert_eq!(o.order_type, OrderType::Limit);
        assert!(o.extended_hours);
        assert_eq!(o.limit_price, Some(dec!(448.65))); // 448.20 * 1.001 = 448.6482 -> up to the cent
        let s = order(t.run(Action::Sell, units(dec!(2))));
        assert_eq!(s.limit_price, Some(dec!(447.65))); // 448.10 * 0.999 = 447.6519 -> down
        t.ext = false;
        assert!(t
            .run(Action::Buy, units(dec!(2)))
            .unwrap_err()
            .0
            .contains("closed"));
        // Crypto trades around the clock.
        let mut c = T::new(coin(), dec!(95000), dec!(95001));
        c.open = false;
        assert!(c.run(Action::Buy, units(dec!(0.001))).is_ok());
    }

    #[test]
    fn flatten_is_always_a_plan() {
        let t = T::new(stock("AAPL"), dec!(0), dec!(0));
        assert_eq!(t.run(Action::Flatten, units(dec!(1))), Ok(Plan::Flatten));
    }

    #[test]
    fn realized_pnl_counts_only_the_closing_part() {
        // Long 10 @ 100, sell 4 @ 103: +12.
        assert_eq!(
            realized_pnl(dec!(10), dec!(100), Side::Sell, dec!(4), dec!(103)),
            Some(dec!(12))
        );
        // Short 5 @ 400, buy 5 @ 401.50: -7.50.
        assert_eq!(
            realized_pnl(dec!(-5), dec!(400), Side::Buy, dec!(5), dec!(401.50)),
            Some(dec!(-7.50))
        );
        // A fill bigger than the position only realizes the position's size.
        assert_eq!(
            realized_pnl(dec!(3), dec!(10), Side::Sell, dec!(8), dec!(11)),
            Some(dec!(3))
        );
        // Opening or adding realizes nothing.
        assert_eq!(
            realized_pnl(dec!(0), dec!(0), Side::Buy, dec!(1), dec!(5)),
            None
        );
        assert_eq!(
            realized_pnl(dec!(2), dec!(5), Side::Buy, dec!(1), dec!(6)),
            None
        );
    }

    #[test]
    fn ticks() {
        assert_eq!(tick(dec!(12.5)), dec!(0.01));
        assert_eq!(tick(dec!(0.35)), dec!(0.0001));
        assert_eq!(round_to_tick(dec!(0.351249), true), dec!(0.3513));
    }

    #[test]
    fn extended_window_in_new_york_time() {
        use chrono::TimeZone;
        // Friday 18 Dec 2026, 08:00 New York (EST, UTC-5) = 13:00 UTC: pre-market.
        assert!(in_extended_window(
            Utc.with_ymd_and_hms(2026, 12, 18, 13, 0, 0).unwrap()
        ));
        // 21:00 New York = 02:00 UTC next day: closed.
        assert!(!in_extended_window(
            Utc.with_ymd_and_hms(2026, 12, 19, 2, 0, 0).unwrap()
        ));
        // Saturday.
        assert!(!in_extended_window(
            Utc.with_ymd_and_hms(2026, 12, 19, 15, 0, 0).unwrap()
        ));
    }
}
