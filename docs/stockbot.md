# Click Trading and trading-stockbot

Click Trading is the hands-on half of a trading initiative led by Red Orca. The other half,
**trading-stockbot**, is an automated, research-driven paper-trading system written in Python. It
is private for now and will join the initiative alongside Click Trading over time.

The two are separate products that share some foundations. This page lists what they share and
what they deliberately keep apart.

## What they share

- **The design system.** Click Trading's interface is built on the design system of the
  stockbot's monitoring console: the design tokens (`packages/ui/src/tokens.css`, in a dark-first
  variant), the UI primitives (`packages/ui/src/primitives.tsx`: Card, Stat, Delta, Odometer,
  Pill, Chip and Segmented), number formatting (`packages/ui/src/format.ts`) and the chart theme
  (`apps/trading/src/chartTheme.ts`).
- **The watchlist.** Click Trading can import the stockbot's watchlist from a local
  trading-stockbot checkout: in **Settings → Data**, enter the checkout's folder under **Import
  watchlist from trading-stockbot** and choose **Import**. The import only reads. Stocks come over
  as they are, crypto pairs become `<SYMBOL>/USD`, and instruments Alpaca cannot trade are
  skipped.

## What they keep apart

- **Separate Alpaca paper accounts.** The stockbot treats any order it did not place as a fault and
  pauses itself, so manual orders on its account would stop it. Give Click Trading its own Alpaca
  paper account, with its own keys.
- **Separate credentials.** Click Trading keeps its keys under its own `click-trading` entries in
  the system's credential store and never reads the stockbot's;
  `keys::tests::never_shares_the_stockbot_entry` checks this.
- **One-way data.** Click Trading reads the watchlist and nothing else. It never writes to the
  stockbot's folder, never uses its keys and never trades its account.

## Next steps

The [roadmap](../README.md#roadmap) lists what comes next for the initiative: one journal format
for automated and manual trades, ready for research, and shared instruments, watchlists and risk
limits across both systems.
