import { useEffect, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import { Settings as Gear } from 'lucide-react';
import { Delta, Pill, Segmented, cx, price, qty, usd } from '@click/ui';
import { hex, type DeskView, type Flash, type Timeframe } from '../api';
import s from './Chrome.module.css';

export function TopBar({ d, onSettings }: { d: DeskView; onSettings: () => void }) {
  const now = useNow(1000);
  const ny = new Intl.DateTimeFormat('en-US', { hour: '2-digit', minute: '2-digit', hour12: false, timeZone: 'America/New_York' }).format(now);
  const market = d.clock?.is_open ? 'open' : d.extended_hours ? 'extended' : 'closed';
  const lights = d.pad.lights;
  return (
    <header className={s.top} data-tauri-drag-region>
      <div className={s.brand}>
        <span className={s.logo} aria-hidden>
          {[0, 1, 2].map((i) => (
            <i key={i} style={{ '--c': lights && d.pad.claimed && !d.pad.locked ? hex(lights.colors[i]!) : 'var(--ink-3)' } as React.CSSProperties} />
          ))}
        </span>
        <h1>Click Trading</h1>
      </div>

      <div className={s.venue}>
        {d.venue.simulated ? (
          <span className={cx(s.badge, s.sim)} title="Prices and fills are simulated. Add Alpaca paper keys in Settings.">SIMULATED</span>
        ) : (
          <span className={cx(s.badge, s.paper)} title="Alpaca paper account: real market data, simulated fills, no real money">
            PAPER · ALPACA
          </span>
        )}
        <Pill tone={d.venue.connecting ? 'warn' : d.venue.market_up ? 'good' : 'alert'} live={d.venue.market_up}>
          {d.venue.connecting ? 'Connecting' : d.venue.market_up ? 'Live data' : 'No data'}
        </Pill>
        <span className={s.market} title="US equities session (crypto trades around the clock)">
          <i className={cx(s.mdot, s[market])} />
          {d.venue.simulated ? 'Simulated session' : `US ${market === 'open' ? 'open' : market === 'extended' ? 'extended hours' : 'closed'}`} · {ny} ET
        </span>
      </div>

      <div className={s.money}>
        <div className={s.stat}>
          <span>Equity</span>
          <b title="Marked to live prices">{usd(d.equity_live ?? d.account?.equity)}</b>
        </div>
        <div className={s.stat}>
          <span>Today</span>
          <Delta value={d.day_pnl} pill />
        </div>
        <div className={s.stat}>
          <span>Buying power</span>
          <b>{usd(d.account?.buying_power)}</b>
        </div>
      </div>

      <div className={s.right}>
        <PadChip d={d} />
        <button className={s.iconBtn} onClick={onSettings} aria-label="Settings" title="Settings">
          <Gear size={17} />
        </button>
      </div>
    </header>
  );
}

function PadChip({ d }: { d: DeskView }) {
  const { pad } = d;
  const locked = pad.widget && !!pad.device && pad.locked;
  const text = !pad.widget ? 'Widget off' : !pad.device ? 'No pad' : locked ? 'Pad locked' : pad.claimed ? 'Pad live' : 'Pad idle';
  const tone = locked ? 'idle' : pad.claimed ? 'good' : pad.widget && pad.device ? 'warn' : 'idle';
  const title = locked
    ? 'The clicker is locked: its keys do nothing. Press all three keys together twice to unlock it.'
    : pad.device
      ? `${pad.device.name} · firmware ${pad.device.firmware}`
      : 'Start Click Widget and plug in the clicker';
  return (
    <span className={s.padChip} title={title}>
      <Pill tone={tone}>{text}</Pill>
    </span>
  );
}

export function SymbolHeader({ d, timeframe, setTimeframe }: { d: DeskView; timeframe: Timeframe; setTimeframe: (t: Timeframe) => void }) {
  const q = d.quote;
  const last = d.last_trade?.price ?? (q ? ((Number(q.bid) + Number(q.ask)) / 2).toString() : null);
  const item = d.watchlist.find((w) => w.symbol === d.symbol);
  const spread = q ? Number(q.ask) - Number(q.bid) : null;
  const spreadBps = q && spread !== null ? (spread / ((Number(q.ask) + Number(q.bid)) / 2)) * 10000 : null;
  const age = d.quote_age_ms ?? null;
  return (
    <div className={s.symHead}>
      <div className={s.symLeft}>
        <div className={s.symTitle}>
          <h2>{d.symbol}</h2>
          {d.asset && <span className={s.chip}>{d.asset.class === 'crypto' ? 'CRYPTO' : d.asset.exchange}</span>}
          {d.asset && d.asset.class === 'us_equity' && !d.asset.shortable && <span className={s.chip}>NO SHORT</span>}
        </div>
        <p>{d.asset?.name ?? 'Loading…'}</p>
      </div>
      <div className={s.lastBlock}>
        <motion.span key={last ?? ''} className={s.last} initial={{ opacity: 0.6 }} animate={{ opacity: 1 }} transition={{ duration: 0.25 }}>
          {price(last)}
        </motion.span>
        {item?.change !== null && item?.change !== undefined && <Delta value={item.change.toString()} kind="pct" pill />}
      </div>
      <div className={s.book}>
        <div className={s.side}>
          <span>Bid</span>
          <b className={s.bid}>{price(q?.bid)}</b>
          <small>{q ? qty(q.bid_size) : ''}</small>
        </div>
        <div className={s.side}>
          <span>Ask</span>
          <b className={s.ask}>{price(q?.ask)}</b>
          <small>{q ? qty(q.ask_size) : ''}</small>
        </div>
        <div className={s.side}>
          <span>Spread</span>
          <b>{spreadBps === null ? '—' : `${spreadBps.toFixed(1)} bps`}</b>
          <small className={cx(age !== null && age > d.settings.risk.stale_quote_ms && s.staleText)}>
            {age === null ? 'no quote' : age < 1000 ? 'live' : `${(age / 1000).toFixed(0)} s ago`}
          </small>
        </div>
      </div>
      <Segmented<Timeframe>
        size="sm"
        label="Timeframe"
        value={timeframe}
        onChange={setTimeframe}
        options={[
          { value: '1Min', label: '1m' },
          { value: '5Min', label: '5m' },
          { value: '15Min', label: '15m' },
          { value: '1Hour', label: '1h' },
          { value: '1Day', label: '1D' },
        ]}
      />
    </div>
  );
}

export function Toasts({ items }: { items: (Flash & { id: number })[] }) {
  return (
    <div className={s.toasts} aria-live="polite">
      <AnimatePresence initial={false}>
        {items.map((t) => (
          <motion.div
            key={t.id}
            layout
            className={cx(s.toast, s[`t_${t.kind}`])}
            initial={{ opacity: 0, y: 16, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, x: 40 }}
            transition={{ type: 'spring', stiffness: 500, damping: 36 }}
          >
            {t.text}
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}

export function useNow(ms: number) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = setInterval(() => setNow(new Date()), ms);
    return () => clearInterval(t);
  }, [ms]);
  return now;
}
