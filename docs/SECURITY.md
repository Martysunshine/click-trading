# Security policy

Click Trading and Click Widget run on your computer, control a USB device and hold broker
credentials. We take reports about them seriously, and we are grateful to anyone who helps keep
their users safe.

## Supported versions

| Version | Supported |
| --- | --- |
| Latest `main` (0.1.x) | Yes |
| Anything older | No |

Fixes land on `main` and ship in the next 0.1.x release, for Windows, macOS and Linux.

## Scope

In scope:

- **Click Trading** (`apps/trading`): the paper-trading desk, its safety rules and its order
  handling.
- **Click Widget** (`apps/widget`): the tray app that drives the pad and runs PC actions.
- **The device codec** (`crates/clicker`): how commands for the pad are encoded and replies
  decoded, including the command allowlist.
- **Credential handling**: how Alpaca paper keys are stored, read and displayed.
- **The local channel between Click Trading and Click Widget**: the named pipe
  `\\.\pipe\click-widget` on Windows, a per-user Unix socket on macOS and Linux.
- **The installers and packages**, including the Linux udev rule.

Examples of what we want to hear about: a way to make the codec send a blocked command, a way for
another user or machine to send messages over the pipe or socket, keys leaking into files, logs or
exports, a path to a live-trading endpoint, or a press that reaches the broker while the desk is
safe.

Out of scope:

- Vulnerabilities in Alpaca's services, the pad's firmware, the system web views (WebView2,
  WKWebView, WebKitGTK) or the operating systems themselves. Please report those to their vendors.
- The SmartScreen and Gatekeeper warnings on the unsigned Windows installers and the un-notarized
  macOS apps. They are a known limitation, described below.
- Attacks that already require administrator (root) rights or code running as the same user,
  unless they defeat a protection the apps are meant to enforce, such as the command allowlist.

## Reporting a vulnerability

Please report vulnerabilities privately. **Do not open a public issue, discussion or pull request
for a vulnerability.**

- **Preferred:** use **Report a vulnerability** on the repository's
  [Security tab](https://github.com/Martysunshine/click-trading/security) (GitHub private
  vulnerability reporting).
- **Alternatively:** use the contact options at [redorca.tech](https://redorca.tech).

A good report includes:

- the affected app or crate, and the version or commit;
- your operating system and its version and, for device issues, the pad's firmware version;
- the steps to reproduce, and a proof of concept if you have one;
- the impact you expect, and a suggested fix if you have one.

Remove the pad's serial number from any device backup or `clicker info` output you attach, and
never send API keys, even paper ones.

## What to expect

- We acknowledge your report within a few business days.
- We keep you informed while we investigate, agree a fix and a disclosure date with you, and
  credit you in the advisory and the changelog if you would like that.
- This is a small project with no bug bounty program. We can offer thanks and public credit, but
  no payment.

Please give us reasonable time to release a fix before you disclose an issue publicly, and test
only against your own machine, pad and paper account.

## Security design notes

- **Paper trading only.** The Alpaca hosts are hard-coded to the paper service in
  `crates/broker/src/alpaca.rs`. There is no live adapter and no setting that changes the host,
  and the unit test `alpaca::tests::endpoints_are_paper_only` fails if a live trading host appears
  in the broker sources. The built-in simulator needs no account at all.
- **Keys live in the system's credential store**, never in files: Windows Credential Manager, the
  macOS Keychain, or the Secret Service on Linux (GNOME Keyring, KWallet), under Click Trading's
  own `click-trading/alpaca-paper:*` entries. A key ID that looks like a live key triggers a
  warning.
- **The local channel is local only.** On Windows, Click Widget creates `\\.\pipe\click-widget`
  with remote clients rejected, so it cannot be reached over the network. On macOS and Linux it
  listens on a Unix socket with mode 0600 in a per-user folder (`$TMPDIR` on macOS,
  `$XDG_RUNTIME_DIR` on Linux), so only the user running the apps can connect, and each app also
  checks that the process at the other end runs as the same user.
- **The device codec allowlists commands.** `crates/clicker/src/v2.rs` can encode only the
  commands the apps need. Bootloader, reboot and factory reset, VID/PID and USB option bytes,
  passwords, scripts and HID injection cannot be encoded at all, and
  `v2::tests::dangerous_commands_cannot_be_encoded` enforces this.
- **Flash is written only on an explicit save.** Every other device write goes to the pad's RAM,
  which a replug clears.
- **The Linux udev rule is narrow.** It matches only the clicker's USB IDs (`8089:000c`) and gives
  its hidraw nodes mode 0660, owned by root, plus the `uaccess` tag, so only the user signed in at
  the computer can open them.
- **PC actions run only what you configure.** Click Widget's Developer and Run actions start with
  your own rights. Their administrator versions ask first: UAC on Windows, the administrator
  password dialog on macOS, polkit on Linux.
- **Device backups contain the pad's serial number.** They are stored in the `backups` folder of
  the data folder (`%APPDATA%\click-trading` on Windows, `~/Library/Application Support/click-trading`
  on macOS, `~/.config/click-trading` on Linux), and `backups/` and `*.clicker-backup.json` are
  git-ignored so that a backup is not committed by accident.
- **Installers are not code-signed yet.** The Windows installers are unsigned and the macOS apps
  are ad-hoc signed but not notarized, so SmartScreen, Gatekeeper and some antivirus products warn
  on first run. Download installers only from this repository's Releases page and compare them with
  its `SHA256SUMS.txt`, or build them from source.
