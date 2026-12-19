//! Alpaca paper keys in the operating system's credential store (Windows Credential Manager).
//!
//! Click Trading uses its **own** entry. It never reads the trading-stockbot's keys
//! (`ai-stock-trader/alpaca-paper`): that bot treats orders it did not place as a fault.

use broker::alpaca::Credentials;

pub const SERVICE: &str = "click-trading";
const KEY_USER: &str = "alpaca-paper:key-id";
const SECRET_USER: &str = "alpaca-paper:secret";

fn entry(user: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, user).map_err(|e| e.to_string())
}

pub fn load() -> Option<Credentials> {
    let key_id = entry(KEY_USER).ok()?.get_password().ok()?;
    let secret = entry(SECRET_USER).ok()?.get_password().ok()?;
    (!key_id.is_empty() && !secret.is_empty()).then_some(Credentials { key_id, secret })
}

pub fn store(c: &Credentials) -> Result<(), String> {
    entry(KEY_USER)?
        .set_password(&c.key_id)
        .map_err(|e| e.to_string())?;
    entry(SECRET_USER)?
        .set_password(&c.secret)
        .map_err(|e| e.to_string())
}

pub fn clear() -> Result<(), String> {
    for user in [KEY_USER, SECRET_USER] {
        match entry(user)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

/// Alpaca live keys usually start with "AK", paper keys with "PK". It is only a hint, so it is
/// used to warn, never to decide: the adapter can only reach the paper host anyway.
pub fn looks_like_live_key(key_id: &str) -> bool {
    key_id.trim().to_ascii_uppercase().starts_with("AK")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_shares_the_stockbot_entry() {
        assert_eq!(SERVICE, "click-trading");
        assert!(!SERVICE.contains("ai-stock-trader"));
        assert!(!include_str!("keys.rs")
            .lines()
            .any(|l| l.contains("Entry::new(\"ai-stock-trader")));
    }

    #[test]
    fn live_key_hint() {
        assert!(looks_like_live_key("AKXXXX"));
        assert!(!looks_like_live_key("PKXXXX"));
    }
}
