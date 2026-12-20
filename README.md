<p align="center">
  <img src="docs/media/hero.png" width="100%" alt="Click Trading by Red Orca: hardware-driven paper trading for Windows, macOS and Linux. A three-key clicker with BUY, SELL and FLAT keys glowing green, red and white in front of a trading chart">
</p>

<p align="center">
  <b>Real-time trading, one click at a time.</b><br>
  A trading desk for Windows, macOS and Linux with a Rust engine that turns a three-key USB macro pad into<br>
  one-press order entry, live P&amp;L and status lights, plus Click Widget, the tray app that configures the pad.
</p>

<p align="center">
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-RedOrca%20Noncommercial%201.0.0-C1121F?style=flat-square" alt="License: RedOrca Noncommercial 1.0.0"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-0078D4?style=flat-square" alt="Platform: Windows | macOS | Linux">
  <img src="https://img.shields.io/badge/Rust-1.99-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.99">
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2">
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=black" alt="React 19">
  <img src="https://img.shields.io/badge/TypeScript-7-3178C6?style=flat-square&logo=typescript&logoColor=white" alt="TypeScript 7">
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#click-trading">Click Trading</a> ·
  <a href="#click-widget">Click Widget</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#why-rust">Why Rust</a> ·
  <a href="#safety-model">Safety</a> ·
  <a href="#install-and-first-launch">Install</a> ·
  <a href="#building-from-source">Build</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="#faq">FAQ</a>
</p>

## Quick start

The repository holds two desktop apps. Run **Click Trading** to trade and **Click Widget** to set up the clicker; the desk reaches the clicker through the widget and starts it when needed.

| | Click Trading | Click Widget |
|:--|:--|:--|
| **What it is** | The trading desk: one press is one paper order, with live P&L, a streaming chart, risk checks and a journal | The clicker's tray app: key actions, lights, combos, quick lock, profiles and backups |
| **Download** | `Click-Trading_<version>_…` from [Releases](https://github.com/Martysunshine/click-trading/releases) | `Click-Widget_<version>_…` from [Releases](https://github.com/Martysunshine/click-trading/releases) |
| **Run from source** | `pnpm dev:trading` | `pnpm dev:widget` |
| **Build the installer** | `pnpm build:trading` | `pnpm build:widget` |
| **Code** | `apps/trading` | `apps/widget` |
| **Needs** | Nothing to try it: the simulator and on-screen keys are built in. The clicker connects through Click Widget; real market data needs an Alpaca paper account | The clicker, a SayoDevice 1x3P |

| System | File name ends in | Status |
|:--|:--|:--|
| Windows 10 and 11, x64 | `_windows_x64-setup.exe` · installs per user, no admin rights | Tested end to end with the clicker |
| macOS 11+, Apple Silicon and Intel | `_macos_universal.dmg` | Preview |
| Linux x86_64 | `_linux_amd64.deb` · Ubuntu 22.04+, Debian 12+<br>`_linux_x86_64.rpm` · Fedora, openSUSE<br>`_linux_x86_64.AppImage` · portable | Preview |

Click Trading for Windows, for example, is `Click-Trading_0.1.0_windows_x64-setup.exe`. **Preview** means built and unit-tested on that system, with the Linux packages inspected, but not yet verified with a physical clicker there. Each release lists checksums in `SHA256SUMS.txt`, and [Install and first launch](#install-and-first-launch) covers the first-run prompts.

```bash
# Requires Rust (rustup), Node.js 22.13+, pnpm 11 and Tauri's system packages
git clone https://github.com/Martysunshine/click-trading.git
cd click-trading
pnpm install
pnpm dev:trading      # Click Trading, opens in the simulator: no account or clicker needed
pnpm dev:widget       # Click Widget, starts in the tray and finds the clicker
pnpm build:trading    # installer for the system you are on, in target/release/bundle/
pnpm build:widget
```

**AI agents:** start with [AGENTS.md](AGENTS.md), the repository map with every command and the rules the code must keep.

## Overview

**Click Trading turns real-time order entry into a single physical click.** Three keys, **BUY**, **SELL** and **FLAT**, are wired straight into a Rust trading engine. One press is one order: sized, risk-checked and on its way in a single step. The light under every key shows the state of the desk before you press, so your eyes stay on the chart and your hand stays on the keys.

The desk streams live market data, marks your position to market on every update, and executes against Alpaca's paper-trading API or a built-in simulator. It is built for traders who want to drill execution and test intraday ideas on real market data without risking money, and for engineers interested in a Rust and Tauri desktop app that drives real USB hardware in real time.

> [!IMPORTANT]
> **Paper trading only.** Click Trading connects to Alpaca's paper-trading API (real market data, simulated fills) or to its built-in simulator, which needs no account. There is no live mode and no setting that enables one. Nothing in this repository is financial advice.

<p align="center">
  <a href="docs/media/clicker.mp4"><img src="docs/media/clicker.gif" width="720" alt="A finger presses the green BUY key on the clicker and a ring of green light ripples across the desk"></a>
  <br>
  <sub>Click the animation for the <a href="docs/media/clicker.mp4">full-quality video</a>. Product images in this README are renders with labelled keycaps; the real pad has blank keycaps.</sub>
</p>

## Click Trading

<p align="center">
  <img src="docs/media/trading-desk.png" width="100%" alt="Click Trading armed and long NVDA in the simulator: watchlist, streaming candlestick chart with the entry line, live position P&amp;L, on-screen BUY, SELL and FLAT keys, size presets and the activity log">
  <br>
  <sub>Armed and long on simulator data: watchlist, streaming 1-minute chart with the entry line, live position P&amp;L, on-screen keys whose captions show what a press will do, size presets and the activity log.</sub>
</p>

| Pad key | Keyboard | Action |
|:-:|:-:|:--|
| <kbd>BUY</kbd> | <kbd>Alt</kbd>+<kbd>B</kbd> | Buys the size per press. When short, buys back up to the short and never past flat. |
| <kbd>SELL</kbd> | <kbd>Alt</kbd>+<kbd>S</kbd> | Sells the size per press. When long, sells down to flat at most; when flat, opens a short. |
| <kbd>FLAT</kbd> | <kbd>Alt</kbd>+<kbd>F</kbd> | Cancels working orders in the symbol and closes the position at market. |
| | <kbd>Esc</kbd> | Makes the desk safe. |

On macOS the shortcuts use <kbd>Option</kbd> in place of <kbd>Alt</kbd>.

- **One press never flips a position.** From long 5 with a size of 10, SELL sells 5 and stops at flat. Going short takes a second press.
- **Live P&L.** Unrealized P&L is re-marked to the quote midpoint on every update and drives equity, today's P&L, the positions tab and the FLAT key's caption (`close 5 · +$12.30`). Session P&L shows what closing fills have realized since the desk connected, and each closing fill's notification shows what that trade made.
- **Streaming chart.** Candlesticks at 1m, 5m, 15m, 1h and 1D, with your entry price and working orders drawn on the chart.
- **Watchlist and symbol search.** Press <kbd>/</kbd> and type `AAPL` or `BTC/USD`. US stocks trade in the pre-market, regular and after-hours sessions; crypto trades around the clock.
- **Size per press** in shares (units for crypto) or dollars, with presets on <kbd>Alt</kbd>+<kbd>1</kbd> to <kbd>5</kbd> or a custom value.
- **Two venues.** The built-in simulator (no account, $100,000 starting balance, a market that never closes) or Alpaca paper (real market data, simulated fills).
- **Journal and export.** Every press (refused ones included), order, broker update and fill goes to a local SQLite journal. Export writes a CSV of orders and a JSONL of all events.
- **Remappable keys.** Drag an on-screen key onto another and the physical keys swap with it; hover over a key to change its action or colour.
- **No pad required.** The on-screen keys and the keyboard shortcuts do everything the pad does.

### From click to fill

1. **Press.** Click Widget reads the key over the pad's vendor HID interface and forwards it to Click Trading over a local channel. While the desk holds the pad, the key types nothing anywhere else.
2. **Decide.** The desk's actor takes user input on a priority channel, ahead of market data. A pure, unit-tested planner sizes the order and applies every rule: armed state, per-order and per-position caps, quote age, spread, the daily loss limit and the never-flip rule.
3. **Send.** The order goes to Alpaca's paper REST API, or to the simulator, with a deterministic client order id, so a retry can never create a duplicate.
4. **Confirm.** The fill arrives on the order-updates stream. The keys flash once, the position card and P&L update, and the journal records the press, the order, the fill and the market at the moment you pressed.
5. **Watch.** Quotes, trades and minute bars keep streaming. The screen refreshes up to ten times a second, and at once after anything you do.

### Status lights

<p align="center">
  <img src="docs/media/lights.png" width="100%" alt="Six renders of the clicker, one per state: safe in dim amber, armed and flat in green, red and white, long, short, rejected in red, and lights off">
</p>

In **SAFE** mode all three keys are dim amber and do nothing. When **ARMED**, BUY is green and SELL is red, and the FLAT key shows your position: dim white when flat, green when long, red when short. Custom colours chosen in a key's hover menu replace the defaults while the desk is armed, and the on-screen keycaps always show exactly what the pad shows.

| Lights (BUY · SELL · FLAT) | State |
|:-:|:--|
| 🟠&nbsp;🟠&nbsp;🟠 <sub>dim</sub> | **Safe.** The keys do nothing. |
| 🟢&nbsp;🔴&nbsp;⚪ | **Armed, flat.** Buy, sell, flatten. |
| 🟢&nbsp;🔴&nbsp;🟢 | **Armed, long.** |
| 🟢&nbsp;🔴&nbsp;🔴 | **Armed, short.** |
| <sub>current colours breathe</sub> | **Order working.** |
| ⚪&nbsp;⚪&nbsp;⚪ <sub>one flash</sub> | **Filled.** |
| 🔴&nbsp;🔴&nbsp;🔴 <sub>fast blink</sub> | **Refused** by the desk or **rejected** by the broker. |
| ⚫&nbsp;⚫&nbsp;⚫ | **Stale data.** Armed, but market data is stale. Don't press. |
| ⚫&nbsp;⚫&nbsp;⚫ | **Locked.** The pad is quick-locked; no press reaches any app or the desk. |

<p align="center">
  <img src="docs/media/arming.gif" width="640" alt="The clicker wakes up: dim amber, then green, red and white, then the FLAT key turns green, and back again">
  <br>
  <sub>A full cycle: safe, armed, long, flat, safe.</sub>
</p>

<p align="center">
  <img src="docs/media/trading-safe.png" width="49%" alt="The desk in SAFE mode, every key dim amber">
  <img src="docs/media/trading-short.png" width="49%" alt="The desk holding a short position, the FLAT key glowing red">
  <br>
  <sub><b>Left:</b> SAFE, every key dim amber and inactive. &nbsp; <b>Right:</b> armed and short, with the FLAT key red to match. Both on simulator data.</sub>
</p>

## Click Widget

<p align="center">
  <img src="docs/media/widget.png" width="100%" alt="Click Widget, three panels side by side: Keys, with an action and a light for each key; Combos, with actions for keys pressed together; and Settings">
  <br>
  <sub><b>Keys:</b> what each key does and how it lights up. &nbsp; <b>Combos:</b> actions for keys pressed together. &nbsp; <b>Settings:</b> plug-in behaviour, sign-in start, quick lock, theme and trading lights.</sub>
</p>

**The clicker's companion app.** Click Widget lives in the tray (the notification area on Windows, the menu bar on macOS, the AppIndicator tray on Linux). It sets what each key does and how it lights up, and hands the keys to Click Trading while the desk runs. Each key gets an action, and the four combinations (K1+K2, K2+K3, K1+K3 and all three) can each have another: up to seven actions from three keys.

| Action type | Examples | Works on any computer |
|:--|:--|:--|
| Shortcut | Copy, paste, undo, any recorded shortcut, and presets for each system: lock screen, screenshot, emoji, Task Manager, Spotlight, Overview and more | Yes, saved to the pad |
| Media | Volume, play/pause, next track, calculator, browser keys | Yes, saved to the pad |
| Pad control | Brightness up/down, lights on/off, next light effect | Yes, run by the pad |
| Developer | **Windows:** Terminal, PowerShell, Command Prompt (each also as admin), Claude Code, Task Manager, Device Manager, Services, VS Code<br>**macOS:** Terminal (also as root), Claude Code, Activity Monitor, System Settings, Console, Disk Utility, Keychain Access, VS Code<br>**Linux:** terminal (also as root), Claude Code, system monitor, settings, logs, files, VS Code | Needs Click Widget |
| Run | Your own command (optionally as administrator), or any program, folder or link | Needs Click Widget |
| Combos, quick lock | Two- and three-key combos; the lock gesture | Needs Click Widget |

- **Combos.** Keys pressed within 100 ms of each other run the combo set for them; two keys with no combo each do their own action. A key that belongs to no combo acts the moment you press it, and a quick tap on a combo key acts as soon as you let go.
- **Lights.** A colour per key; Steady, Breathe or Blink; light up or go dark on press; effect speed; and one brightness slider for all three keys.
- **Live edits, explicit saves.** Changes reach the pad instantly but stay in its RAM until you press **Save to pad**. **Revert**, or unplugging the pad, undoes them.
- **Profiles and backups.** Profiles store named setups on the computer (keys, lights, brightness, PC actions, combos). Backups snapshot the whole pad, and the first time Click Widget sees a pad it backs it up automatically.
- **Try before you assign.** Every Developer and Run action has a **Try** button. Administrator actions ask first: UAC on Windows, the password dialog on macOS, polkit on Linux.
- **Opens when you plug the clicker in**, even after you quit it: a small windowless helper starts at sign-in (Startup apps on Windows, a login item on macOS, XDG autostart on Linux) and brings Click Widget up as soon as the clicker connects.
- **A panel that fits your desk.** Pin it, drag it anywhere and resize it from any edge; position and size are remembered. Settings cover plug-in behaviour, start at sign-in, theme, trading-light brightness and quick lock.

### Quick lock

Press all three keys together, twice in a row, and the clicker locks: its keys do nothing and its lights turn off. Do it again to unlock, and everything returns as it was, including Click Trading's keys and lights if the desk had the pad.

- "Together" means within 100 ms, and the second press has to follow within 0.9 s. The lock button in the panel header and **Lock / unlock the clicker** in the tray menu do the same.
- Locking makes the trading desk safe, and pressing several keys at once never trades. Unplugging the pad or restarting Click Widget always unlocks it.
- On by default (**Settings → Quick lock**). With it on, Click Widget reads every press itself; actions only the pad can perform, such as screen brightness, stay on the pad.

<p align="center">
  <img src="docs/media/widget-panel.png" width="186" alt="The Click Widget panel: Copy, Paste and Undo on the three keys, a brightness slider and the action picker for key 1">
  &nbsp;
  <a href="docs/media/combo.mp4"><img src="docs/media/combo.gif" width="569" alt="Two fingers press SELL and FLAT together and all three keys flash violet"></a>
  <br>
  <sub><b>Left:</b> the panel, with Copy, Paste and Undo on the three keys. &nbsp; <b>Right:</b> a two-key combo, the second and third keys pressed together (render; click for the <a href="docs/media/combo.mp4">video</a>).</sub>
</p>

## How it works

Click Widget is the only process that talks to the pad. Click Trading connects to it over a local channel (a named pipe on Windows, a per-user Unix socket on macOS and Linux, one JSON message per line), claims the keys, receives presses and sends light frames back. If that connection drops for any reason, the widget restores the user's own mapping, so a crashed desk cannot leave the pad stuck in trading mode.

```mermaid
flowchart LR
    pad["Clicker<br/>SayoDevice 1x3P"]
    widget["Click Widget<br/>tray app, owns the device"]
    trading["Click Trading<br/>Rust desk actor + React UI"]
    journal[("SQLite journal")]
    export["CSV / JSONL export"]

    subgraph venue ["Venue, one at a time"]
        direction TB
        alpaca["Alpaca paper<br/>REST API + streams"]
        sim["Built-in simulator"]
    end

    pad <-->|"USB HID<br/>vendor protocol"| widget
    widget <-->|"local IPC, JSON lines<br/>Windows: named pipe<br/>macOS, Linux: Unix socket"| trading
    trading <--> venue
    trading --> journal --> export
```

### Key design decisions

- **The pad's layers do the routing.** Of its five layers (numbered from 0), layer 0 holds your own mapping and works on any computer. The apps switch to silent layers when they need the keys: layer 2 for quick lock (lights off), layer 3 for Click Widget's combos, PC actions and lock gesture, and layer 4 for trading (live lights). There the widget reads presses over the pad's vendor interface and acts on them itself, so on the trading layer a press can never type into another application. Replugging the pad always brings back layer 0.
- **RAM until saved.** Mappings, lights and live trading lights are RAM writes. Flash is written only by an explicit **Save to pad**.
- **An allowlisted protocol codec.** The encoder in `crates/clicker` can only build allowlisted commands. Bootloader, factory reset, VID/PID changes, scripts and HID injection cannot be encoded at all, and `dangerous_commands_cannot_be_encoded` tests it.
- **Idempotent orders.** Each order carries a deterministic `client_order_id` (`ct-<date>-<session>-<n>`), and the broker refuses a repeated id. A timeout or server error counts as an unknown outcome: the desk turns safe and looks the order up every 2 s for 30 s instead of resubmitting it.
- **One actor owns the desk.** The broker connection, journal, arming state and pad belong to a single Rust actor. Slow broker calls run on spawned tasks that report back as messages, so a press never waits behind a network request.
- **Paper by construction.** The Alpaca host is a hard-coded constant (`paper-api.alpaca.markets`), there is no live adapter, and `endpoints_are_paper_only` fails if a live trading host ever appears in the broker sources.

## Why Rust

The path from a key press to an order is written in Rust, because that is where correctness and predictable timing matter most.

- **Predictable latency.** No garbage collector and no runtime pauses between the key and the order, and user input always jumps ahead of market data.
- **Exact money.** Prices, quantities and P&L are `rust_decimal` values end to end, never floating point.
- **Concurrency without data races.** Quotes, trades, bars and order updates stream over WebSockets on Tokio, and Rust's ownership rules make every piece of shared state explicit.
- **Rules proven by tests.** Order planning is a pure function, so caps, quote checks and the never-flip rule are unit-tested without a broker. The gesture and combo state machines, the protocol codec and the simulator are tested the same way: about 100 Rust tests run on every system, plus the TypeScript suites.
- **Hardware without risk.** The vendor protocol is a typed codec built from the vendor's specification: a command outside the allowlist cannot be expressed, let alone sent.
- **Native, small and portable.** Tauri 2 pairs the Rust core with a React UI in the system's own web view (WebView2, WKWebView or WebKitGTK), with no bundled browser; the Windows installers are about 2.5 MB (widget) and 4 MB (desk). Platform code sits behind `cfg` attributes, so one workspace builds for Windows, macOS and Linux.

## Part of a larger trading initiative

Click Trading is the hands-on half of a trading initiative led by Red Orca. Its counterpart, **trading-stockbot** (private for now), is an automated, research-driven paper-trading system written in Python, with its own data pipeline, risk controls and monitoring console.

The two projects already share their foundations: Click Trading's interface is built on the design system of the stockbot's console, Click Trading can import the stockbot's watchlist read-only, and both trade Alpaca paper accounts, kept separate by design so that neither ever sees an order it didn't place ([details](docs/stockbot.md)).

Over time, trading-stockbot will move in alongside Click Trading and the two will work as one platform: automated strategies and hands-on, hardware-driven execution, sharing instruments, risk rules and a common journal for research.

## Safety model

When one press sends an order, the rules have to hold even when the person pressing is tired, distracted or fast. They are enforced in the Rust core; [docs/safety.md](docs/safety.md) maps each rule to the code that enforces it.

- **Arming.** The desk always opens **SAFE**. Arming is an on-screen action only, and <kbd>Esc</kbd> makes the desk safe again. It disarms itself on focus loss (on by default), after **15 minutes** idle, after **4 seconds** without market data, at the **daily loss limit** (default $1,000), on a change of symbol, venue or key action, when several pad keys are pressed at once or the pad is locked, and when an order's outcome is unknown.
- **Order checks.** Caps per order (default 500 units and $10,000) and per position (default $25,000). Opening orders need a quote younger than **5 seconds** and a spread under **50 bps**. At the daily loss limit opening stops, while reducing a position is always allowed and capped at the position, so one press never flips it.
- **Shorts and sessions.** Crypto is never shorted; shorts need a shortable, easy-to-borrow stock and a shorting-enabled account. Stock orders are never queued: they are refused while the market is fully closed and sent as marketable limit orders with extended hours in the pre- and post-market.
- **Pacing and input.** At least **250 ms** between presses, one order per symbol in flight, and key auto-repeat ignored: holding a key sends one order. While Click Trading has the pad, its keys type nothing in any other application.
- **Credentials.** Alpaca paper keys live in the system's credential store (Windows Credential Manager, the macOS Keychain or the Secret Service on Linux), never in a file. A key ID that looks like a live key triggers a warning.

All limits are adjustable in **Settings → Risk limits**.

<details>
<summary><b>Known limitations</b></summary>

- An armed desk acts on the first key of a three-key press before the other keys arrive, so do the quick-lock gesture with the desk safe. The desk turns safe as soon as the second key lands.
- If Click Widget is killed while the pad is on one of its silent layers, the pad stays there until the widget restarts or the pad is replugged.
- Market holidays are not part of the extended-hours check; Alpaca rejects orders on closed days.
- Free Alpaca market data is IEX only (a fraction of US volume) and limited to 30 streamed symbols.

</details>

## Install and first launch

<img src="docs/media/clicker-desk.jpg" align="right" width="250" alt="The clicker on a slate desk next to an espresso and a notebook with a hand-drawn candlestick chart">

1. **Install both apps** from [Releases](https://github.com/Martysunshine/click-trading/releases), the file for your system as listed in [Quick start](#quick-start).
2. **Plug in the clicker** (optional). Click Widget finds it within 3 seconds and backs up its configuration the first time it sees it.
3. **Start Click Trading.** It opens in the simulator and starts Click Widget if needed, and a connected pad glows dim amber. Arm the desk with the switch at the top right and press **BUY**.
4. **Connect Alpaca paper** (optional). In **Settings → Broker**, paste your paper API key ID and secret and choose **Save and connect**; the badge changes from SIMULATED to PAPER · ALPACA. If a trading bot already uses that paper account, give Click Trading a separate one, so the bot never sees orders it didn't place.

<br clear="right">

| System | On first launch |
|:--|:--|
| Windows | The installers are not code-signed yet. When SmartScreen shows "Windows protected your PC", choose **More info → Run anyway**. |
| macOS | The apps are ad-hoc signed, not notarized: Control-click the app and choose **Open**. On macOS 15 and later, open it once, then choose **Open Anyway** in **System Settings → Privacy & Security**. Click Widget may ask for **Input Monitoring** (the clicker's control channel shares a USB interface with its keys), **Accessibility** (only for actions that type shortcuts) and **Automation** (the first time a developer tool opens Terminal). |
| Linux | Click Widget's `.deb` and `.rpm` install a udev rule that lets the signed-in user reach the clicker: replug it after installing. With the AppImage, install the rule once with the command below. The tray icon needs AppIndicator support (stock GNOME needs the AppIndicator extension; Ubuntu ships it enabled), and the panel opens from the icon's menu. Click Widget types shortcuts itself only in an X11 session: under Wayland the keys keep the actions saved on the pad, and combos that would type a shortcut say so. |

```bash
echo 'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="8089", ATTRS{idProduct}=="000c", MODE="0660", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/70-click-widget.rules \
  && sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw
```

Settings, the journal and exports live in `%APPDATA%\click-trading` on Windows, `~/Library/Application Support/click-trading` on macOS and `~/.config/click-trading` on Linux. The [user guide](docs/user-guide.md#1-install) has the full steps for each system, including uninstalling.

## Building from source

**Prerequisites:** [Rust](https://rustup.rs) via rustup (the toolchain pinned in `rust-toolchain.toml` installs itself), [Node.js](https://nodejs.org) 22.13+, [pnpm](https://pnpm.io) 11, and the system packages Tauri builds against:

- **Windows:** the Visual Studio C++ Build Tools ("Desktop development with C++"). WebView2 is built into Windows 11.
- **macOS:** the Xcode Command Line Tools (`xcode-select --install`).
- **Linux:** the development packages of WebKitGTK 4.1, AppIndicator, librsvg, libxdo, OpenSSL, libudev and D-Bus. On Ubuntu and Debian:
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
    libxdo-dev libssl-dev libudev-dev libdbus-1-dev build-essential
  ```

```bash
git clone https://github.com/Martysunshine/click-trading.git
cd click-trading
pnpm install
pnpm build:widget     # Click Widget installer for the system you are on
pnpm build:trading    # Click Trading installer for the system you are on
```

Installers land in `target/release/bundle/`, one folder per format, under Tauri's default file names. The first build takes a while: it compiles everything and downloads its own bundling tools. For the published packages, `pnpm release:windows`, `pnpm release:macos` (on a Mac) and `pnpm release:linux` (in Docker, from any system) run the scripts in [`scripts/`](scripts) and write the installers to `release/<version>/` under their release names; [docs/release.md](docs/release.md) has the details and the clean-machine checklist.

### Development

```bash
pnpm dev:trading      # run Click Trading in development mode
pnpm dev:widget       # run Click Widget in development mode
pnpm test             # Vitest suites, then cargo test --workspace
pnpm -r typecheck     # type-check every TypeScript package
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

The Rust tests cover the protocol codec, the Alpaca adapter and the simulator, order planning, the gesture and combo state machines, the IPC protocol, the journal and more.

<details>
<summary><b>The <code>clicker</code> CLI</b>: inspect, back up and restore the pad from a terminal</summary>

```bash
cargo run -p clicker-cli -- info                     # everything the pad reports (read-only)
cargo run -p clicker-cli -- backup -o pad.clicker-backup.json   # full snapshot (read-only, git-ignored)
cargo run -p clicker-cli -- restore pad.clicker-backup.json     # show the differences (dry run)
cargo run -p clicker-cli -- restore pad.clicker-backup.json --apply  # write it back into the pad's memory
cargo run -p clicker-cli -- watch                    # print key presses as they happen
```

</details>

**Project layout**

```text
apps/trading/        Click Trading: Rust desk (src-tauri) and React UI (src)
apps/widget/         Click Widget: the tray app that owns the pad
crates/clicker/      SayoDevice protocol codec, device model and IPC protocol
crates/broker/       Broker trait, Alpaca paper adapter and simulator
crates/journal/      SQLite trade journal and CSV/JSONL export
crates/clicker-cli/  The clicker command-line tool
packages/ui/         Shared UI components and styles
scripts/             Release builds for Windows, macOS and Linux
docs/                User guide, safety rules, device notes, changelog, contributing
```

## Documentation

| Document | Covers |
|:--|:--|
| [User guide](docs/user-guide.md) | Installing on each system, every setting and control in both apps, combos, quick lock and troubleshooting |
| [Safety rules](docs/safety.md) | What the desk refuses to do, and where the code enforces it |
| [Device notes](docs/device.md) | The SayoDevice 1x3P: USB interfaces, vendor protocol, layers and blocked commands |
| [Journal and export](docs/export.md) | The SQLite journal and the CSV and JSONL formats, column by column |
| [Building and shipping](docs/release.md) | Release builds for each system and the clean-machine checklist |
| [Changelog](docs/CHANGELOG.md) | What changed in each release |
| [AGENTS.md](AGENTS.md) | Repository map, commands and invariants, for AI coding agents and new contributors |

## Roadmap

**Product**

- [x] Installers for Windows, macOS and Linux, published as GitHub releases
- [ ] Code-signed installers: Authenticode on Windows, notarization on macOS
- [ ] macOS and Linux verified end to end with a physical clicker, out of preview
- [ ] Execution analytics from the journal: slippage against the market at the moment of the press, and per-session reports
- [ ] Support for more macro pads. Each pad needs its own driver in `crates/clicker`; the SayoDevice 1x3P is supported today.
- [ ] More venues behind the `Broker` trait

**The initiative**

- [ ] trading-stockbot joins the initiative, alongside Click Trading
- [ ] One journal format for automated and manual trades, ready for research in DuckDB
- [ ] Shared instruments, watchlists and risk limits across both systems

Paper trading stays the scope: there is no live-trading path in this codebase.

## FAQ

<details>
<summary><b>Do I need the clicker?</b></summary>

No. The on-screen keys do exactly what the pad does, and so does the keyboard: <kbd>Alt</kbd>+<kbd>B</kbd> buys, <kbd>Alt</kbd>+<kbd>S</kbd> sells, <kbd>Alt</kbd>+<kbd>F</kbd> flattens (<kbd>Option</kbd> on macOS) and <kbd>Esc</kbd> makes the desk safe.

</details>

<details>
<summary><b>Where is my trade history?</b></summary>

Every press (including refused ones), order, broker update and fill is journaled in `journal.db` in the data folder: `%APPDATA%\click-trading` on Windows, `~/Library/Application Support/click-trading` on macOS, `~/.config/click-trading` on Linux. **Export** writes a CSV of orders, including the bid, ask and last price at the moment of the press and the slippage paid, plus a JSONL of every event. See [docs/export.md](docs/export.md) for the columns.

</details>

<details>
<summary><b>Is the macOS or Linux version ready?</b></summary>

Both are previews. They are built from the same code and pass the same unit tests, but unlike the Windows version they have not yet been verified end to end with a physical clicker. Reports from either system are welcome in the issues. Whatever you save to the pad itself works on any computer.

</details>

<details>
<summary><b>Does Click Widget open by itself on another computer?</b></summary>

Only where it is installed. Computers do not start programs when a USB device is plugged in, and the pad's memory holds its keys and lights, not software. Install Click Widget once on each computer where you want its extras; from then on it opens whenever the clicker is plugged in. The keys and lights saved to the pad work everywhere without it.

</details>

## Contributing

Issues and pull requests are welcome. Please read [CONTRIBUTING.md](docs/CONTRIBUTING.md) before opening a pull request. To report a security vulnerability, follow [SECURITY.md](docs/SECURITY.md) instead of opening a public issue.

## License

<img src="docs/media/redorca-mark.svg" width="60" align="left" alt="Red Orca logo">

**© 2026 Red Orca.** Licensed under the [RedOrca Noncommercial License 1.0.0](LICENSE.md), based on the PolyForm Noncommercial License 1.0.0: free for personal and other non-commercial use. For commercial use, contact [Red Orca](https://redorca.tech).

<br clear="left">

<br>

<p align="center">
  <a href="https://redorca.tech"><img src="docs/media/redorca-mark.svg" width="36" alt="Red Orca"></a>
  <br>
  <sub>Built by <a href="https://redorca.tech"><b>Red Orca</b></a></sub>
  <br>
  <sub>If you find this project useful, consider giving it a star.</sub>
</p>
