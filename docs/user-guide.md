# User guide

## 1. Install

Download two files from the [Releases page](https://github.com/Martysunshine/click-trading/releases),
one for Click Widget and one for Click Trading, for your system. `SHA256SUMS.txt` on the same page
lists their checksums.

| System | Files | Status |
| --- | --- | --- |
| Windows 10 and 11, x64 | `Click-Widget_<version>_windows_x64-setup.exe`, `Click-Trading_<version>_windows_x64-setup.exe` | Tested end to end with the clicker |
| macOS 11 or later, Apple Silicon and Intel | `Click-Widget_<version>_macos_universal.dmg`, `Click-Trading_<version>_macos_universal.dmg` | Preview |
| Linux x86_64 | The `_linux_amd64.deb`, `_linux_x86_64.rpm` or `_linux_x86_64.AppImage` file of each app | Preview |

*Preview* means built and unit-tested on that system, but not yet verified with a physical clicker
there. Reports are welcome in the repository's issues.

### Windows

1. Run both installers. They install for the current user only (`%LOCALAPPDATA%\Click Widget` and
   `%LOCALAPPDATA%\Click Trading`) and need no administrator rights.
2. The installers are not code-signed yet, so SmartScreen shows "Windows protected your PC" the
   first time: choose **More info → Run anyway**.
3. Plug in the clicker. Click Widget appears in the notification area.

To uninstall, use **Settings → Apps → Installed apps**. Removing Click Widget also removes its
plug-in helper from Startup apps.

### macOS

1. Open each `.dmg` and drag the app into **Applications**.
2. The apps are ad-hoc signed but not notarized, so Gatekeeper stops the first launch. On macOS 14
   and earlier, Control-click the app, choose **Open**, then **Open** again. On macOS 15 and later,
   try to open the app once, then choose **Open Anyway** in **System Settings → Privacy & Security**.
3. Plug in the clicker. Click Widget lives in the menu bar and has no Dock icon. macOS may ask
   for two permissions, which you can also grant later in **System Settings → Privacy & Security**:
   - **Input Monitoring.** The clicker's control channel shares a USB interface with its keys, so
     macOS treats talking to it like reading a keyboard. Click Widget needs this to reach the
     clicker. macOS may ask you to quit and reopen Click Widget afterwards.
   - **Accessibility.** Only for actions that type a shortcut for you (see *Combos* below).

To uninstall, first turn off **Open when the clicker is plugged in** and **Start when you sign in**
in Click Widget's Settings, so no login item is left behind, then quit both apps and move them
from Applications to the Bin.

### Linux

1. Install both packages with your package manager, which also pulls in their dependencies:

   ```bash
   # Ubuntu, Debian
   sudo apt install ./Click-Widget_<version>_linux_amd64.deb ./Click-Trading_<version>_linux_amd64.deb
   # Fedora
   sudo dnf install ./Click-Widget_<version>_linux_x86_64.rpm ./Click-Trading_<version>_linux_x86_64.rpm
   ```

2. The Click Widget package installs a udev rule, `/usr/lib/udev/rules.d/70-click-widget.rules`,
   that lets the user signed in at the computer talk to the clicker. Replug the clicker after
   installing.
3. **AppImage instead:** make both files executable (`chmod +x Click-*.AppImage`) and run them.
   Keep Click Widget's AppImage where it is afterwards: its sign-in entries point at that path. An
   AppImage installs nothing, so add the udev rule once by hand, then replug the clicker:

   ```bash
   echo 'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="8089", ATTRS{idProduct}=="000c", MODE="0660", TAG+="uaccess"' \
     | sudo tee /etc/udev/rules.d/70-click-widget.rules \
     && sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw
   ```

4. Click Widget shows an AppIndicator icon in the tray; open the panel from the icon's menu. Stock
   GNOME shows tray icons only with the AppIndicator extension, which Ubuntu ships enabled.

To uninstall, first turn off **Open when the clicker is plugged in** and **Start when you sign in**
in Click Widget's Settings, so no sign-in entry is left behind. Then remove the packages
(`sudo apt remove click-widget click-trading`, or `dnf remove`), which also removes the udev rule.
For AppImages, delete the files and `/etc/udev/rules.d/70-click-widget.rules`.

On every system your data (settings, journal, exports, pad backups) stays after uninstalling; see
[Where your data lives](#where-your-data-lives) to remove it by hand.

## 2. Click Widget: your pad's normal behaviour

Click Widget lives in the tray, as a three-key icon: the notification area on Windows, the menu bar
on macOS, the AppIndicator tray on Linux. Click the icon to open the panel (on Linux, choose it
from the icon's menu).

- **Keys & lights.** Click a key on the drawing to select it.
  - *Key N does:* record a shortcut (click the field, press the shortcut), pick a preset (Copy,
    Paste, Cut, Undo, F13-F15...), a media action, or nothing.
  - *Light:* colour, Steady / Breathe / Blink, what a press does (light up, go dark), speed.
- Changes are **live on the pad immediately but not saved**: unplugging the pad undoes them.
  Press **Save to pad** to keep them, or **Revert** to undo.
- **Brightness** dims all three lights together. It is saved to the pad with *Save to pad*.
- **Move and pin:** drag the panel by its header. The pin button keeps it on screen where you
  put it (and remembers the spot); unpinned, it is a tray pop-up that hides when you click away.
- **Resize:** drag any edge of the panel to make it taller or wider; the size is remembered.
  It always fits the screen it opens on, and everything inside scrolls, so no option is ever
  out of reach.
- **Profiles** keep named sets on this computer (keys, lights, brightness, PC actions, combos);
  **Backups** snapshot the whole pad. The first time the widget sees a pad it backs it up
  automatically, to `backups/first-seen-*.clicker-backup.json` in the
  [data folder](#where-your-data-lives).
- **Settings:** open when the clicker is plugged in, start when you sign in, quick lock, pop up
  when the clicker is plugged in, light/dark theme, trading-light brightness.

### When you plug the clicker in

With **Open when the clicker is plugged in** on (the default), Click Widget comes up whenever you
connect the clicker, even after you quit it.

- Plugging the clicker in opens the panel, or only the tray icon if **Pop up when the clicker is
  plugged in** is off.
- At sign-in, if the clicker is already connected, Click Widget starts in the tray.
- A small helper does this: the same program started with `--watch`, with no window. It starts
  when you sign in and uses a few megabytes and no CPU while it waits. Each system registers it
  its own way: on Windows, Task Manager lists it under Startup apps as **Click Widget helper**
  (its log is `%APPDATA%\click-trading\helper.log`); on macOS it is a login item; on Linux an
  XDG autostart entry.
- Turning the setting off stops the helper and removes it from startup. The Windows uninstaller
  removes it too; on macOS and Linux, turn the setting off before you uninstall.
- **Start when you sign in** is separate: it starts Click Widget at sign-in even when the clicker
  is not connected.
- On a computer without Click Widget nothing opens: computers do not start programs when a USB
  device is plugged in, and the pad stores keys and lights, not software. The keys and lights saved
  to the pad still work there. Install Click Widget once on each computer where you want its
  extras; from then on it opens whenever the clicker is plugged in.

### Quick lock

Press **all three keys together, twice in a row**: the clicker locks. Its keys do nothing and its
lights go off. Do it again and everything comes back exactly as it was: your mapping and lights,
or Click Trading's keys and lights if it had them.

- The panel shows **Locked** with an **Unlock** button, the lock button in the panel's header
  locks or unlocks it, and so does **Lock / unlock the clicker** in the tray icon's menu.
- "Together" means within 100 ms; the second press has to come within 0.9 s of the first.
- While Click Trading has the keys, locking also makes the desk safe, and the desk shows
  **Pad locked**. Several keys pressed at once never trade: the desk ignores them and makes
  itself safe. If the desk is **armed**, the first key of a three-key press may still act before
  the second one lands, so make the desk safe (Esc) before you lock.
- Unplugging the pad, or restarting Click Widget, always unlocks it.
- To have it, Click Widget reads every press itself (see *Combos* below), so the gesture never
  types anything. Turn **Quick lock** off in Settings if you would rather the pad acted entirely
  on its own; turning it off while locked unlocks the pad.

### What a key can do

| Kind | Examples | Works on other computers? |
| --- | --- | --- |
| Shortcut | Copy, Paste, Undo, F13-F15, anything you record; on Windows also Task Manager (Ctrl+Shift+Esc), Lock (Win+L), Snip and Clipboard history | Yes: stored on the pad |
| Media | Volume, play/pause, next track, calculator, browser keys | Yes: stored on the pad |
| Pad | Brightness up/down, lights on/off, next light effect | Yes: the pad does it itself |
| Developer | **Windows:** Terminal, Terminal/PowerShell/CMD as administrator, Claude Code, Task Manager, Device Manager, Services, Event Viewer, environment variables, edit hosts (admin), flush DNS, VS Code, restart Explorer. **macOS:** Terminal, Activity Monitor, System Settings, Console and more. **Linux:** terminal, system monitor, files and more | No: Click Widget runs it on this computer |
| Run | Your own command (optionally as administrator, window kept open), or open any program, folder or link | No: Click Widget runs it on this computer |

A shortcut stored on the pad is a key combination, so it does what that combination does on the
computer the pad is plugged into: Ctrl+C copies on Windows and Linux, while a Mac copies with
Cmd+C.

Every Developer and Run action has a ▶ button to try it before assigning it. Administrator actions
ask first: UAC on Windows, the password dialog on macOS, polkit on Linux.

### Combos

The **Combos** tab sets an action for K1+K2, K2+K3, K1+K3 and all three together. Press the
keys within about 100 ms of each other.

- A key that is part of no combo still acts the moment you press it.
- A key that is part of a combo waits up to 100 ms for its partner. A quick tap acts as soon as
  you let go, so you won't notice the wait.
- Pressing two keys that have no combo does both keys' own actions.
- With quick lock on, all three keys together is the lock gesture: a single three-key press
  does its combo (if one is set) once it is clear no second press is coming, never the three
  keys' own actions.
- While Click Widget handles the keys, it does each key's own pad action itself when this computer
  can (shortcuts, media keys, the pad's light controls). What only the pad can do (screen
  brightness, mouse buttons, tap/hold) stays on the pad, which does it immediately. Layer keys
  can't work then; the key editor warns about those.
- Holding a single key repeats it, like a keyboard (typing, volume, brightness). Holding never
  repeats anything that opens a program or runs a command, and a combo never repeats.
- If something can't start (a wrong path, say), the panel says why for a few seconds.
  Declining Windows' administrator prompt isn't reported as an error.

Quick lock, combos and PC actions need Click Widget, because the pad's firmware can't do them.
While any of them is on, Click Widget switches the pad to its own layer, reads the presses itself
and performs the actions, including single presses (shortcuts are typed for you). Typing a
shortcut needs the Accessibility permission on macOS, and an X11 session on Linux. Under Wayland,
which doesn't let apps type into other apps, Click Widget leaves those keys to the pad, so they
do their saved actions, and a combo set to a shortcut or media key says why it can't run. Until
Accessibility is granted on macOS, the keys likewise stay with the pad. Your saved mapping stays
on the pad's first layer, so on another computer, or with Click Widget closed, the pad does its
saved shortcuts and media keys. Saving always happens with the first layer active, so the pad
never wakes up silent elsewhere. If Click Widget is ended abruptly (force-quit), unplug and replug
the pad to get its own mapping back.

### Plugging the pad into another computer

Click Widget is a program on this computer; it doesn't travel with the pad. What you **saved to
the pad** (shortcuts, media keys, pad actions, lights, brightness) works on any computer without
installing anything. Developer, Run and combo actions need Click Widget installed and running on
that computer.

Keep the vendor's own web configurator closed while Click Widget runs.

## 3. Click Trading: the desk

Start Click Trading. It starts Click Widget if it is not running, and takes over the pad's keys
("Pad live" in the top bar). Close Click Trading and your normal mapping comes straight back.

### Venue

- **Simulator** (default, no account needed): prices and fills are generated locally. Marked
  SIMULATED in amber.
- **Alpaca paper**: real market data, simulated fills, no money. Marked PAPER · ALPACA in green.
  Settings → Broker → paste your paper **API key ID** and **secret** → *Save and connect*.
  The keys go to the system's credential store, never to a file: Windows Credential Manager, the
  macOS Keychain, or on Linux the Secret Service (GNOME Keyring or KWallet). After an update, macOS
  may ask once more to let Click Trading use them.

If an automated system such as trading-stockbot already trades an Alpaca paper account, give Click
Trading its own (see [stockbot.md](stockbot.md)).

### Trading

1. Pick a symbol: search box (`/`) or the watchlist. Stocks as `AAPL`, crypto as `BTC/USD`.
2. Set **Size per press**: shares (units for crypto) or dollars; presets or a custom value.
   `Alt+1` to `Alt+5` pick a preset.
3. **Arm** the desk with the switch at the top right. It glows red while armed.
4. Press:

| Pad key (default) | Screen | Keyboard | Does |
| --- | --- | --- | --- |
| Key 1 | BUY | `Alt+B` | Buy the size. If short, buys back (covers) up to the short. |
| Key 2 | SELL | `Alt+S` | Sell the size. If long, sells down to flat at most; if flat, opens a short. |
| Key 3 | FLAT | `Alt+F` | Cancels working orders in the symbol and closes the position at market. |
| | | `Esc` | Makes the desk safe. |

On macOS the shortcuts use Option in place of Alt (`Option+B`, `Option+1`).

One press never flips a position: from long 5, a sell of 10 sells 5. Press again to go short.

### Rearranging the keys

- **Drag** a key on screen onto another to swap them: the physical pad keys swap with them, and
  so do their colours.
- **Hover** over a key for a moment: a menu opens where you choose what that key does
  (BUY / SELL / FLAT) and its **colour** (swatches, any colour, or back to the action's colour).
  The pad lights that colour while the desk is armed.
- Changing what a key does while armed makes the desk safe, so a key you have just moved can't
  surprise you. Colours can change at any time.

### Profit and loss

- The position card shows **unrealized P&L live**: re-marked to the quote midpoint on every
  update ("LIVE"), or the last trade / broker price when no fresh quote is available. The same
  live marking drives Equity and Today in the top bar, the Positions tab, and the FLAT key caption
  ("close 5 · +$12.30").
- **Session** is realized P&L: what closing fills locked in since the desk connected. Every closing
  fill's toast says what that trade made ("Sold 5 AAPL @ 232.42 · +$0.20 realized").

### The pad's lights while Click Trading has it

| Light | Means |
| --- | --- |
| All three dim amber | Desk is safe: keys do nothing |
| Green / red / white | Armed and flat: buy, sell, flatten |
| Flatten key green or red | Armed with a long or short position |
| Breathing | An order is working |
| One white flash | A fill |
| Fast red blink | Refused or rejected |
| Off | Armed, but the price feed is stale: don't press |

The on-screen keycaps show exactly the same colours.

### When the desk makes itself safe

Losing window focus (on by default), idle for 15 minutes, losing market data for 4 seconds,
reaching the daily loss limit, changing symbol or venue, an order whose outcome is unknown.
All limits are in Settings → Risk limits.

## 4. Journal and export

Every press (including refused ones), order, broker update and fill is journaled in `journal.db`
in the data folder. **Export** (bottom panel or Settings → Data) writes a CSV of orders and a JSONL
of all events to the `exports` folder next to it and opens the folder. Format:
[export.md](export.md).

### Where your data lives

| System | Data folder |
| --- | --- |
| Windows | `%APPDATA%\click-trading` |
| macOS | `~/Library/Application Support/click-trading` |
| Linux | `~/.config/click-trading` (or `$XDG_CONFIG_HOME/click-trading`) |

It holds the settings of both apps, the journal, exports, pad backups and, on Windows, the helper's
log. Uninstalling leaves it in place; delete the folder to remove everything. The Alpaca keys are
not in it: before you uninstall, choose **Remove** next to the saved keys in Click Trading's
**Settings → Broker**, or delete the `click-trading` entries in the system's credential manager.

## 5. Troubleshooting

| Symptom | Fix |
| --- | --- |
| "Widget off" in the top bar | Start Click Widget (Start menu, Applications or your app menu), or check that antivirus is not blocking it. |
| "No pad" | Plug the pad in; the widget finds it within 3 seconds. |
| Linux: the clicker is plugged in but not found | The udev rule is missing: install it (see [Linux](#linux)), then replug the clicker. |
| macOS: the clicker is plugged in but not found | Allow Click Widget under **System Settings → Privacy & Security → Input Monitoring**, then quit and reopen it. If it is allowed but has no effect (after an update, say), remove Click Widget from the list and add it again. |
| Linux: no tray icon | Stock GNOME needs the AppIndicator extension: Ubuntu ships it enabled; on Fedora install "AppIndicator and KStatusNotifierItem Support". KDE, Cinnamon and Xfce have a tray. |
| Linux: an AppImage does not start | Install FUSE 2 (`libfuse2` on Ubuntu 22.04, `libfuse2t64` on Ubuntu 24.04, `fuse-libs` on Fedora), or use the `.deb` or `.rpm`. |
| Shortcuts from PC actions or combos are not typed | macOS: allow Click Widget under **Accessibility** (it notices within 5 seconds). Linux: sign in to an X11 session; under Wayland the keys keep their saved pad actions. |
| Linux: saving the Alpaca keys fails | Start or unlock the desktop's keyring (GNOME Keyring or KWallet); Click Trading stores keys only there. |
| Keys type characters while trading | Click Trading has not claimed them: see the pad chip in the top bar. |
| Pad keys dead after a crash | Start Click Widget again (it resets the pad), or replug the pad. |
| Trading lights not visible on the pad | Widget Settings → turn off "Trading lights follow the trading layer". |
| "The US stock market is closed" | Stocks trade in pre-market, regular and after-hours sessions only; crypto trades around the clock. |
| Windows: a freshly built app shows a black window for ~20 s | Antivirus (e.g. Avast CyberCapture) is inspecting the new executable. Installed builds are inspected once. |
