# Relationship with trading-stockbot

Click Trading is a separate product. It only **reads** from the stockbot; it never writes to it,
never uses its keys, and never trades its account.

## Why separate

- The stockbot treats any order it did not place as a reconciliation failure and pauses itself
  (its ADR-0032). Manual trading on the same Alpaca paper account would stop the bot.
- The stockbot's console is read-only by a tested contract (its `docs/observability.md` and
  `ui/tests/server.test.ts`); adding an order ticket there would need a new owner ADR.
- The stockbot is long-only (`configs/policy/base.yaml`); click trading needs shorts.
- The laptop copy of the stockbot is a frozen backup since its ADR-0053 (the project runs on the
  mini PC), with pushing disabled on purpose.

So: **use a second Alpaca paper account for Click Trading**, with its own keys.

## What is reused

| From the stockbot (commit `3a421b3`) | Into |
| --- | --- |
| `ui/src/design/tokens.css` | `packages/ui/src/tokens.css` (dark-first variant) |
| `ui/src/design/primitives.tsx` (+ CSS) | `packages/ui/src/primitives.tsx` (Card, Stat, Delta, Odometer, Pill, Chip, Segmented) |
| `ui/src/design/format.ts` | `packages/ui/src/format.ts` |
| `ui/src/charts/chartTheme.ts` | `apps/trading/src/chartTheme.ts` |
| `configs/market/watchlists.yaml` | read at runtime by Settings → Data → Import (stocks and crypto; CFDs skipped) |

## A "Click Trading" page in the stockbot console (not done here)

Allowed by the stockbot's rules only as a **view**: for example a page listing Click Trading's
exported journal. It belongs on the mini PC where the stockbot now lives, and would need the
console's read-only tests to keep passing. Steps, if wanted later:

1. Point the console at `%APPDATA%\click-trading\exports\` (read-only).
2. Add `ui/src/features/clicktrading/ClickTrading.tsx`, a route in `ui/src/app/App.tsx`, a `NAV`
   entry in `ui/src/app/Shell.tsx`, and the page list in `CommandPalette.tsx`.
3. Serve the CSV through a GET route in `ui/server/index.ts`; no broker client, no writes.
