# AGENTS.md

Orientation for AI coding agents and new contributors. [README.md](README.md) describes the
product; [CONTRIBUTING.md](docs/CONTRIBUTING.md) covers setup on each system and the pull-request
checklist.

## The project

Two Tauri 2 desktop apps (Rust core, React 19 and TypeScript UI) built around the SayoDevice 1x3P,
a three-key USB macro pad called "the clicker":

- **Click Trading** (`apps/trading`): a manual paper-trading desk. One press is one order: K1 BUY,
  K2 SELL, K3 FLAT (cancel working orders, then close the position). Venues: the built-in
  simulator or Alpaca paper. It works without the clicker.
- **Click Widget** (`apps/widget`): the clicker's tray app and the only process that opens the
  device. It sets key actions, lights, combos and quick lock, and lends the keys to Click Trading
  over local IPC: the named pipe `\\.\pipe\click-widget` on Windows, a per-user Unix socket on
  macOS and Linux, one JSON message per line (`crates/clicker/src/ipc.rs`).

Windows 10 and 11 are tested end to end with the clicker. macOS 11+ and Linux x86_64 are previews:
built and unit-tested, not yet verified with the hardware.

## Repository map

| Path | Contents |
| --- | --- |
| `apps/trading/src-tauri/src/` | `desk.rs` (the actor that owns broker, journal, arming and pad), `actions.rs` (pure order planner with every pre-trade rule), `lights.rs` (pure light frames), `pad.rs` (IPC client), `keys.rs` (credential store), `settings.rs`, `host.rs` (starting programs on macOS and Linux), `stockbot.rs` (read-only watchlist import) |
| `apps/trading/src/` | Desk UI: `App.tsx`, `components/`, `api.ts` (typed Tauri commands) |
| `apps/widget/src-tauri/src/` | `worker.rs` (device thread and pad layers), `pipe.rs` (IPC server), `chords.rs` and `lockgesture.rs` (pure combo and quick-lock state machines), `hostactions.rs` (PC actions: typed shortcuts, media keys, Developer and Run), `watch.rs` (plug-in helper), `config.rs`, `panel.rs` |
| `apps/widget/src/` | Widget UI: `App.tsx`, `ActionPicker.tsx`, `api.ts` |
| `apps/*/src-tauri/tauri*.conf.json` | Bundle settings, with one override file per system |
| `crates/clicker/` | Device driver: `v2.rs` (allowlisted protocol codec), `device.rs` (hidapi), `model.rs`, `keycodes.rs`, `backup.rs`, `ipc.rs` |
| `crates/broker/` | `Broker` trait, `alpaca.rs` (paper only), `sim.rs` (simulator), `symbols.rs`, `types.rs` |
| `crates/journal/` | SQLite journal and CSV/JSONL export |
| `crates/clicker-cli/` | The `clicker` command-line tool: inspect, back up and restore the pad |
| `packages/ui/` | Shared React components, design tokens, formatting and `platform.ts` (per-OS names and wording) |
| `scripts/` | Release builds: `build-windows.ps1`, `build-macos.sh`, `build-linux.sh` and `build-linux.ps1` (Docker), and `release.mjs` (version check, release file names, checksums) |
| `.github/workflows/release.yml` | The manual Release workflow (Windows, macOS and Linux installers into a draft release) |
| `docs/` | User guide, safety rules, device notes, export format, release guide, changelog, contributing and security policy |

## Commands

Run everything from the repository root. Prerequisites: Rust via rustup (the toolchain is pinned in
`rust-toolchain.toml`), Node.js 22.13+, pnpm 11 and Tauri's system packages for your OS
([CONTRIBUTING.md](docs/CONTRIBUTING.md#development-setup)).

| Task | Command |
| --- | --- |
| Install dependencies | `pnpm install` |
| Run an app in development mode | `pnpm dev:trading`, `pnpm dev:widget` |
| All tests (Vitest, then Rust) | `pnpm test` |
| Rust tests, all or one crate | `cargo test --workspace`, `cargo test -p clicker` (crates: `clicker`, `broker`, `journal`, `click-trading`, `click-widget`, `clicker-cli`) |
| Type-check the UIs | `pnpm -r typecheck` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Format | `cargo fmt --all` (CI-style check: `cargo fmt --all -- --check`) |
| Installer for the current OS | `pnpm build:trading`, `pnpm build:widget` (output in `target/release/bundle/`) |
| Release packages | `pnpm release:windows` (on Windows), `pnpm release:macos` (on a Mac), `pnpm release:linux` (Docker, any OS), then `pnpm release:checksums`; output in `release/<version>/` |
| Check that every version field agrees | `pnpm release:version` |
| Talk to the pad | `cargo run -p clicker-cli -- info` (read-only); `--help` lists every command |

Neither the clicker nor a broker account is needed to develop: Click Trading starts in the
simulator, and its on-screen keys and keyboard shortcuts do everything the pad does. The first
build compiles the whole workspace and takes several minutes.

## Invariants

These hold everywhere. A change that weakens one will not be accepted.

1. **Paper trading only.** The Alpaca host is a hard-coded paper constant in
   `crates/broker/src/alpaca.rs`. Never add a live host, a live adapter, a configurable base URL
   or a setting that leads to one. `alpaca::tests::endpoints_are_paper_only` guards this.
2. **The pad codec is an allowlist.** `crates/clicker/src/v2.rs` encodes only the commands the
   apps need. Never add bootloader, reboot, factory-reset, VID/PID or USB option-byte, password,
   script, HID-injection or firmware commands. `v2::tests::dangerous_commands_cannot_be_encoded`
   guards this.
3. **Device writes go to RAM.** A replug clears them. Flash is written only when the user
   explicitly saves (**Save to pad** in Click Widget, `--save` in the `clicker` tool).
4. **Safety rules live in pure, unit-tested functions** (`actions::plan`, `lights`, `chords`,
   `lockgesture`), not in UI code. A rule change needs a test and an update to
   [docs/safety.md](docs/safety.md).
5. **Unknown order outcomes are never resubmitted.** Every order carries a deterministic
   `client_order_id`; after a timeout or server error, look the order up by that id.
6. **Windows must not regress.** Its behaviour is verified with the hardware. Platform code goes
   behind `cfg(target_os = ...)` and must keep compiling on Windows, macOS and Linux.
7. **Its own credentials only.** Click Trading reads and writes only its `click-trading/alpaca-paper:*`
   entries in the OS credential store (`apps/trading/src-tauri/src/keys.rs`). Never touch any
   other entry.
8. **No personal data.** No secrets, personal paths or pad serial numbers in code, tests, logs or
   commits. Device backups (`*.clicker-backup.json`) contain the serial number and stay
   git-ignored.
9. **No automation without approval.** Don't add or change workflows under `.github/`, or start
   the Release workflow, without the maintainer's explicit go-ahead.

## Where things live at runtime

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Settings, journal, exports, backups | `%APPDATA%\click-trading` | `~/Library/Application Support/click-trading` | `~/.config/click-trading` |
| Alpaca paper keys | Credential Manager | Keychain | Secret Service |
| IPC | `\\.\pipe\click-widget` | `$TMPDIR/click-widget.sock` | `$XDG_RUNTIME_DIR/click-widget.sock` |

## Documentation

| File | Read it for |
| --- | --- |
| [docs/user-guide.md](docs/user-guide.md) | Installing on each system, every control in both apps, troubleshooting |
| [docs/safety.md](docs/safety.md) | Each safety rule and the function that enforces it |
| [docs/device.md](docs/device.md) | USB interfaces, the vendor protocol, layers, blocked commands |
| [docs/export.md](docs/export.md) | Journal schema and the CSV and JSONL export formats |
| [docs/release.md](docs/release.md) | Release builds and the clean-machine checklist |
| [docs/CHANGELOG.md](docs/CHANGELOG.md) | User-visible changes; add a line for anything a user would notice |

## Style

- Plain, professional English in docs, UI text and comments. UI text is sentence case ("Save to
  pad").
- Doc comments explain why, not only what: the rule, the constraint, the failure it prevents.
- Commit messages are a short plain-English summary, prefixed with the area when that helps, for
  example `Widget: keep the whole panel on screen`.
- Keep pull requests focused, and say whether a change was tested on a real pad and on which OS.
