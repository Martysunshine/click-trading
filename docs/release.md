# Building and shipping

## Build the installers

```bash
pnpm install
pnpm -C apps/widget tauri build     # -> target/release/bundle/nsis/Click Widget_<v>_x64-setup.exe
pnpm -C apps/trading tauri build    # -> target/release/bundle/nsis/Click Trading_<v>_x64-setup.exe
```

The first build downloads the NSIS toolchain. Installers are per-user
(`%LOCALAPPDATA%\Click Widget`, `%LOCALAPPDATA%\Click Trading`); Click Trading looks for the widget
there and next to its own executable.

## What makes it shippable

- No personal paths or keys in code; everything per-user lives in `%APPDATA%\click-trading`
  (settings, journal, exports, pad backups) and keys in the OS credential store.
- The simulator works with no account, so a new user can try everything first.
- The pad is optional: on-screen keys and keyboard shortcuts do the same.
- Brokers sit behind the `Broker` trait (`crates/broker`), pads behind the `clicker` crate:
  another broker or pad model is a new implementation, not a rewrite.

## Clean-machine checklist

Run on a Windows user profile that has never had the apps:

- [ ] Both installers run without administrator rights.
- [ ] Click Widget appears in the tray; with no pad: "Plug in the clicker".
- [ ] Plug the pad in: name and firmware appear within 3 s; a `first-seen-*` backup is written.
- [ ] Remap key 1 to F13 without saving; unplug and replug; the original mapping is back.
- [ ] Remap and **Save to pad**; replug; the new mapping stays. Restore the first-seen backup.
- [ ] Start Click Trading: SIMULATED badge, chart moves, "Pad live" in the top bar.
- [ ] Keys typed into Notepad while Click Trading runs produce nothing; close Click Trading and they
      type again.
- [ ] Arm, buy, sell, flatten with the pad; lights follow the legend in the user guide.
- [ ] Click another window: the desk turns safe and the pad goes amber.
- [ ] Settings → Broker with paper keys: PAPER · ALPACA badge, live data during US hours.
- [ ] Export: CSV and JSONL open; `read_csv_auto` reads the CSV.
- [ ] Task Manager → Startup apps lists **Click Widget helper**. Quit Click Widget, unplug and
      replug the pad: the panel pops up within a few seconds.
- [ ] Sign out and back in with the pad connected: Click Widget is in the tray.
- [ ] Uninstall both: **Click Widget helper** is gone from Startup apps; `%APPDATA%\click-trading`
      stays (user data) unless removed by hand.

## Not included (decisions for the owner)

- **Code signing.** Unsigned installers trigger SmartScreen and antivirus first-run checks.
- **Licence.** `LICENSE.md`: RedOrca Noncommercial License 1.0.0 (based on the PolyForm Noncommercial License 1.0.0), Copyright (c) 2026 Red Orca. Free for non-commercial use; commercial use needs Red Orca's permission.
- **CI.** Suggested (lint, test, build on push), but not added: no `.github/` files without an
  explicit go-ahead.
- **Auto-update.** Tauri's updater would need a signing key and a release feed.
