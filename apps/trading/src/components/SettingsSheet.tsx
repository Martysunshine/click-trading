import { useEffect, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import { KeyRound, ShieldCheck, X } from 'lucide-react';
import { Button, Field, Segmented, cx, osWords } from '@click/ui';
import { ACTION_LABEL, api, type Action, type DeskView, type RiskConfig } from '../api';
import s from './SettingsSheet.module.css';

type Run = (f: () => Promise<unknown>, ok?: string) => Promise<void>;

export function SettingsSheet({ open, onClose, d, run }: { open: boolean; onClose: () => void; d: DeskView; run: Run }) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  return (
    <AnimatePresence>
      {open && (
        <>
          <motion.div className={s.scrim} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} onClick={onClose} />
          <motion.aside
            className={s.sheet}
            role="dialog"
            aria-modal="true"
            initial={{ x: 40, opacity: 0 }}
            animate={{ x: 0, opacity: 1 }}
            exit={{ x: 40, opacity: 0 }}
            transition={{ type: 'spring', stiffness: 420, damping: 36 }}
          >
            <header className={s.head}>
              <h2>Settings</h2>
              <button className={s.close} onClick={onClose} aria-label="Close">
                <X size={16} />
              </button>
            </header>
            <div className={s.body}>
              <BrokerSection d={d} run={run} />
              <RiskSection d={d} run={run} />
              <PadSection d={d} run={run} />
              <DataSection d={d} run={run} />
            </div>
          </motion.aside>
        </>
      )}
    </AnimatePresence>
  );
}

function BrokerSection({ d, run }: { d: DeskView; run: Run }) {
  const [keyId, setKeyId] = useState('');
  const [secret, setSecret] = useState('');
  const [warn, setWarn] = useState(false);
  return (
    <section className={s.section}>
      <h3>Broker</h3>
      <p className={s.note}>
        Click Trading trades <b>Alpaca's paper account only</b>: real market data, simulated fills, no money. Use a paper account that the
        trading-stockbot does <b>not</b> use: that bot pauses itself when it finds orders it did not place.
      </p>
      <Segmented<'simulator' | 'alpaca'>
        label="Venue"
        value={d.venue.kind}
        onChange={(v) => void run(() => api.useVenue(v))}
        options={[
          { value: 'simulator', label: 'Simulator' },
          { value: 'alpaca', label: 'Alpaca paper' },
        ]}
      />
      <div className={s.status}>
        {d.venue.has_keys ? <ShieldCheck size={15} /> : <KeyRound size={15} />}
        <span>{d.venue.has_keys ? `Paper keys saved in ${osWords.secretStore}` : 'No paper keys saved yet'}</span>
        {d.venue.has_keys && (
          <Button size="sm" variant="ghost" onClick={() => void run(api.clearCredentials, 'Keys removed')}>
            Remove
          </Button>
        )}
      </div>
      <form
        className={s.keys}
        onSubmit={(e) => {
          e.preventDefault();
          void run(async () => {
            const r = await api.setCredentials(keyId, secret);
            setWarn(r.live_key_warning);
            setKeyId('');
            setSecret('');
          }, 'Keys saved; connecting to Alpaca paper');
        }}
      >
        <Field label="API key ID">
          <input className="input" autoComplete="off" spellCheck={false} value={keyId} onChange={(e) => setKeyId(e.target.value)} placeholder="PK…" />
        </Field>
        <Field label="Secret key" hint="Stored in the OS credential store, never in a file.">
          <input className="input" type="password" autoComplete="off" value={secret} onChange={(e) => setSecret(e.target.value)} />
        </Field>
        <Button variant="primary" type="submit" disabled={!keyId.trim() || !secret.trim()}>
          Save and connect
        </Button>
        {warn && <p className={s.warn}>That key ID looks like a live key (paper keys usually start with PK). This app only ever talks to the paper host.</p>}
      </form>
    </section>
  );
}

const RISK_FIELDS: { key: keyof RiskConfig; label: string; hint?: string; kind: 'money' | 'num' | 'ms' }[] = [
  { key: 'max_order_notional', label: 'Max order value ($)', kind: 'money' },
  { key: 'max_position_notional', label: 'Max position value ($)', kind: 'money' },
  { key: 'max_order_qty', label: 'Max units per order', kind: 'num' },
  { key: 'daily_loss_limit', label: 'Daily loss limit ($)', hint: 'Opening orders stop and the desk disarms at this loss.', kind: 'money' },
  { key: 'max_spread_bps', label: 'Max spread to open (bps)', kind: 'num' },
  { key: 'limit_slippage_bps', label: 'Extended-hours limit offset (bps)', kind: 'num' },
  { key: 'stale_quote_ms', label: 'Quote older than (ms) blocks orders', kind: 'ms' },
  { key: 'min_gap_ms', label: 'Minimum gap between presses (ms)', kind: 'ms' },
  { key: 'idle_disarm_minutes', label: 'Disarm after idle (minutes, 0 = never)', kind: 'ms' },
];

function RiskSection({ d, run }: { d: DeskView; run: Run }) {
  const [risk, setRisk] = useState<RiskConfig>(d.settings.risk);
  useEffect(() => setRisk(d.settings.risk), [d.settings.risk]);
  const dirty = JSON.stringify(risk) !== JSON.stringify(d.settings.risk);
  return (
    <section className={s.section}>
      <h3>Risk limits</h3>
      <div className={s.grid}>
        {RISK_FIELDS.map((f) => (
          <Field key={f.key} label={f.label} hint={f.hint}>
            <input
              className="input"
              inputMode="decimal"
              value={String(risk[f.key])}
              onChange={(e) => {
                const v = e.target.value;
                setRisk((r) => ({ ...r, [f.key]: f.kind === 'ms' ? Number(v.replace(/\D/g, '')) || 0 : v }));
              }}
            />
          </Field>
        ))}
      </div>
      <label className={s.check}>
        <input type="checkbox" checked={risk.disarm_on_blur} onChange={(e) => setRisk((r) => ({ ...r, disarm_on_blur: e.target.checked }))} />
        Disarm when the window loses focus
      </label>
      <div className={s.row}>
        <Button variant="primary" disabled={!dirty} onClick={() => void run(() => api.setRisk(risk), 'Risk limits saved')}>
          Save limits
        </Button>
        {dirty && (
          <Button variant="ghost" onClick={() => setRisk(d.settings.risk)}>
            Undo
          </Button>
        )}
      </div>
    </section>
  );
}

const ACTIONS: Action[] = ['buy', 'sell', 'flatten'];

function PadSection({ d, run }: { d: DeskView; run: Run }) {
  const km = d.settings.keymap;
  const setKey = (i: number, a: Action) => {
    const next = [...km] as [Action, Action, Action];
    next[i] = a;
    void run(() => api.setKeys(next, d.settings.key_colors));
  };
  return (
    <section className={s.section}>
      <h3>Clicker pad</h3>
      <p className={s.note}>
        {d.pad.device
          ? `${d.pad.device.name}, firmware ${d.pad.device.firmware}. ${d.pad.claimed ? 'Its keys are driving the desk.' : 'Connected, not claimed.'}`
          : d.pad.widget
            ? 'Click Widget is running but no pad is plugged in.'
            : `Start Click Widget to use the pad. The on-screen keys and ${osWords.modifiers.Alt} shortcuts work without it.`}
      </p>
      {[0, 1, 2].map((i) => (
        <div key={i} className={s.keymapRow}>
          <span>Key {i + 1}</span>
          <Segmented<Action> size="sm" label={`Key ${i + 1}`} value={km[i]!} onChange={(a) => setKey(i, a)} options={ACTIONS.map((a) => ({ value: a, label: ACTION_LABEL[a] }))} />
        </div>
      ))}
      <label className={s.check}>
        <input
          type="checkbox"
          checked={d.settings.release_pad_when_unfocused}
          onChange={(e) => void run(() => api.setPrefs(d.settings.theme, e.target.checked, d.settings.timeframe))}
        />
        Give the keys back to my normal mapping while Click Trading is in the background
      </label>
    </section>
  );
}

function DataSection({ d, run }: { d: DeskView; run: Run }) {
  const [path, setPath] = useState(d.settings.stockbot_path ?? '');
  return (
    <section className={s.section}>
      <h3>Data</h3>
      <Field label="Import watchlist from trading-stockbot (read-only)" hint="Reads configs/market/watchlists.yaml. Nothing is written there.">
        <div className={s.row}>
          <input
            className={cx('input', s.grow)}
            value={path}
            placeholder="Folder of the trading-stockbot repository"
            onChange={(e) => setPath(e.target.value)}
            spellCheck={false}
          />
          <Button disabled={!path.trim()} onClick={() => void run(async () => api.importStockbot(path), 'Watchlist imported')}>
            Import
          </Button>
        </div>
      </Field>
      <div className={s.row}>
        <Button
          onClick={() =>
            void run(async () => {
              const r = await api.exportJournal();
              await api.openFolder(r.folder);
            }, 'Journal exported')
          }
        >
          Export journal (CSV + JSONL)
        </Button>
        <Segmented<string>
          size="sm"
          label="Theme"
          value={d.settings.theme}
          onChange={(t) => void run(() => api.setPrefs(t, d.settings.release_pad_when_unfocused, d.settings.timeframe))}
          options={[
            { value: 'dark', label: 'Dark' },
            { value: 'light', label: 'Light' },
          ]}
        />
      </div>
      <p className={s.note}>{`Journal, settings and exports live in ${osWords.dataFolder}.`}</p>
    </section>
  );
}
