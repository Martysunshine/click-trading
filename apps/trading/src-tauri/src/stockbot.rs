//! Read-only import of the trading-stockbot's watchlist (`configs/market/watchlists.yaml`).
//!
//! Only reads. Stocks from Alpaca groups come over as-is; crypto groups become `<SYMBOL>/USD`;
//! CFD groups are skipped because they are not tradable on Alpaca.

use std::path::Path;

use serde_yaml::Value;

pub fn import_watchlist(repo: &Path) -> Result<Vec<String>, String> {
    let file = repo.join("configs").join("market").join("watchlists.yaml");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    parse(&text)
}

pub fn parse(text: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_yaml::from_str(text).map_err(|e| format!("watchlists.yaml: {e}"))?;
    let groups = v
        .get("groups")
        .and_then(Value::as_sequence)
        .ok_or("watchlists.yaml has no groups")?;
    let mut out = Vec::new();
    for g in groups {
        let source = g.get("source").and_then(Value::as_str).unwrap_or("");
        let id = g.get("id").and_then(Value::as_str).unwrap_or("");
        let crypto = id == "crypto" || source.contains("kraken") || source.contains("crypto");
        let stocks = source.starts_with("alpaca");
        if !crypto && !stocks {
            continue;
        }
        for inst in g
            .get("instruments")
            .and_then(Value::as_sequence)
            .into_iter()
            .flatten()
        {
            let Some(sym) = inst.get("symbol").and_then(Value::as_str) else {
                continue;
            };
            let sym = sym.trim().to_ascii_uppercase();
            let s = if crypto && !sym.contains('/') {
                format!("{sym}/USD")
            } else {
                sym
            };
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_stocks_and_crypto_and_skips_cfds() {
        let yaml = r#"
version: 1
groups:
  - id: stocks
    source: alpaca_iex
    instruments:
      - {symbol: AAPL, name: Apple}
      - {symbol: spy, name: SPDR}
  - id: crypto
    source: kraken_public
    instruments:
      - {symbol: BTC, name: Bitcoin, source_id: XBTUSD}
      - {symbol: ETH, name: Ether}
  - id: cfds
    source: capital_demo
    instruments:
      - {symbol: GOLD, name: Gold}
"#;
        assert_eq!(
            parse(yaml).unwrap(),
            vec!["AAPL", "SPY", "BTC/USD", "ETH/USD"]
        );
    }
}
