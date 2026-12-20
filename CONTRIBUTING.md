# Contributing to Click Trading

Thank you for your interest in Click Trading and Click Widget. Bug reports, fixes, documentation
improvements and well-scoped features are all welcome. This guide explains how to set up the
project, what every pull request must pass, and the rules that keep the desk safe.

To report a security vulnerability, do not open an issue. Follow [SECURITY.md](SECURITY.md)
instead.

## Before you start

- **Open an issue first for larger changes.** For anything beyond a small fix, describe the
  problem and the change you have in mind before you write code. Agreeing on the approach early
  saves you from reworking a pull request later.
- **Search existing issues** before you open a new one.
- **Bug reports** are most useful with your Windows version, the app and version, what you
  expected, what happened, and the steps to reproduce it. Leave out API keys and the pad's serial
  number.

## Development setup

You need:

- Windows 10 or 11. Both apps are Windows only.
- [Rust](https://rustup.rs), installed with rustup. The toolchain version and the `rustfmt` and
  `clippy` components are pinned in [`rust-toolchain.toml`](rust-toolchain.toml), and rustup
  selects them for you.
- [Node.js](https://nodejs.org) 22.13 or later.
- [pnpm](https://pnpm.io) 11. The exact version is pinned in `package.json`.
- The Visual Studio C++ Build Tools, with the "Desktop development with C++" workload.
- The Microsoft Edge WebView2 Runtime. It is included with Windows 11.

Then install the dependencies and start the apps in development mode:

```powershell
git clone https://github.com/Martysunshine/click-trading.git
cd click-trading
pnpm install
pnpm dev:trading    # Click Trading
pnpm dev:widget     # Click Widget
```

The first build compiles the whole workspace and takes a while. You do not need the pad or a
broker account: Click Trading starts in the built-in simulator, and its on-screen keys and
keyboard shortcuts do everything the pad does. Click Trading reaches the pad through Click Widget,
so run both when you work on pad features.

To build the installers, run `pnpm build:widget` and `pnpm build:trading`. They are written to
`target/release/bundle/nsis/`. [docs/release.md](docs/release.md) has the clean-machine checklist.

## Checks every pull request must pass

Run these from the repository root before you open a pull request:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -r typecheck
```

`pnpm test` runs the TypeScript tests and then `cargo test --workspace`, so it covers both test
suites in one command. Use it whenever you change frontend code.

New behaviour needs tests, and a change to a safety rule always needs one.

## Pull requests

- Keep each pull request focused on one change.
- Describe what changed, why, and how you tested it. Say whether you tested on a real pad.
- Include a screenshot for visible UI changes.
- Update the documentation in [`docs/`](docs) when behaviour changes, and add a line to
  [CHANGELOG.md](CHANGELOG.md) for anything a user would notice.
- Write commit messages as a short plain-English summary, prefixed with the area when that helps,
  for example `Widget: keep the whole panel on screen`.

## Project layout

```text
apps/trading/        Click Trading
apps/widget/         Click Widget
crates/clicker/      talks to the pad
crates/broker/       Alpaca paper and the simulator
crates/journal/      the trade journal and export
packages/ui/         the shared look and feel
tools/clicker-cli/   the clicker command-line tool
```

Both apps are Tauri 2 apps: a Rust backend in `src-tauri/` and a React and TypeScript frontend in
`src/`. The Rust code is one Cargo workspace and the frontends are one pnpm workspace. `docs/`
holds the user guide, the safety rules, the device notes, the export format and the release
checklist.

## Conventions

- **Paper trading only.** Click Trading trades on Alpaca's paper service and in its built-in
  simulator, and nowhere else. Never add a live-trading host, adapter or setting.
  `alpaca::tests::endpoints_are_paper_only` fails if a live trading host appears in the broker
  sources, and changes that weaken or work around it will not be accepted.
- **Safety rules live in pure, unit-tested functions.** Decisions about whether a press may become
  an order belong in pure functions such as `actions::plan`, each with tests, not in UI code. When
  you add or change a rule, update the table in [docs/safety.md](docs/safety.md).
- **Unknown outcomes are never resubmitted.** Every order carries a `client_order_id`. If a
  submission times out or fails on the server side, look the order up by that id; never send it
  again.
- **Device writes go to the pad's RAM.** A replug clears them. Write to flash only on an explicit
  save, such as **Save to pad** in Click Widget or the `--save` flag of the `clicker` tool.
- **Protocol commands are allowlisted** in [`crates/clicker/src/v2.rs`](crates/clicker/src/v2.rs).
  Never add bootloader, reboot, factory reset, VID/PID, password, script or HID injection
  commands. `v2::tests::dangerous_commands_cannot_be_encoded` guards the list.
- **No secrets or personal paths in code.** Per-user data lives in `%APPDATA%\click-trading`, and
  Alpaca keys live only in Windows Credential Manager.
- **UI text is plain English in sentence case**, for example "Save to pad", not "Save To Pad".

## Testing on hardware

Changes to the device code, Click Widget or the pad lights need a **SayoDevice 1x3P**. The
`clicker` command-line tool in `tools/clicker-cli` talks to the pad directly. Back the pad up
before you change anything:

```powershell
cargo run -p clicker-cli -- backup -o pad.clicker-backup.json   # full snapshot (read-only)
cargo run -p clicker-cli -- info                                # what the pad reports (read-only)
cargo run -p clicker-cli -- watch                               # print key presses as they happen
cargo run -p clicker-cli -- restore pad.clicker-backup.json     # show what would change (dry run)
cargo run -p clicker-cli -- restore pad.clicker-backup.json --apply   # write it back into RAM
```

- `info` and `backup` only read from the pad, and `restore` is a dry run unless you add `--apply`.
  The commands that change the pad (`restore --apply`, `led`, `layer`, `lights`, `map`) write to
  RAM only. Nothing reaches flash without `--save`.
- Backups contain the pad's serial number. Files ending in `.clicker-backup.json` are git-ignored,
  so use that extension and never commit a backup.
- Keep the vendor's web configurator closed while you test.
- If the pad stops typing after a crash, restart Click Widget or replug the pad.
- For broker changes, use a dedicated Alpaca paper account. The simulator covers most cases without
  one.

## Licensing of contributions

Click Trading is © 2026 Red Orca and licensed under the
[RedOrca Noncommercial License 1.0.0](LICENSE.md) (the PolyForm Noncommercial License 1.0.0). By submitting a contribution, you agree that it
is provided under the same license, and you confirm that you have the right to submit it: it is
your own work, or you have permission to contribute it under these terms.

## Security

Please report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).
