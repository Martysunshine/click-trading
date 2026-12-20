//! Alpaca paper keys in the operating system's credential store: Windows Credential Manager, the
//! macOS Keychain, or on Linux the desktop's Secret Service (GNOME Keyring, KWallet, KeePassXC).
//!
//! Click Trading uses only its **own** entries (service `click-trading`) and never reads another
//! program's keys: a trading bot sharing those keys would see orders it did not place, which a
//! careful bot treats as a fault.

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
        .map_err(|e| explain("save", e))?;
    entry(SECRET_USER)?
        .set_password(&c.secret)
        .map_err(|e| explain("save", e))
}

pub fn clear() -> Result<(), String> {
    for user in [KEY_USER, SECRET_USER] {
        match entry(user)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(explain("remove", e)),
        }
    }
    Ok(())
}

/// A credential-store error as the key dialog shows it.
fn explain(action: &str, e: keyring::Error) -> String {
    explain_on(std::env::consts::OS, action, e)
}

/// On Linux the store is whatever Secret Service the desktop runs, and there may be none, or it
/// may be locked: say what to do rather than pass on a D-Bus message. Windows keeps the store's
/// own words.
fn explain_on(os: &str, action: &str, e: keyring::Error) -> String {
    use keyring::Error::{NoStorageAccess, PlatformFailure};
    match (os, &e) {
        ("linux", PlatformFailure(_)) => format!(
            "Could not {action} the keys: the desktop keyring (Secret Service) did not answer. \
             Click Trading keeps the keys there; install or start GNOME Keyring, KWallet or \
             KeePassXC with its Secret Service enabled, then try again. ({e})"
        ),
        ("linux", NoStorageAccess(_)) => format!(
            "Could not {action} the keys: the desktop keyring is locked or refused access. \
             Unlock it, then try again. ({e})"
        ),
        ("macos", PlatformFailure(_) | NoStorageAccess(_)) => {
            format!("Could not {action} the keys in the macOS Keychain: {e}")
        }
        _ => e.to_string(),
    }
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
    fn only_touches_its_own_entries() {
        assert_eq!(SERVICE, "click-trading");
        // The one place an entry is opened uses SERVICE, so no other program's entry is reachable.
        let code = include_str!("keys.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        let opens: Vec<&str> = code.lines().filter(|l| l.contains("Entry::new(")).collect();
        assert_eq!(opens.len(), 1, "{opens:?}");
        assert!(opens[0].contains("Entry::new(SERVICE, user)"), "{opens:?}");
    }

    #[test]
    fn live_key_hint() {
        assert!(looks_like_live_key("AKXXXX"));
        assert!(!looks_like_live_key("PKXXXX"));
    }

    /// Built from error values only: nothing here touches a real credential store.
    #[test]
    fn keyring_failures_say_what_to_do() {
        let no_service = || {
            keyring::Error::PlatformFailure(
                "The name org.freedesktop.secrets was not provided by any .service files".into(),
            )
        };
        let linux = explain_on("linux", "save", no_service());
        assert!(linux.starts_with("Could not save the keys"), "{linux}");
        assert!(linux.contains("GNOME Keyring") && linux.contains("org.freedesktop.secrets"));

        let locked = keyring::Error::NoStorageAccess("collection is locked".into());
        let linux = explain_on("linux", "remove", locked);
        assert!(linux.starts_with("Could not remove the keys") && linux.contains("Unlock"));

        let mac = explain_on("macos", "save", no_service());
        assert!(mac.contains("macOS Keychain"), "{mac}");

        // Windows wording is unchanged, and so is every other kind of error.
        assert_eq!(
            explain_on("windows", "save", no_service()),
            no_service().to_string()
        );
        assert_eq!(
            explain_on("linux", "save", keyring::Error::NoEntry),
            keyring::Error::NoEntry.to_string()
        );
    }
}
