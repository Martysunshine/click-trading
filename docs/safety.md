# Safety rules

A device where one press sends an order needs rules that hold even when the person pressing is
tired, distracted or fast. These are enforced in code; the file names say where.

## Money

- **Paper only.** `crates/broker/src/alpaca.rs` hard-codes Alpaca's paper hosts. There is no
  live adapter and no setting that changes the host. `alpaca::tests::endpoints_are_paper_only`
  fails if a live trading host appears in the broker sources.
- **Keys** live in the system's credential store (Windows Credential Manager, the macOS Keychain,
  or the Secret Service on Linux) under Click Trading's own `click-trading/alpaca-paper:*` entries
  (`apps/trading/src-tauri/src/keys.rs`), never in a file. The trading-stockbot's keys are never
  read; `keys::tests::never_shares_the_stockbot_entry` asserts it. A key ID that looks like a live
  key triggers a warning.

## Pressing

All in `apps/trading/src-tauri/src/actions.rs` (pure, unit-tested) and `desk.rs`:

| Rule | Where |
| --- | --- |
| Nothing happens unless the desk is armed, and arming is an on-screen action | `desk::act_inner` |
| Disarm on focus loss, idle, lost data (4 s), daily loss limit, symbol or venue change, unknown order | `desk::tick`, `desk::handle` |
| One press never flips a position: reducing orders are capped at the position | `actions::plan` |
| Opening needs a sane quote younger than `stale_quote_ms`, spread under `max_spread_bps` | `actions::plan` |
| Caps: units per order, dollars per order, dollars per position | `actions::plan` |
| Opening stops at the daily loss limit; reducing is always allowed | `actions::plan` |
| Crypto is never shorted; shorts need a shortable, easy-to-borrow stock and a shorting-enabled account | `actions::plan` |
| No queued stock orders: refused when the market is fully closed; marketable limit with `extended_hours` in pre/post-market | `actions::plan` |
| Minimum gap between presses; one order per symbol in flight; key auto-repeat ignored | `desk::act_inner`, `App.tsx` |
| A pad press while another pad key is held is a gesture, never an order; an armed desk turns safe | `desk::on_pad`, `desk::another_key_held` |
| Locking the clicker (quick lock) makes the desk safe | `desk::on_pad` |

## Orders

- Every order carries a `client_order_id` from the journal (`ct-<date>-<session>-<n>`). The
  broker refuses a repeated id, so a duplicate submission cannot create a second order.
- A timeout or server error is an **unknown outcome**: the order is never resubmitted. The desk
  turns safe and looks the order up by `client_order_id` every 2 s for 30 s, then records whether it
  exists (`desk::resolve`).

## The pad

- The codec can only encode allowlisted commands; bootloader, factory reset, VID/PID, USB option
  bytes, passwords, scripts and HID injection are unreachable (`crates/clicker/src/v2.rs`).
- Flash is written only by an explicit "Save to pad".
- Trading mode switches the pad to a layer whose keys type nothing, so a press while trading can
  never land in another application. Any end of the Click Trading connection switches back.
  Replugging the pad resets it by itself.
- Quick lock moves the pad to a layer whose keys type nothing and whose lights are off; while
  locked no key reaches Click Trading. Unplugging the pad or restarting Click Widget unlocks it.

## Known limits

- If Click Widget itself is killed while Click Trading has the keys (or while it is reading the
  keys for quick lock, combos or PC actions), the pad stays on that layer until the widget
  restarts or the pad is replugged.
- An armed desk acts on the first key of a three-key press before the other keys arrive, so the
  quick-lock gesture should be done with the desk safe. The desk turns safe as soon as the second
  key lands.
- Holidays are not in the extended-hours check; Alpaca rejects orders on closed days.
- Free Alpaca market data is IEX only (a fraction of US volume) and at most 30 streamed symbols.
- The same code enforces these rules on Windows, macOS and Linux, but the pad's behaviour (layers,
  lights, quick lock) has been verified with the hardware on Windows only; the macOS and Linux
  builds are previews.
