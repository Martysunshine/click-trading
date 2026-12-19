# Click Trading

Fast manual trading driven by a 3-key USB macro pad (a SayoDevice 1x3P, "the clicker"), plus a
desktop widget that sets the pad's keys and lights.

| App | What it is |
| --- | --- |
| **Click Trading** (`apps/trading`) | Real-time trading desk: pick an instrument, go long or short, flatten in one press. Alpaca **paper** account, or a built-in simulator with no account. |
| **Click Widget** (`apps/widget`) | Tray app with a pop-up panel: what each key does and how it lights up when Click Trading is not in control. Owns the pad. |
| `clicker` CLI (`tools/clicker-cli`) | Probe, back up and restore the pad. |

Documentation: [user guide](docs/user-guide.md) · [safety rules](docs/safety.md) ·
[the pad](docs/device.md) · [journal export](docs/export.md) ·
[relationship with trading-stockbot](docs/stockbot.md) · [building and shipping](docs/release.md)

## Safety first

- **Paper only.** The broker adapter is hard-wired to Alpaca's paper host. There is no live adapter
  and no setting to point it anywhere else.
- **Use a separate Alpaca paper account** from the one the trading-stockbot uses: the bot treats
  any order it did not place as a reconciliation failure and pauses itself.
- **Keys do nothing until you arm the desk on screen**, and it disarms itself on focus loss, idle,
  lost data or the daily loss limit.
- **The pad's flash is only written when you press "Save to device".** Everything else lives in the
  pad's RAM and is undone by unplugging it.

## The pad, in one paragraph

The pad exposes a vendor HID channel (usage page `0xFF11`) speaking SayoDevice "API v2". This repo
implements that protocol from the vendor's published spec, with an allowlist that makes
bootloader, factory-reset, VID/PID and password commands impossible to send. The pad has 5 layers;
trading mode switches to a layer whose keys type nothing, reads presses from the vendor channel,
and switches back the moment Click Trading goes away. Details: [docs/device.md](docs/device.md).

## Repository layout

```
apps/trading/        Click Trading (Tauri 2: Rust core + React UI)
apps/widget/         Click Widget  (Tauri 2: tray + pop-up panel)
crates/clicker/      SayoDevice codec, device transport, backups, widget<->trading messages
crates/broker/       Broker trait, Alpaca paper adapter, deterministic simulator
crates/journal/      Append-only SQLite journal and CSV/JSONL export
packages/ui/         Shared design tokens, primitives, chart and keycap components
tools/clicker-cli/   `clicker` command-line tool
docs/                Device notes, safety rules, export format, stockbot link
```

## Requirements

Windows 10/11, Rust (pinned by `rust-toolchain.toml`), Node 22+, pnpm 11, WebView2 (ships with
Windows 11), Visual Studio C++ Build Tools.

## The `clicker` tool

```bash
cargo run -p clicker-cli -- list                     # find the pad
cargo run -p clicker-cli -- info                     # everything it reports (read-only)
cargo run -p clicker-cli -- backup -o pad.json       # full snapshot (read-only)
cargo run -p clicker-cli -- restore pad.json         # show differences (dry run)
cargo run -p clicker-cli -- restore pad.json --apply # write back into RAM, verified
cargo run -p clicker-cli -- watch                    # print key presses and broadcasts
cargo run -p clicker-cli -- keystate --secs 10       # poll the physical key bitmap
cargo run -p clicker-cli -- lights --layer 4 00ff00 ffffff ff0000
cargo run -p clicker-cli -- layer 4                  # switch active layer (RAM only)
cargo run -p clicker-cli -- map 0 "Ctrl+X"           # remap a key (RAM unless --save)
```

## Tests

```bash
cargo test --workspace
pnpm -r test
```
