<p align="center">
  <img src="docs/media/hero.png" width="100%" alt="Click Trading by Red Orca: a three-key clicker glowing green, red and white on a trading desk">
</p>

<p align="center">
  <b>Click Trading</b> turns a tiny three-key macro pad into a one-handed <b>paper-trading</b> desk,
  with live prices, live P&amp;L and lights that tell you exactly where you stand.<br>
  When the trading's done, <b>Click Widget</b> gives the same three keys a day job.
</p>

<p align="center">
  <b>3</b> keys &nbsp;·&nbsp; <b>3</b> lights &nbsp;·&nbsp; <b>0</b> real dollars
</p>

<p align="center">
  <sub>
    <a href="#meet-the-clicker">Meet the clicker</a> &nbsp;·&nbsp;
    <a href="#the-desk">The desk</a> &nbsp;·&nbsp;
    <a href="#how-a-trade-feels">How a trade feels</a> &nbsp;·&nbsp;
    <a href="#the-lights-decoded">The lights</a> &nbsp;·&nbsp;
    <a href="#after-the-closing-bell">Click Widget</a> &nbsp;·&nbsp;
    <a href="#is-this-real-money">Real money?</a> &nbsp;·&nbsp;
    <a href="#get-it-running">Get it running</a>
  </sub>
</p>

<br>

## Meet the clicker

<p align="center">
  <a href="docs/media/clicker.mp4"><img src="docs/media/clicker.gif" width="720" alt="A finger presses the green BUY key on the clicker and a ring of green light ripples across the desk"></a>
  <br>
  <sub>Tap the clip for the <a href="docs/media/clicker.mp4">full-quality video</a>. The pictures are renders with dressed-up keycaps: the real pad's keys are blank. The lights are very real.</sub>
</p>

It's a three-key USB macro pad with a light under every key (a SayoDevice 1x3P, if you're shopping). Out of the box it knows exactly three tricks: cut, copy and paste. We taught it to trade.

| | Key | Personality |
|:-:|:-:|:--|
| 🟢 | <kbd>BUY</kbd><br><sub>K1</sub> | **The optimist.** Buys your size. Short? It buys back, but never past flat. |
| 🔴 | <kbd>SELL</kbd><br><sub>K2</sub> | **The skeptic.** Sells your size. Long? It sells, but never past flat. Flat? It opens a short. |
| ⚪ | <kbd>FLAT</kbd><br><sub>K3</sub> | **The adult in the room.** Cancels your working orders and closes the position at market. Glows white when you're flat, green when you're long, red when you're short. |

**One press never flips you.** Long 5 shares with a size of 10? SELL sells 5 and parks you at flat. Going short takes a second, deliberate press.

**Make it yours.** Drag a key on screen onto another and the physical keys swap too. Hover over one to give it a different job or paint it any colour you like.

## The desk

The clicker does the pressing. Click Trading does the worrying.

<p align="center">
  <img src="docs/media/trading-desk.png" width="100%" alt="Click Trading armed and long in the simulator, with a live chart, a watchlist and rolling P&amp;L">
  <br>
  <sub>Armed, long, and trying to look casual about it.</sub>
</p>

<p align="center">
  <img src="docs/media/trading-safe.png" width="49%" alt="The desk in SAFE mode, every key dim amber">
  <img src="docs/media/trading-short.png" width="49%" alt="The desk holding a short position, the FLAT key glowing red">
  <br>
  <sub><b>Left:</b> SAFE, and the keys are napping. &nbsp;&nbsp; <b>Right:</b> short, and FLAT has turned red to match.</sub>
</p>

- **P&L that rolls like an odometer**, updating with every price change.
- **A streaming candlestick chart** from 1 minute to 1 day, with your entry price and open orders drawn right on it.
- **Watchlist and search.** Press <kbd>/</kbd> and type `AAPL` or `BTC/USD`. Stocks and crypto. Yes, the simulator has DOGE.
- **Size per press** in shares or dollars, with presets on <kbd>Alt</kbd>+<kbd>1</kbd> to <kbd>5</kbd>.
- **Two venues.** The built-in **simulator** (no account, $100,000 of pretend money, a market that never closes) or **Alpaca paper** (real market data, pretend money).

## How a trade feels

<p align="center">
  <img src="docs/media/arming.gif" width="640" alt="The clicker wakes up: dim amber, then green, red and white, then the FLAT key turns green, and back again">
  <br>
  <sub>Safe → armed → long → flat → safe. The whole story, in three lights.</sub>
</p>

| The clicker | What's happening |
|:-:|:--|
| 🟠&nbsp;🟠&nbsp;🟠 | **Safe.** Click Trading opens harmless. Dim amber means the keys do nothing at all. |
| 🟢&nbsp;🔴&nbsp;⚪ | **Armed.** You click the switch on screen and it glows red. From now on a press sends an order. A paper one, but still. |
| 🟢&nbsp;🔴&nbsp;⚪<br><sub>breathing</sub> | **You press BUY.** The lights breathe while the order is working. |
| ⚪&nbsp;⚪&nbsp;⚪<br><sub>one flash</sub> | **Filled.** A white flash, a toast that says `Bought 5 AAPL @ 232.41`, and your P&L starts to roll. |
| 🟢&nbsp;🔴&nbsp;🟢 | **Long.** FLAT turns green to show which way you're leaning, and its caption keeps score: `close 5 · +$7.45`. |
| 🟢&nbsp;🔴&nbsp;⚪ | **You press FLAT.** Orders cancelled, position closed, profit (or lesson) banked: `Sold 5 AAPL @ 233.89 · +$7.40 realized`. |
| 🟠&nbsp;🟠&nbsp;🟠 | **You wander off to check the group chat.** The desk notices it lost focus and makes itself safe. |

### The desk has trust issues (on purpose)

It makes itself **SAFE** the moment:

- the window loses focus (group chat, we know),
- you go idle for 15 minutes (sandwich, we assume),
- market data drops out for 4 seconds,
- you hit the daily loss limit (the market won this round),
- you switch symbol or venue, or give a key a new job,
- an order's outcome is unknown. It never sends it twice; it asks the broker and writes down what really happened.

It also won't open a trade on a stale quote or a silly-wide spread, caps every order, and ignores key auto-repeat, so a held key is one order, not forty. While it has the pad, the keys type nothing anywhere else: a panicked BUY can't end up in your email. The limits live in **Settings → Risk limits**.

## The lights, decoded

<p align="center">
  <img src="docs/media/lights.png" width="100%" alt="Six photos of the clicker, one per state: safe amber, armed green-red-white, long, short, rejected all red, and lights out">
</p>

<details>
<summary>Prefer it as a table?</summary>

<br>

| The clicker | Means |
|:-:|:--|
| 🟠&nbsp;🟠&nbsp;🟠 <sub>dim</sub> | Safe. The keys do nothing. |
| 🟢&nbsp;🔴&nbsp;⚪ | Armed and flat: buy, sell, flatten. |
| 🟢&nbsp;🔴&nbsp;🟢 | Armed and long. |
| 🟢&nbsp;🔴&nbsp;🔴 | Armed and short. |
| <sub>breathing</sub> | An order is working. |
| ⚪&nbsp;⚪&nbsp;⚪ <sub>one flash</sub> | Filled. |
| 🔴&nbsp;🔴&nbsp;🔴 <sub>fast blink</sub> | Refused by the desk or rejected by the broker. |
| ⚫&nbsp;⚫&nbsp;⚫ | Armed, but the prices have gone stale. Hands off. |

Picked your own colours in the hover menu? Yours win while the desk is armed. The keys on screen always show exactly what the pad shows.

</details>

## After the closing bell

Close Click Trading and the clicker clocks in for its day job. **Click Widget** lives in your system tray and decides what each key does and how it lights up.

<p align="center">
  <img src="docs/media/widget.png" width="640" alt="Click Widget: choosing what a key does on the left, combos for pressing keys together on the right">
  <br>
  <sub>Keys on the left, combos on the right. Pin the panel, drag it anywhere, stretch it from any edge.</sub>
</p>

**Three keys, seven jobs.** Each key does one thing, and pressing two of them (or all three) together does four more.

<p align="center">
  <a href="docs/media/combo.mp4"><img src="docs/media/combo.gif" width="560" alt="Two fingers press SELL and FLAT together and all three keys flash violet"></a>
  <br>
  <sub>A combo: two keys, one press, one extra job.</sub>
</p>

- **Shortcuts.** Copy, paste, undo, lock the PC, snip, the emoji panel, F13–F15, or anything you record.
- **Media.** Volume, play/pause, next track, even the calculator.
- **Light tricks.** Brightness up and down, lights on and off, next light effect.
- **Developer moves.** Terminal, PowerShell or Command Prompt (admin versions included), Task Manager, Device Manager, Services, Event Viewer, environment variables, the hosts file, flush DNS, VS Code, restart Explorer, or a terminal that opens straight into Claude Code.
- **Anything else.** Run your own command, optionally as administrator, or open any program, folder or link.

Developer and Run actions come with a ▶ **Try** button, so you can test one before you give it a key.

**Paint it.** Pick each key's colour, make it Steady, Breathe or Blink, decide whether a press lights it up or makes it go dark, and dim all three with one slider.

**Play without fear.** Changes hit the pad instantly but only stick when you press **Save to pad**. Unplug it and it forgets. **Profiles** keep named setups, **Backups** snapshot the whole pad, and the first time Click Widget meets your pad it quietly backs it up, just in case.

**It travels.** Whatever you save to the pad works on any computer with nothing installed. Developer, Run and combo actions need Click Widget on that PC.

## Is this real money?

**No. Not even a little bit.**

Click Trading trades in exactly two places: **Alpaca's paper-trading service** (real prices, pretend money) and its own **built-in simulator** (pretend everything, no account needed). The paper address is hard-coded: no live mode, no secret toggle, no "advanced" setting, and a test trips if a live trading address ever sneaks into the broker code. Your Alpaca paper keys go into Windows Credential Manager, never into a file, and if you paste one that looks like a live key, it says so.

*Click Trading is a practice desk for reflexes, ideas and fun. Nothing in this repo is financial advice, and paper profits buy exactly zero coffees.*

<p align="center">
  <img src="docs/media/clicker-desk.jpg" width="440" alt="The clicker on a slate desk next to an espresso and a notebook with a hand-drawn candlestick chart">
  <br>
  <sub>Coffee not included. The candlestick doodles are on you.</sub>
</p>

## Get it running

**1. Install.** Run both installers, `Click Widget_<version>_x64-setup.exe` and `Click Trading_<version>_x64-setup.exe`. They install just for you, no admin rights needed. Until the first GitHub release lands, build them yourself (below).

**2. Plug in the clicker.** Optional, but it's the fun part.

**3. Start Click Trading.** It opens in the simulator, starts Click Widget for you, and a plugged-in clicker glows amber. Arm the desk with the switch at the top right, press <kbd>BUY</kbd> and watch the lights.

**4. Want real market data?** Settings → Broker → paste your Alpaca **paper** key ID and secret → **Save and connect**. If a trading bot already uses that paper account, give Click Trading one of its own, so the bot never meets trades it didn't place.

### Build it yourself

You'll need Windows 10 or 11, [Rust](https://rustup.rs) (the repo pins the version), [Node.js](https://nodejs.org) 22.13+, [pnpm](https://pnpm.io) 11 and the Visual Studio C++ Build Tools. WebView2 already comes with Windows 11.

```powershell
git clone https://github.com/Martysunshine/click-trading.git
cd click-trading
pnpm install
pnpm build:widget
pnpm build:trading
```

Both installers land in `target/release/bundle/nsis/`. The first build takes a while: it compiles everything and fetches its own installer tooling.

## Questions you're about to ask

<details>
<summary><b>I don't have the clicker. Can I still play?</b></summary>

<br>

Yes. The on-screen keys do exactly what the pad does, and so does your keyboard: <kbd>Alt</kbd>+<kbd>B</kbd> buys, <kbd>Alt</kbd>+<kbd>S</kbd> sells, <kbd>Alt</kbd>+<kbd>F</kbd> flattens and <kbd>Esc</kbd> makes the desk safe. The clicker is the fun part, not a requirement. (Today Click Trading is built for the SayoDevice 1x3P. Another pad would mean a new driver, not a rewrite.)

</details>

<details>
<summary><b>Can I trade crypto?</b></summary>

<br>

Yes: `BTC/USD`, `ETH/USD` and friends. Stocks trade in the pre-market, regular and after-hours sessions; crypto never sleeps, though it can't be shorted. The simulator never closes at all, so 3 a.m. on a Sunday is fair game.

</details>

<details>
<summary><b>Will it remember my terrible trades?</b></summary>

<br>

Every single one. Each press (even the refused ones), order and fill goes into a journal on your PC. **Export** writes a CSV of your orders, including what the market looked like the moment you pressed and the slippage you paid, plus a JSONL of every event. Column by column: [docs/export.md](docs/export.md).

</details>

<details>
<summary><b>Mac? Linux?</b></summary>

<br>

The apps are Windows 10 and 11 only. The clicker itself doesn't mind: whatever you saved to it works on any computer.

</details>

<details>
<summary><b>Windows says "Windows protected your PC". Is that normal?</b></summary>

<br>

Yes. The installers aren't code-signed yet, so SmartScreen (and some antivirus) takes a careful look the first time. Click **More info → Run anyway**. A freshly built app can also sit on a black window for about 20 seconds while antivirus inspects it.

</details>

## Under the hood

<details>
<summary>Rust, Tauri 2 and React. Open for the docs and the nerdy bits.</summary>

<br>

| Read | For |
|:--|:--|
| [User guide](docs/user-guide.md) | Every setting, every button, and troubleshooting |
| [Safety rules](docs/safety.md) | What the desk refuses to do, and where the code enforces it |
| [The clicker](docs/device.md) | The pad, its protocol, and the commands we made impossible to send |
| [Journal and export](docs/export.md) | Every column, explained |
| [Building and shipping](docs/release.md) | Installers and the clean-machine checklist |

```powershell
pnpm dev:trading                    # run the desk in development mode
pnpm dev:widget                     # run the widget in development mode
pnpm test                           # every test, TypeScript and Rust
```

The `clicker` tool talks to the pad directly:

```powershell
cargo run -p clicker-cli -- info                     # everything the pad reports (read-only)
cargo run -p clicker-cli -- backup -o pad.json       # full snapshot (read-only)
cargo run -p clicker-cli -- restore pad.json         # show the differences (dry run)
cargo run -p clicker-cli -- restore pad.json --apply # write it back into the pad's memory
cargo run -p clicker-cli -- watch                    # print key presses as they happen
```

```text
apps/trading/        Click Trading
apps/widget/         Click Widget
crates/clicker/      talks to the pad
crates/broker/       Alpaca paper and the simulator
crates/journal/      the trade journal and export
packages/ui/         the shared look and feel
tools/clicker-cli/   the clicker command-line tool
```

</details>

## License

<img src="docs/media/redorca-mark.svg" width="64" align="left" alt="Red Orca logo">

**© 2026 Red Orca.** Free for personal, hobby and other non-commercial use under the
[PolyForm Noncommercial License 1.0.0](LICENSE.md). Want to use it commercially? Talk to
[Red Orca](https://redorca.tech) first.

<br clear="left">

<br>

<p align="center">
  <a href="https://redorca.tech"><img src="docs/media/redorca-mark.svg" width="36" alt="Red Orca"></a>
  <br>
  <sub>Made by <a href="https://redorca.tech"><b>Red Orca</b></a> &nbsp;·&nbsp; apex predator, paper trader</sub>
</p>
