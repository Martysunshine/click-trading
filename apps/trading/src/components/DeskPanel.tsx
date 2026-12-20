import { useEffect, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import { GripHorizontal, Lock, RotateCcw, ShieldAlert, Unlock, X } from 'lucide-react';
import { Button, Chip, Keycap, KeyRow, Odometer, Segmented, cx, osWords, price, qty, sign, usd } from '@click/ui';
import { ACTION_LABEL, actionColor, api, hex, screenLights, type Action, type DeskView, type LightFrame, type SizeMode } from '../api';

const OFF = { r: 0, g: 0, b: 0 };
import s from './DeskPanel.module.css';

/** The shortcut key: Alt, or Option on a Mac. */
const ALT = osWords.modifiers.Alt;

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

const MARK_LABEL: Record<string, string> = { mid: 'live mid', last: 'last trade', broker: 'broker price' };

function PositionCard({ d }: { d: DeskView }) {
  const p = d.position;
  const q = Number(p?.qty ?? 0);
  const side = q > 0 ? 'LONG' : q < 0 ? 'SHORT' : 'FLAT';
  const pl = p?.unrealized_pl ?? null;
  const tone = sign(pl);
  const entry = Number(p?.avg_entry_price ?? 0);
  const mark = Number(p?.current_price ?? 0);
  const movePct = entry > 0 && q !== 0 ? ((mark - entry) / entry) * (q > 0 ? 1 : -1) : null;
  const realized = d.session_realized;
  const live = q !== 0 && d.position_mark === 'mid';
  return (
    <section className={cx(s.card, s.position, q > 0 && s.long, q < 0 && s.short)}>
      <header>
        <span className={s.cardLabel}>Position · {d.symbol}</span>
        <span className={s.posHeadRight}>
          {q !== 0 && (
            <span className={cx(s.liveTag, live && s.liveOn)} title={`Unrealized P&L marked at the ${MARK_LABEL[d.position_mark ?? 'broker']} on every update`}>
              <i />
              {live ? 'LIVE' : (MARK_LABEL[d.position_mark ?? 'broker'] ?? '').toUpperCase()}
            </span>
          )}
          <span className={cx(s.side, q > 0 && s.sideLong, q < 0 && s.sideShort)}>{side}</span>
        </span>
      </header>
      <div className={cx(s.pl, tone > 0 && s.gain, tone < 0 && s.loss)}>
        <Odometer text={q === 0 ? '$0.00' : usd(pl, { sign: true })} />
      </div>
      <div className={s.plSub}>
        {q === 0 ? (
          <span>No position in {d.symbol}</span>
        ) : (
          <>
            <span className={cx(movePct !== null && movePct > 0 && s.gain, movePct !== null && movePct < 0 && s.loss)}>
              {movePct === null ? '—' : `${movePct >= 0 ? '+' : '−'}${Math.abs(movePct * 100).toFixed(2)}%`}
            </span>
            <span>
              {qty(Math.abs(q).toString())} @ {price(p?.avg_entry_price)} → {price(p?.current_price)}
            </span>
          </>
        )}
      </div>
      <div className={s.posGrid}>
        <span>Value</span>
        <b>{q === 0 ? '—' : usd(p?.market_value)}</b>
        <span>Session</span>
        <b className={cx(Number(realized) > 0 && s.gain, Number(realized) < 0 && s.loss)} title="Profit and loss locked in by closing fills since the desk connected">
          {usd(realized, { sign: true })}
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

const HOVER_OPEN_MS = 650;
const HOVER_CLOSE_MS = 220;
const SWATCHES = ['#00ff46', '#ff190f', '#e6e6e6', '#0a84ff', '#ffd60a', '#bf5af2', '#ff9f0a', '#64d2ff', '#ff2d92'];
const ACTIONS: Action[] = ['buy', 'sell', 'flatten'];

type Colors = [string | null, string | null, string | null];

function Keys({ d, run }: { d: DeskView; run: Run }) {
  // The on-screen keys show exactly what the pad shows: dark while it is locked.
  const frame: LightFrame = d.pad.locked
    ? { colors: [OFF, OFF, OFF], pattern: 'off' }
    : d.pad.claimed && d.pad.lights
      ? d.pad.lights
      : screenLights(d);
  const q = Number(d.position?.qty ?? 0);
  const pl = d.position?.unrealized_pl;
  const km = d.settings.keymap;
  const colors = d.settings.key_colors;
  const [drag, setDrag] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const [menu, setMenu] = useState<number | null>(null);
  const openT = useRef<number | undefined>(undefined);
  const closeT = useRef<number | undefined>(undefined);

  useEffect(
    () => () => {
      window.clearTimeout(openT.current);
      window.clearTimeout(closeT.current);
    },
    [],
  );

  const caption = (a: Action) => {
    if (a === 'flatten') return q === 0 ? 'flat' : `close ${qty(Math.abs(q).toString())} · ${usd(pl, { sign: true })}`;
    if (a === 'buy' && q < 0) return `cover ${sizeCaption(d)}`;
    if (a === 'sell' && q > 0) return `reduce ${sizeCaption(d)}`;
    return sizeCaption(d);
  };

  const save = (next: [Action, Action, Action], nextColors: Colors, ok?: string) => run(() => api.setKeys(next, nextColors), ok);

  const swap = (a: number, b: number) => {
    if (a === b || Number.isNaN(a)) return;
    const next = [...km] as [Action, Action, Action];
    const nextColors = [...colors] as Colors;
    [next[a], next[b]] = [next[b]!, next[a]!];
    [nextColors[a], nextColors[b]] = [nextColors[b]!, nextColors[a]!];
    void save(next, nextColors, `Key ${a + 1} is now ${ACTION_LABEL[next[a]!]}, key ${b + 1} is now ${ACTION_LABEL[next[b]!]}`);
  };

  const hoverIn = (i: number) => {
    window.clearTimeout(closeT.current);
    if (drag !== null) return;
    if (menu !== null) {
      setMenu(i); // already open: follow the pointer
      return;
    }
    window.clearTimeout(openT.current);
    openT.current = window.setTimeout(() => setMenu(i), HOVER_OPEN_MS);
  };
  const hoverOut = () => {
    window.clearTimeout(openT.current);
    closeT.current = window.setTimeout(() => setMenu(null), HOVER_CLOSE_MS);
  };
  const keepOpen = () => window.clearTimeout(closeT.current);

  return (
    <section className={s.keys}>
      <div className={s.keyStage} onMouseLeave={hoverOut}>
        <KeyRow>
          {km.map((a, i) => (
            <div
              key={i}
              className={cx(s.slot, drag === i && s.dragging, drag !== null && drag !== i && over === i && s.dropTarget)}
              draggable
              onDragStart={(e) => {
                window.clearTimeout(openT.current);
                setMenu(null);
                setDrag(i);
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('text/plain', String(i));
              }}
              onDragOver={(e) => {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'move';
                if (over !== i) setOver(i);
              }}
              onDragLeave={() => setOver((o) => (o === i ? null : o))}
              onDrop={(e) => {
                e.preventDefault();
                swap(Number(e.dataTransfer.getData('text/plain')), i);
                setDrag(null);
                setOver(null);
              }}
              onDragEnd={() => {
                setDrag(null);
                setOver(null);
              }}
              onMouseEnter={() => hoverIn(i)}
            >
              <Keycap
                size="lg"
                label={ACTION_LABEL[a]}
                caption={caption(a)}
                color={hex(frame.colors[i]!)}
                pattern={frame.pattern}
                pressed={d.pad.pressed[i]}
                selected={menu === i}
                dimmed={!d.armed}
                onClick={() => {
                  window.clearTimeout(openT.current);
                  setMenu(null);
                  void run(() => api.act(a, 'click'));
                }}
                title={`Key ${i + 1}: ${ACTION_LABEL[a]} · drag to swap, hover to change`}
              />
              <span className={s.grip} aria-hidden>
                <GripHorizontal size={12} />
              </span>
            </div>
          ))}
        </KeyRow>
        <AnimatePresence>
          {menu !== null && (
            <KeyMenu
              key="menu"
              index={menu}
              action={km[menu]!}
              color={colors[menu] ?? null}
              positionQty={q}
              armed={d.armed}
              onEnter={keepOpen}
              onLeave={hoverOut}
              onAction={(act) => {
                if (act === km[menu]) return;
                const next = [...km] as [Action, Action, Action];
                next[menu] = act;
                void save(next, colors, `Key ${menu + 1} now ${ACTION_LABEL[act]}`);
              }}
              onColor={(c) => {
                const nextColors = [...colors] as Colors;
                nextColors[menu] = c;
                void save(km, nextColors);
              }}
            />
          )}
        </AnimatePresence>
      </div>
      <p className={s.hint}>
        <kbd>{ALT}</kbd>+<kbd>B</kbd> buy · <kbd>{ALT}</kbd>+<kbd>S</kbd> sell · <kbd>{ALT}</kbd>+<kbd>F</kbd> flat · <kbd>Esc</kbd> safe
        {d.pad.locked ? ' · pad locked (press all three keys twice)' : d.pad.claimed ? ' · pad live' : ''}
      </p>
    </section>
  );
}

function KeyMenu(props: {
  index: number;
  action: Action;
  color: string | null;
  positionQty: number;
  armed: boolean;
  onEnter: () => void;
  onLeave: () => void;
  onAction: (a: Action) => void;
  onColor: (c: string | null) => void;
}) {
  const { index, action, color, positionQty } = props;
  const current = color ?? hex(actionColor(action, positionQty));
  return (
    <motion.div
      className={s.menu}
      style={{ '--arrow': `${(index + 0.5) * 33.333}%` } as React.CSSProperties}
      initial={{ opacity: 0, y: -6, scale: 0.98 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{ opacity: 0, y: -4, scale: 0.98 }}
      transition={{ type: 'spring', stiffness: 520, damping: 34 }}
      onMouseEnter={props.onEnter}
      onMouseLeave={props.onLeave}
      role="dialog"
      aria-label={`Key ${index + 1} settings`}
    >
      <header>
        <b>Key {index + 1}</b>
        <span>the {['left', 'middle', 'right'][index]} key on the pad</span>
      </header>
      <div className={s.menuRow}>
        <span className={s.menuLabel}>Does</span>
        <div className={s.menuActions}>
          {ACTIONS.map((a) => (
            <button key={a} className={cx(s.menuAction, a === action && s.menuActionOn, s[`ma_${a}`])} onClick={() => props.onAction(a)}>
              {ACTION_LABEL[a]}
            </button>
          ))}
        </div>
      </div>
      <div className={s.menuRow}>
        <span className={s.menuLabel}>Colour</span>
        <div className={s.menuSwatches}>
          {SWATCHES.map((c) => (
            <button
              key={c}
              className={cx(s.menuSwatch, current.toLowerCase() === c && s.menuSwatchOn)}
              style={{ background: c, color: c }}
              aria-label={`Colour ${c}`}
              onClick={() => props.onColor(c)}
            />
          ))}
          <label className={s.menuCustom} title="Any colour">
            <input type="color" value={current} onChange={(e) => props.onColor(e.target.value)} />
          </label>
          {color && (
            <button className={s.menuReset} onClick={() => props.onColor(null)} title="Back to the action's colour">
              <RotateCcw size={12} />
            </button>
          )}
        </div>
      </div>
      <p className={s.menuNote}>
        Drag keys to swap them. {props.armed ? 'Changing what a key does makes the desk safe.' : 'The pad lights this colour while armed.'}
      </p>
    </motion.div>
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
          <Chip key={p} active={size.value === p} onClick={() => void set(size.mode, p)} title={`${ALT}+${i + 1}`}>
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
        {touch > 0 && size.mode === 'units'
          ? `≈ ${usd(est.toFixed(2))} at the ask`
          : size.mode === 'notional' && touch > 0
            ? `≈ ${(est / touch).toFixed(crypto ? 6 : 0)} ${crypto ? 'units' : 'shares'}`
            : ' '}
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
