//! Symbol conventions. Click Trading uses Alpaca's order form everywhere: stocks as `AAPL`,
//! crypto as `BTC/USD`. Alpaca reports crypto positions without the slash (`BTCUSD`).

use crate::types::AssetClass;

const QUOTES: [&str; 4] = ["USDT", "USDC", "USD", "BTC"];

/// `BTCUSD` -> `BTC/USD` for crypto; anything else unchanged.
pub fn canonical(symbol: &str, class: AssetClass) -> String {
    let s = symbol.trim().to_ascii_uppercase();
    if class != AssetClass::Crypto || s.contains('/') {
        return s;
    }
    for q in QUOTES {
        if let Some(base) = s.strip_suffix(q) {
            if !base.is_empty() {
                return format!("{base}/{q}");
            }
        }
    }
    s
}

/// Guess the class from the symbol's shape (used before the asset is looked up).
pub fn guess_class(symbol: &str) -> AssetClass {
    if symbol.contains('/') {
        AssetClass::Crypto
    } else {
        AssetClass::UsEquity
    }
}

/// Form for URL paths: Alpaca accepts `BTCUSD` where a slash would break the path.
pub fn path_form(symbol: &str) -> String {
    symbol.replace('/', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crypto_symbols_round_trip() {
        assert_eq!(canonical("BTCUSD", AssetClass::Crypto), "BTC/USD");
        assert_eq!(canonical("ethusdt", AssetClass::Crypto), "ETH/USDT");
        assert_eq!(canonical("ETH/BTC", AssetClass::Crypto), "ETH/BTC");
        assert_eq!(canonical("aapl", AssetClass::UsEquity), "AAPL");
        assert_eq!(path_form("BTC/USD"), "BTCUSD");
        assert_eq!(guess_class("SOL/USD"), AssetClass::Crypto);
        assert_eq!(guess_class("NVDA"), AssetClass::UsEquity);
    }
}
