import { useState } from 'react';
import { Download } from 'lucide-react';
import { Button, Segmented, cx, price, qty, usd } from '@click/ui';
import { api, type DeskView } from '../api';
import s from './Activity.module.css';

type Run = (f: () => Promise<unknown>, ok?: string) => Promise<void>;
type Tab = 'activity' | 'positions';

const time = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false });

export function Activity({ d, run }: { d: DeskView; run: Run }) {
  const [tab, setTab] = useState<Tab>('activity');
  return (
    <section className={s.wrap}>
      <header className={s.head}>
        <Segmented<Tab>
          size="sm"
          label="Bottom panel"
          value={tab}
          onChange={setTab}
          options={[
            { value: 'activity', label: `Activity${d.recent.length ? ` · ${d.recent.length}` : ''}` },
            { value: 'positions', label: `Positions${d.positions.length ? ` · ${d.positions.length}` : ''}` },
          ]}
        />
        <Button
          size="sm"
          variant="ghost"
          onClick={() =>
            void run(async () => {
              const r = await api.exportJournal();
              await api.openFolder(r.folder);
            }, 'Journal exported (CSV + JSONL)')
          }
        >
          <Download size={13} /> Export
        </Button>
      </header>
      <div className={s.body}>
        {tab === 'activity' ? <Tape d={d} /> : <Positions d={d} run={run} />}
      </div>
    </section>
  );
}

function Tape({ d }: { d: DeskView }) {
  if (d.recent.length === 0) return <p className={s.empty}>No orders yet this session. Arm the desk and press a key.</p>;
  return (
    <table className={s.table}>
      <thead>
        <tr>
          <th>Time</th>
          <th>Symbol</th>
          <th>Action</th>
          <th className={s.r}>Qty</th>
          <th className={s.r}>Fill</th>
          <th className={s.r}>Touch</th>
          <th>Via</th>
          <th>Status</th>
        </tr>
      </thead>
      <tbody>
        {d.recent.map((o) => {
          const touch = o.side === 'buy' ? o.ask : o.bid;
          return (
            <tr key={o.client_order_id} title={o.error ?? o.client_order_id}>
              <td className={s.mono}>{time.format(new Date(o.created_at))}</td>
              <td>
                <b>{o.symbol}</b>
              </td>
              <td>
                <span className={cx(s.act, o.side === 'buy' ? s.buy : s.sell)}>{o.action === 'flatten' ? 'FLAT' : o.side.toUpperCase()}</span>
              </td>
              <td className={s.r}>
                {Number(o.filled_qty) > 0 && o.filled_qty !== o.qty ? `${qty(o.filled_qty)}/` : ''}
                {qty(o.qty)}
              </td>
              <td className={s.r}>{price(o.avg_price)}</td>
              <td className={cx(s.r, s.dim)}>{price(touch)}</td>
              <td className={s.dim}>{o.trigger}</td>
              <td>
                <span className={cx(s.status, s[`st_${o.status}`])}>{o.status.replace('_', ' ')}</span>
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function Positions({ d, run }: { d: DeskView; run: Run }) {
  if (d.positions.length === 0) return <p className={s.empty}>Flat everywhere.</p>;
  return (
    <table className={s.table}>
      <thead>
        <tr>
          <th>Symbol</th>
          <th>Side</th>
          <th className={s.r}>Qty</th>
          <th className={s.r}>Entry</th>
          <th className={s.r}>Last</th>
          <th className={s.r}>Value</th>
          <th className={s.r}>P&amp;L</th>
          <th />
        </tr>
      </thead>
      <tbody>
        {d.positions.map((p) => {
          const q = Number(p.qty);
          const pl = Number(p.unrealized_pl);
          return (
            <tr key={p.symbol}>
              <td>
                <button className={s.link} onClick={() => void run(() => api.select(p.symbol))}>
                  {p.symbol}
                </button>
              </td>
              <td>
                <span className={cx(s.act, q > 0 ? s.buy : s.sell)}>{q > 0 ? 'LONG' : 'SHORT'}</span>
              </td>
              <td className={s.r}>{qty(Math.abs(q).toString())}</td>
              <td className={s.r}>{price(p.avg_entry_price)}</td>
              <td className={s.r}>{price(p.current_price)}</td>
              <td className={s.r}>{usd(p.market_value)}</td>
              <td className={cx(s.r, pl > 0 && s.gain, pl < 0 && s.loss)}>{usd(p.unrealized_pl, { sign: true })}</td>
              <td className={s.r}>
                {p.symbol !== d.symbol && (
                  <Button size="sm" variant="ghost" onClick={() => void run(() => api.select(p.symbol))}>
                    Open
                  </Button>
                )}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
