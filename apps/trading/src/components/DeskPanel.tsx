import { useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import { Lock, ShieldAlert, Unlock, X } from 'lucide-react';
import { Button, Chip, Keycap, KeyRow, Odometer, Segmented, cx, price, qty, sign, usd } from '@click/ui';
import { ACTION_LABEL, api, hex, screenLights, type Action, type DeskView, type SizeMode } from '../api';
import s from './DeskPanel.module.css';

type Run = (f: () => Promise<unknown>, ok?: string) => Promise<void>;

export function DeskPanel({ d, run }: { d: DeskView; run: Run }) {
  return (
    <aside className={s.panel}>
      <ArmSwitch d={d} run={run} />
      <PositionCard d={d} />
      <Keys d={d} run={run} />
      <SizePicker d={d} run={run} />
      <OpenOrders d={d} run={run} />
    </aside>
  );
}

function ArmSwitch({ d, run }: { d: DeskView; run: Run }) {
  const armed = d.armed;
  const blocked = d.unknown.length > 0;
  return (
    <button
      className={cx(s.arm, armed && s.armed)}
      onClick={() => void run(armed ? api.disarm : api.arm)}
      aria-pressed={armed}
      title={armed ? 'Click or press Esc to make the desk safe' : 'Arm the desk: the keys will send orders'}
    >
      <span className={s.armIcon}>{blocked ? <ShieldAlert size={22} /> : armed ? <Unlock size={22} /> : <Lock size={22} />}</span>
      <span className={s.armText}>
        <b>{armed ? 'ARMED' : 'SAFE'}</b>
        <small>{armed ? 'Keys send orders · Esc to make safe' : (d.safe_reason ?? 'Click to arm')}</small>
      </span>
      <span className={cx(s.armTrack, armed && s.armTrackOn)}>
        <motion.i layout transition={{ type: 'spring', stiffness: 700, damping: 40 }} />
      </span>
    </button>
  );
}

function PositionCard({ d }: { d: DeskView }) {
  const p = d.position;
  const q = Number(p?.qty ?? 0);
  const side = q > 0 ? 'LONG' : q < 0 ? 'SHORT' : 'FLAT';
  const pl = p?.unrealized_pl ?? null;
  const tone = sign(pl);
  const entry = Number(p?.avg_entry_price ?? 0);
  const cur = Number(p?.current_price ?? 0);
  const movePct = entry > 0 && q !== 0 ? ((cur - entry) / entry) * (q > 0 ? 1 : -1) : null;
  return (
    <section className={cx(s.card, s.position, q > 0 && s.long, q < 0 && s.short)}>
      <header>
        <span className={s.cardLabel}>Position · {d.symbol}</span>
        <span className={cx(s.side, q > 0 && s.sideLong, q < 0 && s.sideShort)}>{side}</span>
      </header>
      <div className={cx(s.pl, tone > 0 && s.gain, tone < 0 && s.loss)}>
        <Odometer text={q === 0 ? '$0.00' : usd(pl, { sign: true })} />
      </div>
      <div className={s.posGrid}>
        <span>Qty</span>
        <b>{q === 0 ? '—' : qty(Math.abs(q).toString())}</b>
        <span>Entry</span>
        <b>{q === 0 ? '—' : price(p?.avg_entry_price)}</b>
        <span>Value</span>
        <b>{q === 0 ? '—' : usd(p?.market_value)}</b>
        <span>Move</span>
        <b className={cx(movePct !== null && movePct > 0 && s.gain, movePct !== null && movePct < 0 && s.loss)}>
          {movePct === null ? '—' : `${movePct >= 0 ? '+' : '−'}${Math.abs(movePct * 100).toFixed(2)}%`}
        </b>
      </div>
    </section>
  );
}

function sizeCaption(d: DeskView): string {
  const v = d.settings.size.value;
  if (d.settings.size.mode === 'notional') return `$${Number(v).toLocaleString('en-US')}`;
  return `${v} ${d.asset?.class === 'crypto' ? 'units' : 'sh'}`;
}

function Keys({ d, run }: { d: DeskView; run: Run }) {
  const frame = d.pad.claimed && d.pad.lights ? d.pad.lights : screenLights(d);
  const q = Number(d.position?.qty ?? 0);
  const caption = (a: Action) => {
    if (a === 'flatten') return q === 0 ? 'flat' : `close ${qty(Math.abs(q).toString())}`;
    if (a === 'buy' && q < 0) return `cover ${sizeCaption(d)}`;
    if (a === 'sell' && q > 0) return `reduce ${sizeCaption(d)}`;
    return sizeCaption(d);
  };
  return (
    <section className={s.keys}>
      <KeyRow>
        {d.settings.keymap.map((a, i) => (
          <Keycap
            key={i}
            size="lg"
            label={ACTION_LABEL[a]}
            caption={caption(a)}
            color={hex(frame.colors[i]!)}
            pattern={frame.pattern}
            pressed={d.pad.pressed[i]}
            disabled={!d.armed}
            onClick={() => void run(() => api.act(a, 'click'))}
            title={`${ACTION_LABEL[a]} (${['Alt+B', 'Alt+S', 'Alt+F'][['buy', 'sell', 'flatten'].indexOf(a)]})`}
          />
        ))}
      </KeyRow>
      <p className={s.hint}>
        <kbd>Alt</kbd>+<kbd>B</kbd> buy · <kbd>Alt</kbd>+<kbd>S</kbd> sell · <kbd>Alt</kbd>+<kbd>F</kbd> flat · <kbd>Esc</kbd> safe
        {d.pad.claimed ? ' · pad live' : ''}
      </p>
    </section>
  );
}

function SizePicker({ d, run }: { d: DeskView; run: Run }) {
  const { size } = d.settings;
  const [custom, setCustom] = useState('');
  const presets = size.mode === 'units' ? d.settings.unit_presets : d.settings.notional_presets;
  const crypto = d.asset?.class === 'crypto';
  const set = (mode: SizeMode, value: string) => run(() => api.setSize({ mode, value }));
  const touch = Number(d.quote?.ask ?? 0);
  const est = size.mode === 'units' ? Number(size.value) * touch : Number(size.value);
  return (
    <section className={s.card}>
      <header>
        <span className={s.cardLabel}>Size per press</span>
        <Segmented<SizeMode>
          size="sm"
          label="Size mode"
          value={size.mode}
          onChange={(m) => void set(m, (m === 'units' ? d.settings.unit_presets : d.settings.notional_presets)[0] ?? '1')}
          options={[
            { value: 'units', label: crypto ? 'Units' : 'Shares' },
            { value: 'notional', label: 'USD' },
          ]}
        />
      </header>
      <div className={s.presets}>
        {presets.map((p, i) => (
          <Chip key={p} active={size.value === p} onClick={() => void set(size.mode, p)} title={`Alt+${i + 1}`}>
            {size.mode === 'notional' ? `$${Number(p).toLocaleString('en-US')}` : p}
          </Chip>
        ))}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (custom.trim()) void set(size.mode, custom.trim()).then(() => setCustom(''));
          }}
        >
          <input className={cx('input', s.customInput)} inputMode="decimal" placeholder="Custom" value={custom} onChange={(e) => setCustom(e.target.value)} />
        </form>
      </div>
      <p className={s.sizeNote}>
        {touch > 0 && size.mode === 'units' ? `≈ ${usd(est.toFixed(2))} at the ask` : size.mode === 'notional' && touch > 0 ? `≈ ${(est / touch).toFixed(crypto ? 6 : 0)} ${crypto ? 'units' : 'shares'}` : ' '}
        {' · '}max {usd(d.settings.risk.max_order_notional)} per order
      </p>
    </section>
  );
}

function OpenOrders({ d, run }: { d: DeskView; run: Run }) {
  const list = d.open_orders;
  return (
    <section className={cx(s.card, s.orders)}>
      <header>
        <span className={s.cardLabel}>Working orders</span>
        {list.length > 0 && (
          <Button size="sm" variant="danger" onClick={() => void run(api.cancelAll, 'Cancelling all orders')}>
            Cancel all
          </Button>
        )}
      </header>
      {list.length === 0 && <p className={s.none}>None</p>}
      <ul>
        <AnimatePresence initial={false}>
          {list.map((o) => (
            <motion.li key={o.id} initial={{ opacity: 0, x: 8 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -8 }}>
              <span className={cx(s.sidePill, o.side === 'buy' ? s.sideBuy : s.sideSell)}>{o.side.toUpperCase()}</span>
              <span className={s.orderMain}>
                <b>
                  {qty(o.qty)} {o.symbol}
                </b>
                <small>
                  {o.order_type === 'limit' ? `LMT ${price(o.limit_price)}` : 'MKT'} · {o.status.replace('_', ' ')}
                  {Number(o.filled_qty) > 0 ? ` · ${qty(o.filled_qty)} filled` : ''}
                </small>
              </span>
              <button className={s.x} onClick={() => void run(() => api.cancelOrder(o.id))} aria-label="Cancel order">
                <X size={14} />
              </button>
            </motion.li>
          ))}
        </AnimatePresence>
      </ul>
    </section>
  );
}
