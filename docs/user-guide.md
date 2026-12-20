# User guide

## 1. Install

Run both installers (`Click Widget_*_x64-setup.exe`, `Click Trading_*_x64-setup.exe`). They install
for the current user only, no administrator rights needed. Plug in the clicker.

## 2. Click Widget: your pad's normal behaviour

Click Widget lives in the system tray (the three-key icon). Click the icon to open the panel.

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
- **Profiles** keep named sets on this PC (keys, lights, brightness, PC actions, combos);
  **Backups** snapshot the whole pad. The first time the widget sees a pad it backs it up
  automatically (`%APPDATA%\click-trading\backups\first-seen-*.clicker-backup.json`).
- **Settings:** start with Windows, pop up when the pad is plugged in, light/dark theme,
  trading-light brightness.

### What a key can do

| Kind | Examples | Works on other computers? |
| --- | --- | --- |
| Shortcut | Copy, Paste, Task Manager (Ctrl+Shift+Esc), Lock (Win+L), Snip, Clipboard history, F13-F15, anything you record | Yes: stored on the pad |
| Media | Volume, play/pause, next track, calculator, browser keys | Yes: stored on the pad |
| Pad | Brightness up/down, lights on/off, next light effect | Yes: the pad does it itself |
| Developer | Terminal, Terminal/PowerShell/CMD as administrator, Claude Code, Task Manager, Device Manager, Services, Event Viewer, environment variables, edit hosts (admin), flush DNS, VS Code, restart Explorer | No: Click Widget runs it on this PC |
| Run | Your own command (optionally as administrator, window kept open), or open any program, folder or link | No: Click Widget runs it on this PC |

Every Developer and Run action has a ▶ button to try it before assigning it.

### Combos

The **Combos** tab sets an action for K1+K2, K2+K3, K1+K3 and all three together. Press the
keys within about 70 ms of each other.

- A key that is part of no combo still acts the moment you press it.
- A key that is part of a combo waits up to 70 ms for its partner. A quick tap acts as soon as
  you let go, so you won't notice the wait.
- Pressing two keys that have no combo does both keys' own actions.
- While Click Widget handles the keys, it also does each key's own pad action: shortcuts,
  media keys and the pad's light controls (brightness, lights on/off, next effect, effect
  speed). Mouse, tap/hold and layer actions it can't do; the key editor warns about those, and
  pressing such a key says why nothing happened.
- Holding a single key repeats it, like a keyboard (typing, volume, brightness). Holding never
  repeats anything that opens a program or runs a command, and a combo never repeats.
- If something can't start (a wrong path, say), the panel says why for a few seconds.
  Declining Windows' administrator prompt isn't reported as an error.

Combos and PC actions need Click Widget, because the pad's firmware can't do them. While any
are set, Click Widget switches the pad to a silent layer, reads the presses itself and performs
every action, including single presses (shortcuts are typed for you). Your saved mapping stays
on the pad's first layer, so on another computer, or with Click Widget closed, the pad does its
saved shortcuts and media keys. Saving always happens with the first layer active, so the pad
never wakes up silent elsewhere.

### Plugging the pad into another computer

Click Widget is a program on this PC; it doesn't travel with the pad. What you **saved to the
pad** (shortcuts, media keys, pad actions, lights, brightness) works on any computer without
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
  The keys go to Windows Credential Manager, never to a file.

Use an Alpaca paper account that the trading-stockbot does **not** use (see
[stockbot.md](stockbot.md)).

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

Every press (including refused ones), order, broker update and fill is journaled in
`%APPDATA%\click-trading\journal.db`. **Export** (bottom panel or Settings → Data) writes a CSV of
orders and a JSONL of all events to `%APPDATA%\click-trading\exports\` and opens the folder.
Format: [export.md](export.md).

## 5. Troubleshooting

| Symptom | Fix |
| --- | --- |
| "Widget off" in the top bar | Start Click Widget (Start menu), or check it is not blocked by antivirus. |
| "No pad" | Plug the pad in; the widget finds it within 3 seconds. |
| Keys type characters while trading | Click Trading has not claimed them: see the pad chip in the top bar. |
| Pad keys dead after a crash | Start Click Widget again (it resets the pad), or replug the pad. |
| Trading lights not visible on the pad | Widget Settings → turn off "Trading lights follow the trading layer". |
| "The US stock market is closed" | Stocks trade in pre-market, regular and after-hours sessions only; crypto trades around the clock. |
| Freshly built app shows a black window for ~20 s | Antivirus (e.g. Avast CyberCapture) is inspecting the new executable. Installed builds are inspected once. |
