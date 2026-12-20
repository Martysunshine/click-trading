# Journal and export format

The journal is a SQLite database, `journal.db` (`crates/journal`), in Click Trading's data folder:
`%APPDATA%\click-trading` on Windows, `~/Library/Application Support/click-trading` on macOS and
`~/.config/click-trading` on Linux. `events` and `fills` are append-only; `orders` is one row per
order, updated as the broker reports progress. All money and quantities are decimal strings.

**Export** (bottom panel or Settings → Data) writes the two files below to the `exports` folder
next to the journal.

## orders-YYYYMMDD-HHMMSS.csv

One row per order, oldest first.

| Column | Meaning |
| --- | --- |
| `created_at` | When the press was turned into an order (UTC, ISO 8601) |
| `session_id` | App session (one per venue connection) |
| `venue` | `simulator` or `alpaca-paper` |
| `client_order_id` | Our idempotency key |
| `broker_order_id` | The broker's id |
| `symbol` | `AAPL`, `BTC/USD` |
| `action` | `buy`, `sell`, `flatten` |
| `side` | `buy` or `sell` |
| `qty` | Units ordered |
| `order_type`, `limit_price` | `market` / `limit` and its price |
| `trigger` | `pad`, `click` or `hotkey` |
| `bid_at_click`, `ask_at_click`, `last_at_click` | The market at the moment of the press |
| `position_before` | Signed position before the order |
| `status` | `filled`, `partially_filled`, `canceled`, `rejected`, `unknown`, `not_placed`, ... |
| `filled_qty`, `avg_fill_price` | Fill summary |
| `error` | Broker message for rejections |
| `slippage_per_unit` | Buys: fill − ask at click. Sells: bid at click − fill. Positive = paid more than the touch. |

## events-YYYYMMDD-HHMMSS.jsonl

One JSON object per line: `ts`, `session_id`, `kind`, `symbol`, `data`. Kinds include
`session_start`, `arm`, `disarm` (with reason), `press` and `press_refused` (action, trigger,
detail), `order_intent`, `order_update`, `session_end`.

## Reading it

With DuckDB, for example:

```sql
SELECT symbol, action, count(*) AS orders, avg(slippage_per_unit) AS avg_slip
FROM read_csv_auto('orders-*.csv')
WHERE status = 'filled'
GROUP BY ALL;

SELECT kind, count(*) FROM read_json_auto('events-*.jsonl') GROUP BY kind;
```
