/** Typed bridge to the desk. Shapes mirror apps/trading/src-tauri/src/desk.rs (decimals are strings). */
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type Action = 'buy' | 'sell' | 'flatten';
export type SizeMode = 'units' | 'notional';
export type Venue = 'simulator' | 'alpaca';
export type AssetClass = 'us_equity' | 'crypto' | 'other';
export type Timeframe = '1Min' | '5Min' | '15Min' | '1Hour' | '1Day';
export type LightPattern = 'solid' | 'pulse' | 'flash' | 'blink' | 'off';

export interface Size {
  mode: SizeMode;
  value: string;
}

export interface RiskConfig {
  max_order_qty: string;
  max_order_notional: string;
  max_position_notional: string;
  daily_loss_limit: string;
  max_spread_bps: string;
  limit_slippage_bps: string;
  stale_quote_ms: number;
  min_gap_ms: number;
  idle_disarm_minutes: number;
  disarm_on_blur: boolean;
}

export interface DeskSettings {
  venue: Venue;
  symbol: string;
  watchlist: string[];
  size: Size;
  unit_presets: string[];
  notional_presets: string[];
  keymap: [Action, Action, Action];
  /** Colour per physical key ("#rrggbb"); null uses the action's colour. */
  key_colors: [string | null, string | null, string | null];
  risk: RiskConfig;
  timeframe: Timeframe;
  theme: string;
  release_pad_when_unfocused: boolean;
  stockbot_path: string | null;
}

export interface Account {
  id: string;
  status: string;
  equity: string;
  last_equity: string;
  cash: string;
  buying_power: string;
  shorting_enabled: boolean;
  pattern_day_trader: boolean;
  trading_blocked: boolean;
  paper: boolean;
}

export interface Clock {
  is_open: boolean;
  timestamp: string;
  next_open: string;
  next_close: string;
}

export interface Asset {
  symbol: string;
  name: string;
  exchange: string;
  class: AssetClass;
  tradable: boolean;
  shortable: boolean;
  easy_to_borrow: boolean;
  fractionable: boolean;
}

export interface Quote {
  symbol: string;
  bid: string;
  ask: string;
  bid_size: string;
  ask_size: string;
  ts: string;
}

export interface Trade {
  symbol: string;
  price: string;
  size: string;
  ts: string;
}

export interface Position {
  symbol: string;
  qty: string;
  avg_entry_price: string;
  market_value: string;
  unrealized_pl: string;
  current_price: string;
  class: AssetClass;
}

export interface Order {
  id: string;
  client_order_id: string;
  symbol: string;
  side: 'buy' | 'sell';
  qty: string;
  filled_qty: string;
  filled_avg_price: string | null;
  limit_price: string | null;
  order_type: 'market' | 'limit';
  status: string;
  created_at: string;
  updated_at: string;
}

export interface OrderRow {
  client_order_id: string;
  created_at: string;
  venue: string;
  symbol: string;
  action: string;
  side: string;
  qty: string;
  order_type: string;
  limit_price: string | null;
  trigger: string;
  bid: string | null;
  ask: string | null;
  status: string;
  filled_qty: string;
  avg_price: string | null;
  error: string | null;
  updated_at: string;
}

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export interface LightFrame {
  colors: [Rgb, Rgb, Rgb];
  pattern: LightPattern;
}

export interface DeskView {
  venue: {
    kind: Venue;
    name: string;
    simulated: boolean;
    connecting: boolean;
    market_up: boolean;
    account_up: boolean;
    detail: string;
    has_keys: boolean;
  };
  account: Account | null;
  day_pnl: string | null;
  clock: Clock | null;
  extended_hours: boolean;
  symbol: string;
  asset: Asset | null;
  quote: Quote | null;
  last_trade: Trade | null;
  quote_age_ms: number | null;
  stale: boolean;
  /** Marked to live prices on every quote. */
  position: Position | null;
  position_mark: 'mid' | 'last' | 'broker' | null;
  positions: Position[];
  equity_live: string | null;
  session_realized: string;
  open_orders: Order[];
  recent: OrderRow[];
  armed: boolean;
  safe_reason: string | null;
  pending: number;
  unknown: string[];
  settings: DeskSettings;
  watchlist: { symbol: string; last: string | null; change: number | null; position: string | null }[];
  pad: {
    widget: boolean;
    device: { name: string; model_code: number; firmware: number; keys: number; live_lights: boolean } | null;
    claimed: boolean;
    pressed: [boolean, boolean, boolean];
    lights: LightFrame | null;
    /** Locked with the quick-lock gesture: the pad's keys do nothing and its lights are off. */
    locked: boolean;
  };
  error: string | null;
}

export interface Bar {
  symbol: string;
  t: number;
  o: number;
  h: number;
  l: number;
  c: number;
  v: number;
}

export interface Flash {
  kind: 'fill' | 'reject' | 'refused' | 'sent' | 'info' | 'warn';
  text: string;
}

export const api = {
  desk: () => invoke<DeskView>('get_desk'),
  setCredentials: (keyId: string, secret: string) => invoke<{ live_key_warning: boolean }>('set_credentials', { keyId, secret }),
  clearCredentials: () => invoke('clear_credentials'),
  useVenue: (venue: Venue) => invoke('use_venue', { venue }),
  select: (symbol: string) => invoke('select_symbol', { symbol }),
  arm: () => invoke('arm'),
  disarm: () => invoke('disarm'),
  setSize: (size: Size) => invoke('set_size', { size }),
  act: (action: Action, trigger: string) => invoke<string>('act', { action, trigger }),
  cancelOrder: (id: string) => invoke('cancel_order', { id }),
  cancelAll: () => invoke('cancel_all'),
  setRisk: (risk: RiskConfig) => invoke('set_risk', { risk }),
  setKeys: (keymap: [Action, Action, Action], colors: [string | null, string | null, string | null]) =>
    invoke('set_keys', { keymap, colors }),
  setWatchlist: (symbols: string[]) => invoke('set_watchlist', { symbols }),
  setPrefs: (theme: string, releasePadWhenUnfocused: boolean, timeframe: string) =>
    invoke('set_prefs', { theme, releasePadWhenUnfocused, timeframe }),
  importStockbot: (path: string) => invoke<number>('import_stockbot', { path }),
  exportJournal: () => invoke<{ csv: string; jsonl: string; orders: number; events: number; folder: string }>('export_journal'),
  search: (query: string) => invoke<Asset[]>('search', { query }),
  bars: (symbol: string, timeframe: Timeframe, limit: number) => invoke<Bar[]>('bars', { symbol, timeframe, limit }),
  openFolder: (path: string) => invoke('open_folder', { path }),
  onDesk: (f: (d: DeskView) => void): Promise<UnlistenFn> => listen<DeskView>('desk', (e) => f(e.payload)),
  onBar: (f: (b: Bar) => void): Promise<UnlistenFn> => listen<Bar>('bar', (e) => f(e.payload)),
  onFlash: (f: (x: Flash) => void): Promise<UnlistenFn> => listen<Flash>('flash', (e) => f(e.payload)),
};

export const ACTION_LABEL: Record<Action, string> = { buy: 'BUY', sell: 'SELL', flatten: 'FLAT' };

export const hex = (c: Rgb) => `#${[c.r, c.g, c.b].map((v) => v.toString(16).padStart(2, '0')).join('')}`;

export function rgb(h: string): Rgb {
  const n = parseInt(h.replace('#', ''), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

const GREEN = { r: 0, g: 255, b: 70 };
const RED = { r: 255, g: 25, b: 15 };

/** A key's armed colour: the chosen one, else its action's (flatten shows the position side). */
export function actionColor(a: Action, positionQty: number): Rgb {
  if (a === 'buy') return GREEN;
  if (a === 'sell') return RED;
  return positionQty > 0 ? GREEN : positionQty < 0 ? RED : { r: 200, g: 200, b: 200 };
}

/** Same scheme the desk sends to the pad (lights.rs), for when no pad is attached. */
export function screenLights(d: DeskView): LightFrame {
  const amber = { r: 255, g: 140, b: 0 };
  if (!d.armed) return { colors: [amber, amber, amber], pattern: 'solid' };
  if (d.stale) return { colors: [amber, amber, amber], pattern: 'off' };
  const q = Number(d.position?.qty ?? 0);
  const colors = d.settings.keymap.map((a, i) => {
    const custom = d.settings.key_colors[i];
    return custom ? rgb(custom) : actionColor(a, q);
  }) as [Rgb, Rgb, Rgb];
  return { colors, pattern: d.pending > 0 ? 'pulse' : 'solid' };
}
