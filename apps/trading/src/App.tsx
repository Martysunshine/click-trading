import { useCallback, useEffect, useRef, useState } from 'react';
import { AlertTriangle, FlaskConical } from 'lucide-react';
import { Button } from '@click/ui';
import { api, type Action, type DeskView, type Flash, type Timeframe } from './api';
import { Activity } from './components/Activity';
import { Chart } from './components/Chart';
import { SymbolHeader, Toasts, TopBar } from './components/Chrome';
import { DeskPanel } from './components/DeskPanel';
import { SettingsSheet } from './components/SettingsSheet';
import { Watchlist } from './components/Watchlist';
import { hotkeyOf } from './hotkeys';
import s from './App.module.css';

const HOTKEYS: Record<string, Action> = { b: 'buy', s: 'sell', f: 'flatten' };

export function App() {
  const [d, setD] = useState<DeskView | null>(null);
  const [settings, setSettings] = useState(false);
  const [toasts, setToasts] = useState<(Flash & { id: number })[]>([]);
  const seq = useRef(0);
  const desk = useRef<DeskView | null>(null);
  desk.current = d;

  const toast = useCallback((f: Flash) => {
    const id = ++seq.current;
    setToasts((t) => [...t.slice(-4), { ...f, id }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), f.kind === 'reject' || f.kind === 'refused' ? 4200 : 2600);
  }, []);

  useEffect(() => {
    void api.desk().then(setD);
    const a = api.onDesk(setD);
    const b = api.onFlash(toast);
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, [toast]);

  useEffect(() => {
    if (d) document.documentElement.dataset.theme = d.settings.theme === 'light' ? 'light' : 'dark';
  }, [d?.settings.theme]); // eslint-disable-line react-hooks/exhaustive-deps

  const run = useCallback(
    async (f: () => Promise<unknown>, ok?: string) => {
      try {
        const r = await f();
        if (typeof r === 'string' && r) toast({ kind: 'sent', text: r });
        else if (ok) toast({ kind: 'info', text: ok });
      } catch (e) {
        toast({ kind: 'refused', text: String(e) });
      }
    },
    [toast],
  );

  // Keyboard: Alt+B / Alt+S / Alt+F act, Alt+1..5 pick a size preset (Option on a Mac), Esc makes
  // the desk safe.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const cur = desk.current;
      if (!cur) return;
      if (e.key === 'Escape' && cur.armed && !settings) {
        e.preventDefault();
        void run(api.disarm);
        return;
      }
      const k = hotkeyOf(e);
      if (k === null) return;
      const action = HOTKEYS[k];
      if (action) {
        e.preventDefault();
        void run(() => api.act(action, 'hotkey'));
        return;
      }
      const n = Number(k);
      if (n >= 1 && n <= 5) {
        const presets = cur.settings.size.mode === 'units' ? cur.settings.unit_presets : cur.settings.notional_presets;
        const v = presets[n - 1];
        if (v) {
          e.preventDefault();
          void run(() => api.setSize({ mode: cur.settings.size.mode, value: v }));
        }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [run, settings]);

  if (!d) {
    return (
      <div className={s.boot}>
        <span className={s.bootLogo}>
          <i />
          <i />
          <i />
        </span>
        Starting the desk…
      </div>
    );
  }

  const tf = d.settings.timeframe;
  const setTf = (t: Timeframe) => void run(() => api.setPrefs(d.settings.theme, d.settings.release_pad_when_unfocused, t));

  return (
    <div className={s.app}>
      <TopBar d={d} onSettings={() => setSettings(true)} />

      {d.venue.simulated && !d.venue.connecting && (
        <div className={s.banner}>
          <FlaskConical size={15} />
          <span>
            <b>Simulated market.</b> Prices and fills are generated locally. Add your Alpaca <b>paper</b> keys to trade the paper account with real market data.
          </span>
          <Button size="sm" variant="secondary" onClick={() => setSettings(true)}>
            Add paper keys
          </Button>
        </div>
      )}
      {d.unknown.length > 0 && (
        <div className={`${s.banner} ${s.bannerBad}`}>
          <AlertTriangle size={15} />
          <span>
            <b>Checking an order with the broker.</b> The desk stays safe until its outcome is confirmed ({d.unknown.length}).
          </span>
        </div>
      )}

      <div className={s.grid}>
        <Watchlist d={d} run={run} />
        <main className={s.center}>
          <SymbolHeader d={d} timeframe={tf} setTimeframe={setTf} />
          <Chart symbol={d.symbol} timeframe={tf} position={d.position} orders={d.open_orders} />
          <Activity d={d} run={run} />
        </main>
        <DeskPanel d={d} run={run} />
      </div>

      <Toasts items={toasts} />
      <SettingsSheet open={settings} onClose={() => setSettings(false)} d={d} run={run} />
    </div>
  );
}
