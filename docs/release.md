# Building and releasing

Click Trading and Click Widget ship together, with one version, for Windows (x64), macOS
(universal: Apple Silicon and Intel) and Linux (x86_64). `scripts/release.mjs` holds the version
check, the release file names and the checksum code; the build scripts and the Release workflow
all call it.

## Version

Every release sets the same semver version in all of these:

| File | Field |
| --- | --- |
| `Cargo.toml` | `[workspace.package] version` (every crate inherits it) |
| `package.json`, `apps/trading/package.json`, `apps/widget/package.json` | `version` |
| `apps/trading/src-tauri/tauri.conf.json`, `apps/widget/src-tauri/tauri.conf.json` | `version` |

Then run `cargo update --workspace` to refresh `Cargo.lock`, add a `docs/CHANGELOG.md` entry and
commit. `pnpm release:version` prints the version and fails if any of these files (or the
workspace members in `Cargo.lock`) disagree; every build script runs it first.

## Release files

| Platform | Click Trading | Click Widget |
| --- | --- | --- |
| Windows | `Click-Trading_<v>_windows_x64-setup.exe` | `Click-Widget_<v>_windows_x64-setup.exe` |
| macOS | `Click-Trading_<v>_macos_universal.dmg` | `Click-Widget_<v>_macos_universal.dmg` |
| Linux | `Click-Trading_<v>_linux_amd64.deb` | `Click-Widget_<v>_linux_amd64.deb` |
|  | `Click-Trading_<v>_linux_x86_64.rpm` | `Click-Widget_<v>_linux_x86_64.rpm` |
|  | `Click-Trading_<v>_linux_x86_64.AppImage` | `Click-Widget_<v>_linux_x86_64.AppImage` |

Plus `SHA256SUMS.txt` over exactly these files. The scripts write them to
`release/<v>/{windows,macos,linux}/` (ignored by git), with `SHA256SUMS.txt` in `release/<v>/`.
The names have no spaces, so GitHub keeps them as they are and a re-upload replaces the file of
the same name.

## Build

| Installers | Command | Runs on | Needs |
| --- | --- | --- | --- |
| Windows | `pnpm release:windows` | Windows 10/11 | Rust (rustup), Node.js 22.13+, pnpm 11, the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) (MSVC build tools, WebView2) |
| Linux | `pnpm release:linux` | Windows, macOS or Linux | Docker, Node.js |
| macOS | `pnpm release:macos` | a Mac | Xcode Command Line Tools, rustup, Node.js 22.13+, pnpm 11 |
| all | the Release workflow | GitHub | see [Release workflow](#release-workflow) |

rustup installs the toolchain pinned in `rust-toolchain.toml` by itself.

**Windows** (`scripts/build-windows.ps1`): per-user NSIS installers, no administrator rights;
they install to `%LOCALAPPDATA%\Click Trading` and `%LOCALAPPDATA%\Click Widget`. The first
build downloads NSIS. The script stops if Click Widget or Click Trading runs from `target\`,
because a running executable cannot be replaced: quit it from the tray first.

**Linux** (`scripts/build-linux.ps1` on Windows, `scripts/build-linux.sh` elsewhere): builds in
an Ubuntu 22.04 container from `scripts/linux/Dockerfile`, so the packages run on Ubuntu 22.04+,
Debian 12+, Fedora 36+ and similar (glibc 2.34 or newer, WebKitGTK 4.1). The working tree is copied in, so
uncommitted changes are included. The first run compiles everything; Cargo, pnpm and Tauri caches
stay in the Docker volumes `click-trading-*`, so later runs are incremental
(`docker volume rm` them to start clean). Compiling needs roughly 1 to 1.5 GB of memory per
parallel job, and with cargo's default of one job per CPU a small Docker VM kills the compiler,
so the scripts size the job count to Docker's memory: two jobs when Docker has about 2 GB (on
Windows, for example `memory=2GB` in `.wslconfig`), one more per extra 1.5 GB. If the build still
runs out of memory, set `CARGO_BUILD_JOBS=1`. `CARGO_BUILD_JOBS`, `CT_DOCKER_IMAGE` and
`CT_DOCKER_VOLUME_PREFIX` override the job count, the image tag and the volume prefix.

- `.deb` and `.rpm` depend on WebKitGTK 4.1, GTK 3 and libdbus; Click Trading also on OpenSSL 3,
  Click Widget also on libudev, libxkbcommon and libayatana-appindicator3 (the tray). `apt` and
  `dnf` install them. Tauri only adds the WebKitGTK, GTK and tray entries by itself, so the rest
  are listed in `apps/*/src-tauri/tauri.linux.conf.json`: check `readelf -d` of the binaries when
  a native library is added. Both put a desktop entry and icons in place (Click Trading under
  Office/Finance, Click Widget under Utility).
- Click Widget's packages also install `/usr/lib/udev/rules.d/70-click-widget.rules`, which lets
  the signed-in user open the clicker without root, and reload udev after install and removal.
- The licence is installed as `/usr/share/doc/<package>/copyright` (deb) and
  `/usr/share/licenses/<package>/LICENSE.md` (rpm).

**macOS** (`scripts/build-macos.sh`): adds the `aarch64-apple-darwin` and `x86_64-apple-darwin`
targets, builds both apps with `--target universal-apple-darwin` and checks each app before it
copies the disk image: universal, ad-hoc signed with the hardened runtime, and for Click Widget
`LSUIElement` (menu bar only, no Dock icon) and `NSAppleEventsUsageDescription` in
`apps/widget/src-tauri/Info.plist`, plus the `com.apple.security.automation.apple-events`
entitlement from `apps/widget/src-tauri/macos/entitlements.plist` (the hardened runtime blocks
the Apple Events it sends through `osascript` to Terminal without it). Minimum macOS: 11. If
macOS asks whether Terminal may control Finder, allow it: Finder lays out the disk image window
(`CI=true` skips that step). Without a Mac, the Release workflow builds them.

## Checksums

```bash
pnpm release:checksums      # writes release/<v>/SHA256SUMS.txt over the release files present
```

Run it again whenever a file changes. To verify downloads, run `sha256sum -c --ignore-missing
SHA256SUMS.txt` in the download folder on Linux; on macOS (`shasum -a 256 <file>`) and Windows
(`Get-FileHash <file>`), compare the printed hash with the file's line in `SHA256SUMS.txt`.

## Signing and first launch

| Platform | Status | What users see the first time |
| --- | --- | --- |
| Windows | unsigned | SmartScreen: "Windows protected your PC" → **More info** → **Run anyway**. Antivirus software may scan the first start. |
| macOS | ad-hoc signed, not notarized | Gatekeeper blocks the app. macOS 14 and earlier: Control-click the app → **Open** → **Open**. macOS 15 and later: open it once, then **System Settings → Privacy & Security → Open Anyway** and confirm. |
| Linux | packages unsigned | Nothing: `sudo apt install ./<file>.deb`, `sudo dnf install ./<file>.rpm`, or `chmod +x` the AppImage and run it. |

macOS notes:

- Click Widget may ask for **Input Monitoring** (the clicker's vendor channel shares a USB
  interface with its keys), **Accessibility** (to type shortcuts) and **Automation** of Terminal
  (the first time a key opens a Terminal window); all three are in System Settings → Privacy &
  Security. An ad-hoc signature changes with every build, so macOS can ask again after an update;
  if a permission is on but has no effect, remove the app from that list and add it again.
- Click Trading keeps broker keys in the login keychain; after an update macOS may ask once more
  to allow access.
- A Developer ID certificate and notarization (paid Apple Developer Program) remove the warning:
  set `APPLE_SIGNING_IDENTITY`, plus `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID`, and Tauri
  signs and notarizes instead of the ad-hoc signature in `tauri.macos.conf.json`.

## Linux: the clicker with the AppImage

The `.deb` and `.rpm` of Click Widget install the udev rule. With the AppImage, install it once:

```bash
echo 'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="8089", ATTRS{idProduct}=="000c", MODE="0660", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-click-widget.rules && sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw
```

AppImages need FUSE 2: if one does not start, install `libfuse2t64` (Ubuntu 24.04+), `libfuse2`
(Ubuntu 22.04) or `fuse-libs` (Fedora). Keep the AppImage where it is once autostart is on, since
the autostart entry points at its path.

## Clean-machine checklists

Run on a user account that has never had the apps. Settings, journal, exports and pad backups
live in `click-trading` under `%APPDATA%` (Windows), `~/Library/Application Support` (macOS) or
`~/.config` (Linux) and survive an uninstall.

**All platforms**

- [ ] Click Widget appears in the tray (menu bar on macOS); with no pad: "Plug in the clicker".
- [ ] Plug the pad in: name and firmware appear within 3 s; a `first-seen-*` backup is written.
- [ ] Remap key 1 to F13 without saving; unplug and replug; the original mapping is back.
- [ ] Remap and **Save to pad**; replug; the new mapping stays. Restore the first-seen backup.
- [ ] Start Click Trading: SIMULATED badge, chart moves, "Pad live" in the top bar.
- [ ] Arm, buy, sell, flatten with the pad; lights follow the legend in the user guide.
- [ ] Click another window: the desk turns safe and the pad goes amber.
- [ ] Settings → Broker with paper keys: PAPER · ALPACA badge, live data during US hours; the
      keys are still there after a restart (Linux needs a Secret Service such as GNOME Keyring
      or KWallet).
- [ ] Export: CSV and JSONL open; `read_csv_auto` reads the CSV.
- [ ] With start-with-the-computer on, sign out and back in with the pad connected: Click Widget
      is running.

**Windows**

- [ ] Both installers run without administrator rights.
- [ ] Keys typed into Notepad while Click Trading runs produce nothing; close Click Trading and
      they type again.
- [ ] Task Manager → Startup apps lists **Click Widget helper**. Quit Click Widget, unplug and
      replug the pad: the panel pops up within a few seconds.
- [ ] Uninstall both: **Click Widget helper** is gone from Startup apps; user data stays.

**macOS**

- [ ] Each disk image opens; drag the app to Applications; the first-launch steps above work on
      the macOS versions you support (11 and later).
- [ ] Click Widget has a menu bar icon and no Dock icon.
- [ ] The Input Monitoring and Accessibility prompts appear when needed, and a shortcut action
      types into TextEdit once Accessibility is on.
- [ ] A key with a keep-open Run action asks once to control Terminal, then opens the window.
- [ ] Both apps run on Apple Silicon and, if one is available, on an Intel Mac.

**Linux** (at least Ubuntu 22.04 or 24.04 and Fedora)

- [ ] `sudo apt install ./Click-Widget_<v>_linux_amd64.deb` (and `dnf install` of the `.rpm`)
      pulls in the dependencies; both apps appear in the application menu with their icons.
- [ ] `/usr/lib/udev/rules.d/70-click-widget.rules` exists; with the pad plugged in,
      `getfacl /dev/hidraw*` lists the signed-in user and the widget opens the pad without root.
- [ ] The tray icon shows. GNOME needs the AppIndicator extension (Ubuntu ships it; on Fedora
      install "AppIndicator and KStatusNotifierItem Support"); KDE, Cinnamon and Xfce have a tray.
- [ ] The AppImages start; with the udev rule installed by hand the widget opens the pad.
- [ ] `sudo apt remove click-widget` (or `dnf remove`) removes the udev rule.

## Publish a GitHub release

1. Set the version, update `docs/CHANGELOG.md`, commit and push.
2. Build: `pnpm release:windows` and `pnpm release:linux` on Windows, `pnpm release:macos` on a
   Mac (or let the Release workflow add macOS), then `pnpm release:checksums`.
3. Create a **draft** release and attach the files:

   ```bash
   gh release create v<v> --draft --title "Click Trading and Click Widget <v>" \
     --notes-file <notes.md> release/<v>/*/* release/<v>/SHA256SUMS.txt
   ```

4. Optionally run the Release workflow (below): it adds or replaces every installer with a CI
   build and rewrites `SHA256SUMS.txt`.
5. Check the draft: the 10 installers plus `SHA256SUMS.txt`, names as in the table above, notes,
   and a download or two against the checksums. Then **Publish**; GitHub creates the tag `v<v>` on
   the draft's target commit.

## Release workflow

`.github/workflows/release.yml` builds everything on GitHub-hosted runners: Windows
(`windows-latest`), macOS (`macos-latest`) and Linux (`ubuntu-22.04`, the same packages as the
Docker image). Each build job first runs `pnpm install --frozen-lockfile`, `pnpm -r typecheck`,
`pnpm -r test` and `cargo test --workspace --locked` (plus `cargo clippy -D warnings` on Linux).
The last job writes `SHA256SUMS.txt` and uploads it, with exactly the 10 installers it lists, to
the draft release `v<version>`: it finds an existing draft for that tag or creates one, replaces
assets of the same name, never publishes, and stops if the release is already published.

It is manual only: it has no push, pull request, tag or schedule trigger. Run it only while the
repository is public, where GitHub Actions minutes are free (private repositories are billed):
**Actions → Release → Run workflow**, pick the branch, **Run workflow**.

## Not included

- **Code signing.** Windows installers are unsigned and macOS apps ad-hoc signed (see above).
- **Auto-update.** Tauri's updater would need a signing key and a release feed.
- **Continuous integration.** Only the manual Release workflow exists; checks on every push would
  need a separate workflow.
- **Licence.** `LICENSE.md`: RedOrca Noncommercial License 1.0.0 (based on the PolyForm
  Noncommercial License 1.0.0), Copyright (c) 2026 Red Orca. Free for non-commercial use;
  commercial use needs Red Orca's permission.
