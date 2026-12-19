import { useCallback, useEffect, useMemo, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import { Archive, Keyboard, Layers, Power, RefreshCw, RotateCcw, Save, Settings as Gear, X } from 'lucide-react';
import { Button, Chip, Field, KeyRow, Keycap, Pill, Segmented, cx } from '@click/ui';
import {
  api,
  chordFromEvent,
  effectOf,
  hex,
  isNothing,
  ledLook,
  media,
  nothing,
  rgb,
  speedOf,
  withEffect,
  type Effect,
  type KeyAction,
  type LedAction,
  type WidgetState,
} from './api';
import s from './App.module.css';

type Tab = 'keys' | 'profiles' | 'settings';

const SWATCHES = ['#0a84ff', '#30d158', '#ff453a', '#ffd60a', '#bf5af2', '#ff9f0a', '#64d2ff', '#f5f5f7', '#404040', '#000000'];
const PRESETS: [string, string][] = [
  ['Copy', 'Ctrl+C'],
  ['Paste', 'Ctrl+V'],
  ['Cut', 'Ctrl+X'],
  ['Undo', 'Ctrl+Z'],
  ['Redo', 'Ctrl+Y'],
  ['Enter', 'Enter'],
  ['Esc', 'Esc'],
  ['F13', 'F13'],
  ['F14', 'F14'],
  ['F15', 'F15'],
];

export function App() {
  const [st, setSt] = useState<WidgetState | null>(null);
  const [tab, setTab] = useState<Tab>('keys');
  const [sel, setSel] = useState(0);
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<{ text: string; bad?: boolean } | null>(null);

  useEffect(() => {
    void api.getState().then((x) => x && setSt(x));
    const un = api.onState(setSt);
    return () => void un.then((f) => f());
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 2600);
    return () => clearTimeout(t);
  }, [toast]);

  useEffect(() => {
    document.documentElement.dataset.theme = st?.settings.theme === 'light' ? 'light' : 'dark';
  }, [st?.settings.theme]);

  const run = useCallback(async (f: () => Promise<unknown>, ok?: string) => {
    setBusy(true);
    try {
      await f();
      if (ok) setToast({ text: ok });
    } catch (e) {
      setToast({ text: String(e), bad: true });
    } finally {
      setBusy(false);
    }
  }, []);

  const claimed = st?.claimed ?? null;
  const locked = !st?.connected || !!claimed;

  return (
    <div className={s.panel}>
      <header className={s.head} data-tauri-drag-region>
        <div className={s.brand} data-tauri-drag-region>
          <span className={s.logo} aria-hidden>
            <i />
            <i />
            <i />
          </span>
          <div data-tauri-drag-region>
            <h1>Click Widget</h1>
            <p>{st?.device ? `${st.device.name} · fw ${st.device.firmware}` : 'Looking for the pad…'}</p>
          </div>
        </div>
        <div className={s.headRight}>
          <StatusPill st={st} />
          <button className={s.iconBtn} onClick={() => void api.hide()} aria-label="Hide" title="Hide">
            <X size={15} />
          </button>
        </div>
      </header>

      <div className={s.tabs}>
        <Segmented<Tab>
          label="Section"
          value={tab}
          onChange={setTab}
          options={[
            { value: 'keys', label: 'Keys & lights' },
            { value: 'profiles', label: 'Profiles' },
            { value: 'settings', label: 'Settings' },
          ]}
        />
      </div>

      <main className={s.body}>
        {!st?.connected && (
          <div className={s.notice}>
            <Keyboard size={18} />
            <div>
              <b>Plug in the clicker</b>
              <span>The widget finds it automatically over USB.</span>
            </div>
            <Button size="sm" variant="ghost" onClick={() => void run(api.refresh)}>
              <RefreshCw size={13} /> Retry
            </Button>
          </div>
        )}

        {claimed && (
          <motion.div className={s.claimed} initial={{ opacity: 0, y: -6 }} animate={{ opacity: 1, y: 0 }}>
            <Layers size={16} />
            <div>
              <b>Click Trading has the keys</b>
              <span>Your own mapping comes back the moment Click Trading closes or releases them.</span>
            </div>
          </motion.div>
        )}

        {tab === 'keys' && st && <KeysTab st={st} sel={sel} setSel={setSel} locked={locked} run={run} />}
        {tab === 'profiles' && st && <ProfilesTab st={st} locked={locked} run={run} />}
        {tab === 'settings' && st && <SettingsTab st={st} run={run} />}
      </main>

      <footer className={s.foot}>
        <AnimatePresence initial={false} mode="wait">
          {st?.dirty && !claimed ? (
            <motion.div key="dirty" className={s.dirty} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
              <span>
                <b>Live on the pad, not saved.</b> Unplugging it undoes these changes.
              </span>
              <div className={s.footBtns}>
                <Button size="sm" variant="ghost" disabled={busy} onClick={() => void run(api.revert, 'Reverted')}>
                  <RotateCcw size={13} /> Revert
                </Button>
                <Button size="sm" variant="primary" disabled={busy} onClick={() => void run(api.save, 'Saved to the pad')}>
                  <Save size={13} /> Save to pad
                </Button>
              </div>
            </motion.div>
          ) : (
            <motion.div key="clean" className={s.clean} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
              {st?.trading_connected ? 'Click Trading is connected.' : 'Click Trading is not running.'}
            </motion.div>
          )}
        </AnimatePresence>
      </footer>

      <AnimatePresence>
        {(toast || st?.error) && (
          <motion.div
            className={cx(s.toast, (toast?.bad || (!toast && st?.error)) && s.toastBad)}
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 10 }}
          >
            {toast?.text ?? st?.error}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function StatusPill({ st }: { st: WidgetState | null }) {
  if (!st?.connected) return <Pill tone="idle">No pad</Pill>;
  if (st.claimed) return <Pill tone="accent" live>Trading</Pill>;
  return <Pill tone="good">Ready</Pill>;
}

type Run = (f: () => Promise<unknown>, ok?: string) => Promise<void>;

function KeysTab({ st, sel, setSel, locked, run }: { st: WidgetState; sel: number; setSel: (n: number) => void; locked: boolean; run: Run }) {
  const key = st.keys[sel];
  const led = st.leds[sel];
  const tl = st.trading_lights;

  return (
    <>
      <KeyRow>
        {[0, 1, 2].map((i) => {
          const k = st.keys[i];
          const l = st.leds[i];
          if (st.claimed) {
            const c = tl?.colors[i];
            return (
              <Keycap
                key={i}
                label={st.claimed[i]}
                caption={`K${i + 1}`}
                color={c ? hex(c) : '#000000'}
                pattern={tl?.pattern ?? 'off'}
                pressed={st.pressed[i]}
              />
            );
          }
          const look = l ? ledLook(l.action, st.pressed[i] ?? false) : { color: '#000000', pattern: 'off' as const };
          return (
            <Keycap
              key={i}
              label={k ? shortLabel(k.describe) : '—'}
              caption={k && FRIENDLY[k.describe] ? k.describe : `K${i + 1}`}
              color={look.color}
              pattern={look.pattern}
              pressed={st.pressed[i]}
              selected={sel === i}
              onClick={() => setSel(i)}
              disabled={!k}
            />
          );
        })}
      </KeyRow>

      {key && led && !st.claimed && (
        <motion.div key={sel} className={s.editor} initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.18 }}>
          <KeyEditor index={sel} action={key.action} describe={key.describe} locked={locked} run={run} />
          <LightEditor index={sel} action={led.action} locked={locked} run={run} />
        </motion.div>
      )}
    </>
  );
}

const FRIENDLY: Record<string, string> = {
  'Ctrl+C': 'Copy',
  'Ctrl+V': 'Paste',
  'Ctrl+X': 'Cut',
  'Ctrl+Z': 'Undo',
  'Ctrl+Y': 'Redo',
  'Ctrl+S': 'Save',
  'Ctrl+A': 'Select all',
};

function shortLabel(d: string) {
  if (d === 'nothing') return '—';
  if (FRIENDLY[d]) return FRIENDLY[d];
  if (d.startsWith('media: ')) return d.slice(7);
  return d.replace('Ctrl+', 'Ctrl ').replace('Shift+', 'Shift ').replace('Alt+', 'Alt ').replace('Win+', 'Win ');
}

type Kind = 'shortcut' | 'media' | 'nothing';
function kindOf(a: KeyAction): Kind {
  if (isNothing(a)) return 'nothing';
  if (a.mode === 0x03) return 'media';
  return 'shortcut';
}

function KeyEditor({ index, action, describe, locked, run }: { index: number; action: KeyAction; describe: string; locked: boolean; run: Run }) {
  const [kind, setKind] = useState<Kind>(kindOf(action));
  const [recording, setRecording] = useState(false);
  const [catalog, setCatalog] = useState<{ code: number; name: string }[]>([]);
  useEffect(() => setKind(kindOf(action)), [action]);
  useEffect(() => void api.mediaCatalog().then(setCatalog), []);

  const setShortcut = (text: string) => run(async () => api.setKey(index, await api.parseShortcut(text)), `K${index + 1} → ${text}`);

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return;
      const chord = chordFromEvent(e);
      setRecording(false);
      if (chord) void setShortcut(chord);
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [recording]);

  return (
    <section className={s.section}>
      <div className={s.sectionHead}>
        <h2>Key {index + 1} does</h2>
        <Segmented<Kind>
          size="sm"
          label="Key action type"
          value={kind}
          onChange={(k) => {
            setKind(k);
            if (k === 'nothing') void run(() => api.setKey(index, nothing()));
          }}
          options={[
            { value: 'shortcut', label: 'Shortcut' },
            { value: 'media', label: 'Media' },
            { value: 'nothing', label: 'Nothing' },
          ]}
        />
      </div>

      {kind === 'shortcut' && (
        <>
          <button className={cx(s.record, recording && s.recording)} disabled={locked} onClick={() => setRecording((r) => !r)}>
            {recording ? 'Press the shortcut…' : describe === 'nothing' ? 'Click, then press a shortcut' : describe}
          </button>
          <div className={s.chips}>
            {PRESETS.map(([name, chord]) => (
              <Chip key={name} onClick={locked ? undefined : () => void setShortcut(chord)} active={describe === chord}>
                {name}
              </Chip>
            ))}
          </div>
        </>
      )}

      {kind === 'media' && (
        <select
          className="input"
          disabled={locked}
          value={action.mode === 0x03 ? action.val[0] : ''}
          onChange={(e) => void run(() => api.setKey(index, media(Number(e.target.value))))}
        >
          <option value="" disabled>
            Choose a media action
          </option>
          {catalog.map((m) => (
            <option key={m.code} value={m.code}>
              {m.name}
            </option>
          ))}
        </select>
      )}

      {kind === 'nothing' && <p className={s.muted}>This key sends nothing.</p>}
    </section>
  );
}

const EFFECTS: { value: Effect; label: string }[] = [
  { value: 'static', label: 'Steady' },
  { value: 'breathing', label: 'Breathe' },
  { value: 'blink', label: 'Blink' },
];

function LightEditor({ index, action, locked, run }: { index: number; action: LedAction; locked: boolean; run: Run }) {
  const effect = effectOf(action);
  const color = hex(action.color);
  const write = (a: LedAction) => run(() => api.setLed(index, a));
  const pressMode = action.event === 1 ? 'light' : action.event === 2 ? 'dark' : 'none';

  return (
    <section className={s.section}>
      <div className={s.sectionHead}>
        <h2>Light</h2>
        <span className={s.swatchNow} style={{ background: color }} />
      </div>
      <div className={s.swatches}>
        {SWATCHES.map((c) => (
          <button
            key={c}
            className={cx(s.swatch, color === c && s.swatchOn)}
            style={{ background: c }}
            disabled={locked}
            aria-label={`Colour ${c}`}
            onClick={() => void write({ ...action, color: rgb(c) })}
          />
        ))}
        <label className={s.swatchCustom} title="Any colour">
          <input type="color" value={color} disabled={locked} onChange={(e) => void write({ ...action, color: rgb(e.target.value) })} />
        </label>
      </div>
      <div className={s.grid2}>
        <Field label="Effect">
          <Segmented<Effect>
            size="sm"
            label="Effect"
            value={effect === 'other' || effect === 'indicator' ? 'static' : effect}
            onChange={(e) => void write(withEffect(action, e))}
            options={EFFECTS}
          />
        </Field>
        <Field label="When pressed">
          <Segmented<'none' | 'light' | 'dark'>
            size="sm"
            label="When pressed"
            value={pressMode}
            onChange={(m) => void write({ ...action, event: m === 'light' ? 1 : m === 'dark' ? 2 : 0 })}
            options={[
              { value: 'none', label: '—' },
              { value: 'light', label: 'Light up' },
              { value: 'dark', label: 'Go dark' },
            ]}
          />
        </Field>
      </div>
      {(effect === 'breathing' || effect === 'blink') && (
        <Field label="Speed">
          <Segmented<number>
            size="sm"
            label="Speed"
            value={3 - speedOf(action)}
            onChange={(v) => void write(withEffect(action, effect, 3 - v))}
            options={[
              { value: 0, label: 'Slow' },
              { value: 1, label: 'Calm' },
              { value: 2, label: 'Quick' },
              { value: 3, label: 'Fast' },
            ]}
          />
        </Field>
      )}
    </section>
  );
}

function ProfilesTab({ st, locked, run }: { st: WidgetState; locked: boolean; run: Run }) {
  const [name, setName] = useState('');
  const backups = useMemo(() => st.backups.slice(0, 6), [st.backups]);
  return (
    <>
      <section className={s.section}>
        <div className={s.sectionHead}>
          <h2>Profiles</h2>
          <span className={s.muted}>Saved on this PC</span>
        </div>
        {st.profiles.length === 0 && <p className={s.muted}>No profiles yet. Set up the keys, then save them as a profile.</p>}
        <ul className={s.list}>
          {st.profiles.map((p) => (
            <li key={p}>
              <span>{p}</span>
              <div className={s.footBtns}>
                <Button size="sm" variant="secondary" disabled={locked} onClick={() => void run(() => api.applyProfile(p), `Applied ${p}`)}>
                  Apply
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void run(() => api.deleteProfile(p))} aria-label={`Delete ${p}`}>
                  <X size={13} />
                </Button>
              </div>
            </li>
          ))}
        </ul>
        <form
          className={s.inline}
          onSubmit={(e) => {
            e.preventDefault();
            void run(() => api.saveProfile(name), `Saved profile ${name}`).then(() => setName(''));
          }}
        >
          <input className="input" placeholder="Profile name" value={name} onChange={(e) => setName(e.target.value)} />
          <Button size="md" variant="primary" disabled={!name.trim() || !st.connected} type="submit">
            Save current
          </Button>
        </form>
      </section>

      <section className={s.section}>
        <div className={s.sectionHead}>
          <h2>Backups</h2>
          <Button size="sm" variant="secondary" disabled={!st.connected} onClick={() => void run(api.backupNow, 'Backup saved')}>
            <Archive size={13} /> Back up now
          </Button>
        </div>
        <ul className={s.list}>
          {backups.map((b) => (
            <li key={b.path}>
              <span className={s.backupName} title={b.path}>
                {b.file.replace('.clicker-backup.json', '')}
                <small>{b.modified}</small>
              </span>
              <Button size="sm" variant="ghost" disabled={locked} onClick={() => void run(() => api.restoreBackup(b.path), 'Restored into the pad (not saved yet)')}>
                Restore
              </Button>
            </li>
          ))}
        </ul>
        <p className={s.muted}>Restoring writes into the pad's memory. Press “Save to pad” to keep it.</p>
      </section>
    </>
  );
}

function SettingsTab({ st, run }: { st: WidgetState; run: Run }) {
  const [autostart, setAutostart] = useState<boolean | null>(null);
  useEffect(() => void api.getAutostart().then(setAutostart), []);
  const set = (patch: Partial<WidgetState['settings']>) => run(() => api.updateSettings({ ...st.settings, ...patch }));

  return (
    <>
      <section className={s.section}>
        <Toggle
          label="Start with Windows"
          hint="Keeps your key mapping and the trading hand-off available after a restart."
          on={!!autostart}
          onChange={(on) => void run(async () => setAutostart(await api.setAutostart(on)))}
        />
        <Toggle label="Light theme" on={st.settings.theme === 'light'} onChange={(on) => void set({ theme: on ? 'light' : 'dark' })} />
      </section>

      <section className={s.section}>
        <div className={s.sectionHead}>
          <h2>Trading mode</h2>
        </div>
        <Toggle
          label="Trading lights follow the trading layer"
          hint="Turn off if the pad keeps showing your normal lights while Click Trading has the keys."
          on={st.settings.lights_follow_layer}
          onChange={(on) => void set({ lights_follow_layer: on })}
        />
        <Field label={`Trading light brightness · ${st.settings.trading_brightness}%`}>
          <input
            type="range"
            min={5}
            max={100}
            step={5}
            value={st.settings.trading_brightness}
            onChange={(e) => void set({ trading_brightness: Number(e.target.value) })}
          />
        </Field>
      </section>

      <section className={s.section}>
        <div className={s.sectionHead}>
          <h2>Pad</h2>
        </div>
        {st.device ? (
          <dl className={s.kv}>
            <dt>Model</dt>
            <dd>
              {st.device.name} (code {st.device.model_code})
            </dd>
            <dt>Firmware</dt>
            <dd>{st.device.firmware}</dd>
            <dt>Layers</dt>
            <dd>{st.device.layers} (layer 5 is reserved for Click Trading)</dd>
            <dt>Serial</dt>
            <dd>{st.device.serial_tail}…</dd>
          </dl>
        ) : (
          <p className={s.muted}>Not connected.</p>
        )}
      </section>

      <Button variant="danger" onClick={() => void api.quit()}>
        <Power size={14} /> Quit Click Widget
      </Button>
      <p className={s.muted} style={{ textAlign: 'center' }}>
        <Gear size={11} /> Settings live in %APPDATA%\click-trading
      </p>
    </>
  );
}

function Toggle({ label, hint, on, onChange }: { label: string; hint?: string; on: boolean; onChange: (on: boolean) => void }) {
  return (
    <button className={s.toggleRow} role="switch" aria-checked={on} onClick={() => onChange(!on)}>
      <span>
        <b>{label}</b>
        {hint && <small>{hint}</small>}
      </span>
      <span className={cx(s.switch, on && s.switchOn)}>
        <motion.i layout transition={{ type: 'spring', stiffness: 600, damping: 36 }} />
      </span>
    </button>
  );
}
