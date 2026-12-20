import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import { Archive, ChevronDown, Keyboard, Layers, Lock, LockOpen, Pin, PinOff, Power, RefreshCw, RotateCcw, Save, Settings as Gear, Sun, X } from 'lucide-react';
import { Button, Field, KeyRow, Keycap, Pill, Segmented, cx } from '@click/ui';
import { ActionPicker } from './ActionPicker';
import { api, effectOf, hex, ledLook, rgb, speedOf, withEffect, type Effect, type LedAction, type PanelPrefs, type WidgetState } from './api';
import s from './App.module.css';

type Tab = 'keys' | 'combos' | 'profiles' | 'settings';

const SWATCHES = ['#0a84ff', '#30d158', '#ff453a', '#ffd60a', '#bf5af2', '#ff9f0a', '#64d2ff', '#f5f5f7', '#404040', '#000000'];

export function App() {
  const [st, setSt] = useState<WidgetState | null>(null);
  const [tab, setTab] = useState<Tab>('keys');
  const [sel, setSel] = useState(0);
  const [busy, setBusy] = useState(false);
  const [panel, setPanel] = useState<PanelPrefs | null>(null);
  const [toast, setToast] = useState<{ text: string; bad?: boolean } | null>(null);
  // A problem reported by the widget itself; clicking the message hides that one.
  const [hiddenError, setHiddenError] = useState<string | null>(null);

  useEffect(() => {
    void api.getState().then((x) => x && setSt(x));
    void api.getPanel().then(setPanel);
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
  const padLocked = !!st?.connected && !!st?.locked;
  // Editing is off while there is no pad, Click Trading has the keys, or the pad is locked.
  const locked = !st?.connected || !!claimed || padLocked;
  const pinned = !!panel?.pinned;
  const error = st?.error && st.error !== hiddenError ? st.error : null;
  useEffect(() => {
    if (!st?.error) setHiddenError(null);
  }, [st?.error]);

  return (
    <div className={s.panel}>
      <header className={s.head} data-tauri-drag-region>
        <div className={s.brand} data-tauri-drag-region>
          <span className={s.logo} aria-hidden data-tauri-drag-region>
            <i />
            <i />
            <i />
          </span>
          <div data-tauri-drag-region>
            <h1 data-tauri-drag-region>Click Widget</h1>
            <p data-tauri-drag-region>{st?.device ? `${st.device.name} · fw ${st.device.firmware}` : 'Looking for the pad…'}</p>
          </div>
        </div>
        <div className={s.headRight}>
          <StatusPill st={st} />
          {st?.connected && (
            <button
              className={cx(s.iconBtn, padLocked && s.iconBtnLocked)}
              onClick={() => void run(() => api.setLocked(!padLocked))}
              aria-pressed={padLocked}
              aria-label={padLocked ? 'Unlock the clicker' : 'Lock the clicker'}
              title={padLocked ? 'Unlock the clicker' : 'Lock the clicker: keys and lights off. Or press all three keys together twice.'}
            >
              {padLocked ? <Lock size={15} /> : <LockOpen size={15} />}
            </button>
          )}
          <button
            className={cx(s.iconBtn, pinned && s.iconBtnOn)}
            onClick={() => void api.setPinned(!pinned).then(setPanel)}
            aria-pressed={pinned}
            title={pinned ? 'Unpin: back to a tray pop-up' : 'Pin here: stays on screen where you put it (drag the header to move)'}
          >
            {pinned ? <Pin size={15} /> : <PinOff size={15} />}
          </button>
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
            { value: 'keys', label: 'Keys' },
            { value: 'combos', label: 'Combos' },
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

        {padLocked && (
          <motion.div className={s.lockedNote} initial={{ opacity: 0, y: -6 }} animate={{ opacity: 1, y: 0 }}>
            <Lock size={16} />
            <div>
              <b>The clicker is locked</b>
              <span>Its keys do nothing and its lights are off. Press all three keys together twice to unlock it.</span>
            </div>
            <Button size="sm" variant="secondary" onClick={() => void run(() => api.setLocked(false))}>
              Unlock
            </Button>
          </motion.div>
        )}

        {st?.widget_mode && !claimed && !padLocked && (
          <div className={s.modeNote}>
            <i className={s.pcDot} />
            <span>
              Click Widget is reading the keys (quick lock, PC actions or combos). On other computers the pad does its saved actions.
            </span>
          </div>
        )}

        {tab === 'keys' && st && <KeysTab st={st} sel={sel} setSel={setSel} locked={locked} run={run} />}
        {tab === 'combos' && st && <CombosTab st={st} locked={locked} run={run} />}
        {tab === 'profiles' && st && <ProfilesTab st={st} locked={locked} run={run} />}
        {tab === 'settings' && st && <SettingsTab st={st} run={run} />}
      </main>

      <div className={s.toastAnchor}>
        <AnimatePresence>
          {(toast || error) && (
            <motion.div
              className={cx(s.toast, (toast?.bad || (!toast && error)) && s.toastBad)}
              role="status"
              initial={{ opacity: 0, y: 10 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 10 }}
            >
              <span>{toast?.text ?? error}</span>
              <button
                className={s.toastClose}
                aria-label="Dismiss"
                title="Dismiss"
                onClick={() => {
                  setToast(null);
                  if (st?.error) setHiddenError(st.error);
                }}
              >
                <X size={13} />
              </button>
            </motion.div>
          )}
        </AnimatePresence>
      </div>

      <footer className={s.foot}>
        <AnimatePresence initial={false} mode="wait">
          {st?.dirty && !claimed ? (
            <motion.div key="dirty" className={s.dirty} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
              <span className={s.dirtyText} title="These changes are live on the pad but not saved in it. Unplugging it undoes them.">
                <b>Not saved yet</b>
                <small>Unplugging undoes it</small>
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

    </div>
  );
}

function StatusPill({ st }: { st: WidgetState | null }) {
  if (!st?.connected) return <Pill tone="idle">No pad</Pill>;
  if (st.locked) return <Pill tone="idle">Locked</Pill>;
  if (st.claimed) return <Pill tone="accent" live>Trading</Pill>;
  return <Pill tone="good">Ready</Pill>;
}

type Run = (f: () => Promise<unknown>, ok?: string) => Promise<void>;

const FRIENDLY: Record<string, string> = {
  'Ctrl+C': 'Copy',
  'Ctrl+V': 'Paste',
  'Ctrl+X': 'Cut',
  'Ctrl+Z': 'Undo',
  'Ctrl+Y': 'Redo',
  'Ctrl+S': 'Save',
  'Ctrl+A': 'Select all',
  'Ctrl+Shift+Esc': 'Task Mgr',
  'Win+L': 'Lock',
  'Win+Shift+S': 'Snip',
  'Win+V': 'Clipboard',
  'Win+D': 'Desktop',
  'Win+E': 'Explorer',
  'Win+R': 'Run',
};

function shortLabel(d: string) {
  if (d === 'nothing') return '—';
  if (FRIENDLY[d]) return FRIENDLY[d];
  if (d.startsWith('media: ')) return d.slice(7);
  // Pad-only actions from other tools have long technical names; keep the key readable.
  if (d.startsWith('mouse ')) return 'Mouse';
  if (d.startsWith('tap ')) return 'Tap / hold';
  if (d.startsWith('FN layer ')) return `FN ${d.slice(9)}`;
  if (d.startsWith('switch to layer ')) return `Layer ${d.slice(16)}`;
  if (d.startsWith('mode 0x')) return 'Custom';
  return d.replace('Ctrl+', 'Ctrl ').replace('Shift+', 'Shift ').replace('Alt+', 'Alt ').replace('Win+', 'Win ');
}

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
            return <Keycap key={i} label={st.claimed[i]} caption={`K${i + 1}`} color={c ? hex(c) : '#000000'} pattern={tl?.pattern ?? 'off'} pressed={st.pressed[i]} />;
          }
          // Locked: the pad is dark, and so are the keys drawn here.
          const look =
            l && !st.locked ? ledLook({ ...l.action, color: l.shown }, st.pressed[i] ?? false) : { color: '#000000', pattern: 'off' as const };
          const label = k ? (k.pc_describe ?? shortLabel(k.describe)) : '—';
          return (
            <Keycap
              key={i}
              label={label}
              title={k ? `K${i + 1}: ${k.pc_describe ?? k.describe}` : undefined}
              caption={k?.pc_action ? `K${i + 1} · PC` : k && FRIENDLY[k.describe] ? k.describe : `K${i + 1}`}
              color={look.color}
              pattern={look.pattern}
              pressed={st.pressed[i]}
              selected={sel === i}
              dimmed={st.locked}
              onClick={() => setSel(i)}
              disabled={!k}
            />
          );
        })}
      </KeyRow>

      {!st.claimed && st.connected && <BrightnessCard value={st.brightness} locked={locked} run={run} />}

      {key && led && !st.claimed && (
        <motion.div key={sel} className={s.editor} initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.18 }}>
          <section className={s.section}>
            <div className={s.sectionHead}>
              <h2>Key {sel + 1} does</h2>
            </div>
            <ActionPicker
              mode="key"
              pad={key.action}
              pc={key.pc_action}
              describe={key.pc_action ? (key.pc_describe ?? '') : key.describe}
              elsewhere={key.describe}
              warning={
                st.widget_mode && !key.pc_action && !key.widget_can_do
                  ? `While Click Widget handles the keys (PC actions or combos are set), this key's own action (${key.describe}) can't run. Give it a shortcut, media or pad action.`
                  : undefined
              }
              locked={locked}
              run={run}
              onPad={(a) => api.setKey(sel, a)}
              onPc={(a) => api.setPcAction(sel, a)}
            />
          </section>
          <LightEditor index={sel} action={led.action} locked={locked} run={run} />
        </motion.div>
      )}
    </>
  );
}

/** Dims all three lights together; saved to the pad with "Save to pad". */
function BrightnessCard({ value, locked, run }: { value: number; locked: boolean; run: Run }) {
  const [v, setV] = useState(value);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => setV(value), [value]);
  const send = (n: number) => {
    setV(n);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void run(() => api.setBrightness(n)), 120);
  };
  return (
    <section className={cx(s.section, s.brightness)}>
      <Sun size={15} />
      <span className={s.brightLabel}>Brightness</span>
      <input type="range" min={0} max={100} step={5} value={v} disabled={locked} onChange={(e) => send(Number(e.target.value))} aria-label="Pad light brightness" />
      <b className={s.brightValue}>{v}%</b>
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

const COMBOS: number[][] = [
  [0, 1],
  [1, 2],
  [0, 2],
  [0, 1, 2],
];

function CombosTab({ st, locked, run }: { st: WidgetState; locked: boolean; run: Run }) {
  const [open, setOpen] = useState<string | null>(null);
  const byKey = useMemo(() => new Map(st.combos.map((c) => [c.keys.join('+'), c])), [st.combos]);
  const rows = useRef(new Map<string, HTMLElement>());
  // Bring the opened combo to the top, so its whole picker is in view and reachable.
  useEffect(() => {
    if (!open) return;
    const el = rows.current.get(open);
    const id = requestAnimationFrame(() => el?.scrollIntoView({ block: 'start', behavior: 'smooth' }));
    return () => cancelAnimationFrame(id);
  }, [open]);
  return (
    <>
      <p className={s.intro}>
        Press two or all three keys together for an extra action. Click Widget detects combos, so it has to be running; while any combo
        is set, single presses still do their normal action.
      </p>
      {COMBOS.map((keys) => {
        const id = keys.join('+');
        const c = byKey.get(id);
        const isOpen = open === id;
        return (
          <section
            key={id}
            className={cx(s.section, s.comboRow)}
            ref={(el) => {
              if (el) rows.current.set(id, el);
              else rows.current.delete(id);
            }}
          >
            <button className={s.comboHead} onClick={() => setOpen(isOpen ? null : id)} aria-expanded={isOpen}>
              <span className={s.comboKeys}>
                {[0, 1, 2].map((k) => (
                  <i key={k} className={cx(keys.includes(k) && s.comboKeyOn)} />
                ))}
              </span>
              <span className={s.comboName}>{keys.map((k) => `K${k + 1}`).join(' + ')}</span>
              <span className={cx(s.comboWhat, !c && s.muted)} title={c?.describe}>
                {c ? c.describe : 'Not set'}
              </span>
              <ChevronDown size={14} className={cx(s.chev, isOpen && s.chevUp)} />
            </button>
            {isOpen && (
              <ActionPicker
                mode="combo"
                pad={null}
                pc={c?.action ?? null}
                describe={c?.describe ?? ''}
                locked={locked}
                run={run}
                onPad={() => Promise.resolve()}
                onPc={(a) => api.setCombo(keys, a)}
              />
            )}
          </section>
        );
      })}
    </>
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
        <p className={s.muted}>A profile keeps the keys, lights, brightness, PC actions and combos.</p>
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
          label="Open when the clicker is plugged in"
          hint="Brings Click Widget back whenever you connect the clicker, even after you quit it, and at sign-in if the clicker is already connected. A small helper with no window starts when you sign in and waits for the clicker."
          on={st.settings.open_on_plug}
          onChange={(on) => void set({ open_on_plug: on })}
        />
        <Toggle
          label="Start when you sign in"
          hint="Starts Click Widget at sign-in even without the clicker, so your key mapping, PC actions and the trading hand-off are ready."
          on={!!autostart}
          onChange={(on) => void run(async () => setAutostart(await api.setAutostart(on)))}
        />
        <Toggle
          label="Quick lock"
          hint="Press all three keys together twice: the clicker locks, its keys do nothing and its lights go off. Do it again to unlock. Click Widget reads every press so the gesture never types anything; actions only the pad can do (like screen brightness) still act."
          on={st.settings.quick_lock}
          onChange={(on) => void set({ quick_lock: on })}
        />
        <Toggle
          label="Pop up when the clicker is plugged in"
          hint="Shows this panel when the clicker connects. Off: Click Widget only appears in the tray."
          on={st.settings.show_on_plug}
          onChange={(on) => void set({ show_on_plug: on })}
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
            <dd>{st.device.layers} (3 is the quick lock, 4 Click Widget's, 5 Click Trading's)</dd>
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
      {st.settings.open_on_plug && (
        <p className={s.muted} style={{ textAlign: 'center' }}>
          Reconnecting the clicker brings Click Widget back.
        </p>
      )}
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
