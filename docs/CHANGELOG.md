# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.1.0 (unreleased)

The first release: a paper-trading desk and a tray widget for the SayoDevice 1x3P three-key pad, for
Windows, macOS and Linux.

### Added

#### Platforms and installers

- Installers for three systems, published on the Releases page with a `SHA256SUMS.txt`: per-user
  NSIS installers for Windows 10 and 11 (x64), a universal `.dmg` for macOS 11 or later (Apple
  Silicon and Intel), and `.deb`, `.rpm` and `.AppImage` packages for Linux x86_64. Windows is
  tested end to end with the clicker; macOS and Linux are previews, built and unit-tested but not
  yet verified with the hardware.
- A udev rule for Linux, installed by the Click Widget `.deb` and `.rpm` as
  `/usr/lib/udev/rules.d/70-click-widget.rules`, so the signed-in user can reach the clicker
  without root. AppImage users install it once by hand.
- Text and controls that follow the system: Click Widget lives in the Windows notification area,
  the macOS menu bar (without a Dock icon) or the Linux AppIndicator tray; keyboard shortcuts read
  Option on macOS; Developer actions list each system's own tools; administrator actions ask
  through UAC, the macOS password dialog or polkit.
- The plug-in helper and start at sign-in on macOS (a login item) and Linux (XDG autostart), as on
  Windows.
- Release scripts for each system (`pnpm release:windows`, `pnpm release:macos`, and
  `pnpm release:linux`, which builds in Docker from any system), release file names and
  checksums from one helper (`scripts/release.mjs`), and a manually started GitHub Actions
  workflow that builds all three systems into a draft release.

#### Click Trading

- A one-handed paper-trading desk: K1 buys, K2 sells, and K3 cancels working orders and closes the
  position at market. On-screen keys and keyboard shortcuts (`Alt+B`, `Alt+S`, `Alt+F`, `Esc`) do
  the same, so the pad is optional.
- One press never flips a position: reducing orders are capped at the position size, so going from
  long to short takes a second press.
- Two venues: a built-in simulator (no account, $100,000 of simulated cash, always open) and
  Alpaca paper trading (real market data, simulated fills).
- Live unrealized P&L, re-marked on every quote, plus realized session P&L and a fill notification
  that shows what each closing trade made.
- A streaming candlestick chart from 1 minute to 1 day, with the entry price and open orders drawn
  on it.
- Watchlist and symbol search (`/`) for US stocks and crypto, for example `AAPL` and `BTC/USD`.
  Stocks trade in the pre-market, regular and after-hours sessions; crypto trades around the clock.
- Size per press in shares or dollars, with presets on `Alt+1` to `Alt+5`.
- Safe by default: the desk opens safe and is armed only by an on-screen switch. It turns itself
  safe on focus loss, after 15 minutes idle, after 4 seconds without market data, at the daily
  loss limit, on a symbol or venue change, when a key is given a new action, when several pad keys
  are pressed at once, when the pad is locked, and when an order's outcome is unknown.
- Pre-trade checks: no opening orders on a stale quote or a wide spread, caps on units and dollars
  per order and dollars per position, no crypto shorts, shorts only on easy-to-borrow stocks, a
  minimum gap between presses, one order in flight per symbol, and key auto-repeat ignored. Limits
  are set in Settings, under Risk limits.
- Live pad lights that mirror the desk: dim amber when safe; green, red and white when armed; the
  flatten key green or red for a long or short position; breathing while an order works; a white
  flash on a fill; a fast red blink on a refusal or rejection; off when prices are stale or the pad
  is locked. The on-screen keycaps always show the same colours.
- Drag one on-screen key onto another to swap them, physical keys included, and hover over a key
  to change its action or colour.
- While Click Trading has the pad, its keys type nothing in other applications. Closing the app
  restores the normal mapping.
- Click Trading starts Click Widget if it is not already running.

#### Click Widget

- A system tray app that sets what each key does and how it lights up, outside trading.
- Key actions: recorded shortcuts and presets, media keys, and the pad's own light controls. Once
  saved to the pad, they work on any computer with nothing installed.
- Developer actions that run on the computer. On Windows: Terminal, PowerShell and Command
  Prompt, each with an administrator version, plus Claude Code, Task Manager, Resource Monitor,
  Device Manager, Services, Event Viewer, Environment Variables, Registry Editor, Control Panel,
  Edit hosts file, Flush DNS, IP configuration, VS Code and Restart Explorer. On macOS and Linux:
  the system's terminal, monitor and settings tools, such as Terminal, Activity Monitor, System
  Settings and Console on macOS.
- Run actions: any command, optionally as administrator, or any program, folder or link. Developer
  and Run actions have a Try button.
- Combos for K1+K2, K2+K3, K1+K3 and all three keys, pressed within 100 ms of each other.
- Quick lock: press all three keys together, twice in a row, to lock the pad. Its keys go silent
  and its lights go off. Doing it again unlocks the pad and restores its previous mapping and
  lights, or Click Trading's if it had the keys. A lock button in the panel and **Lock / unlock the
  clicker** in the tray menu do the same. Locking makes the trading desk safe, and several keys
  pressed at once never trade. Unplugging the pad or restarting Click Widget always unlocks it, and
  quick lock can be turned off in Settings.
- Lights: per-key colour, Steady, Breathe or Blink, what a press does to the light, speed, and one
  brightness slider for all three keys.
- Changes apply to the pad immediately and are kept only after **Save to pad**. **Revert** undoes
  them.
- Profiles for named setups, full-pad backups, and an automatic backup the first time the widget
  sees a pad.
- Opens when the clicker is plugged in, even after Quit, and at sign-in when the clicker is already
  connected. A small helper (Click Widget started with `--watch`, no window) starts at sign-in and
  waits for the pad; it can be turned off in Settings, and the Windows uninstaller removes it.
- A panel that can be moved, pinned and resized and always fits on screen, plus options to start
  when you sign in, pop up or stay in the tray when the clicker is plugged in, and use a light or
  dark theme.

#### Device and protocol

- A driver for the SayoDevice 1x3P over the vendor's HID API v2 (`crates/clicker`), with replies
  matched per session so another program's replies are never mistaken for ours.
- A command allowlist in the codec: bootloader, reboot, factory reset, VID/PID and USB option-byte
  writes, passwords, scripts and HID injection cannot be encoded.
- Live changes, including the trading lights, are written to the pad's RAM. Flash is written only on
  an explicit save.
- Dedicated layers for the user's mapping, quick lock, Click Widget and Click Trading.
- The `clicker` command-line tool (`crates/clicker-cli`): `list`, `info`, `backup`, `restore` (a dry
  run unless `--apply`), `watch`, `keystate`, `led`, `layer`, `lights`, `map`, `selftest` and
  `bench`.
- A local channel between Click Trading and Click Widget, one JSON message per line: a named pipe
  that rejects remote clients on Windows, and a Unix socket only the signed-in user can reach on
  macOS and Linux.
- Linux and macOS support in the driver: the vendor collection shares the pad's USB interface with
  its keyboard collections there, so their reports are recognised and skipped.

#### Broker and journal

- A `Broker` trait (`crates/broker`) with two implementations: Alpaca paper trading and the
  simulator. The paper hosts are hard-coded, and a test fails if a live trading host appears.
- Alpaca paper keys are stored in the system's credential store (Windows Credential Manager, the
  macOS Keychain, or the Secret Service on Linux), never in files, with a warning for keys that
  look like live keys.
- Duplicate-safe orders: each order carries a `client_order_id` from the journal. An order whose
  outcome is unknown is never resubmitted; the desk looks it up by id every 2 seconds for 30
  seconds and records what happened.
- A SQLite trade journal (`crates/journal`) of every press, including refused ones, every order,
  every broker update and every fill.
- Export to a CSV of orders, including the market at the moment of each press and the slippage
  paid, and a JSONL file of all events.

#### Docs and media

- A README with a quick start for both apps, a user guide with install steps for each system, the
  safety rules, notes on the device and its protocol, the journal and export format, a build and
  release guide with a clean-machine checklist, and `AGENTS.md`, a guide for AI coding agents and
  new contributors.
- Screenshots of Click Trading and Click Widget, product renders, animations of the clicker and of
  a combo, a light-states overview and a social preview image.
- The RedOrca Noncommercial License 1.0.0 (based on the PolyForm Noncommercial License 1.0.0), copyright 2026 Red Orca, with the Red Orca logo.
- Contributing guidelines, a security policy and this changelog.

### Changed

- The combo window is now 100 ms, up from 70 ms in earlier development builds, so keys pressed
  slightly apart still count as one combo.
