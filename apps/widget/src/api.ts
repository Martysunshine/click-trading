/** Typed bridge to the widget's Rust side. Shapes mirror apps/widget/src-tauri/src/worker.rs. */
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { os, type Os } from '@click/ui';

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export interface KeyAction {
  mode: number;
  reserved: [number, number, number];
  val: [number, number, number, number];
}

export interface LedAction {
  mode: number;
  event: number;
  on_time: number;
  off_time: number;
  color: Rgb;
  color_table: number;
}

export type LightPattern = 'solid' | 'pulse' | 'flash' | 'blink' | 'off';

export interface LightFrame {
  colors: [Rgb, Rgb, Rgb];
  pattern: LightPattern;
}

export interface Settings {
  lights_follow_layer: boolean;
  trading_brightness: number;
  theme: string;
  /** Show the panel when the clicker is plugged in (off: tray icon only). */
  show_on_plug: boolean;
  /** Open Click Widget whenever the clicker is plugged in, even after Quit (plug-in helper). */
  open_on_plug: boolean;
  /** Press all three keys together twice to lock or unlock the pad. */
  quick_lock: boolean;
}

/** Actions Click Widget performs on this PC (apps/widget/src-tauri/src/hostactions.rs). */
export type PcAction =
  | { kind: 'keys'; modifiers: number; keys: number[] }
  | { kind: 'media'; code: number }
  | { kind: 'dev'; id: string }
  | { kind: 'run'; command: string; admin: boolean; keep_open: boolean }
  | { kind: 'open'; target: string }
  | { kind: 'brightness'; step: number }
  | { kind: 'pad_control'; op: number };

export interface DevPreset {
  id: string;
  group: string;
  label: string;
  detail: string;
  admin: boolean;
}

export interface PanelPrefs {
  pinned: boolean;
  x: number | null;
  y: number | null;
  width: number | null;
  height: number | null;
}

export interface WidgetState {
  connected: boolean;
  device: { name: string; serial_tail: string; model_code: number; firmware: number; layers: number } | null;
  keys: {
    index: number;
    action: KeyAction;
    describe: string;
    pc_action: PcAction | null;
    pc_describe: string | null;
    /** Click Widget can do the key's own pad action while it handles the keys. */
    widget_can_do: boolean;
  }[];
  leds: { index: number; action: LedAction; shown: Rgb }[];
  combos: { keys: number[]; action: PcAction; describe: string }[];
  brightness: number;
  widget_mode: boolean;
  plug_seq: number;
  dirty: boolean;
  trading_connected: boolean;
  claimed: [string, string, string] | null;
  trading_lights: LightFrame | null;
  pressed: [boolean, boolean, boolean];
  settings: Settings;
  profiles: string[];
  backups: { file: string; path: string; modified: string }[];
  error: string | null;
  /** The pad is locked: keys do nothing, lights are off. */
  locked: boolean;
}

export const api = {
  getState: () => invoke<WidgetState | null>('get_state'),
  setKey: (key: number, action: KeyAction) => invoke('set_key', { key, action }),
  setLed: (key: number, action: LedAction) => invoke('set_led', { key, action }),
  setPcAction: (key: number, action: PcAction | null) => invoke('set_pc_action', { key, action }),
  setCombo: (keys: number[], action: PcAction | null) => invoke('set_combo', { keys, action }),
  setBrightness: (pct: number) => invoke('set_brightness', { pct }),
  setLocked: (on: boolean) => invoke('set_locked', { on }),
  tryAction: (action: PcAction) => invoke('try_action', { action }),
  devCatalog: () => invoke<DevPreset[]>('dev_catalog'),
  getPanel: () => invoke<PanelPrefs>('get_panel'),
  setPinned: (pinned: boolean) => invoke<PanelPrefs>('set_pinned', { pinned }),
  save: () => invoke('save_device'),
  revert: () => invoke('revert_device'),
  backupNow: () => invoke<string>('backup_now'),
  restoreBackup: (path: string) => invoke('restore_backup', { path }),
  saveProfile: (name: string) => invoke('save_profile', { name }),
  applyProfile: (name: string) => invoke('apply_profile', { name }),
  deleteProfile: (name: string) => invoke('delete_profile', { name }),
  updateSettings: (settings: Settings) => invoke('update_settings', { settings }),
  refresh: () => invoke('refresh'),
  parseShortcut: (text: string) => invoke<KeyAction>('parse_shortcut', { text }),
  mediaCatalog: () => invoke<{ code: number; name: string }[]>('media_catalog'),
  getAutostart: () => invoke<boolean>('get_autostart'),
  setAutostart: (on: boolean) => invoke<boolean>('set_autostart', { on }),
  hide: () => invoke('hide_panel'),
  quit: () => invoke('quit'),
  onState: (f: (s: WidgetState) => void): Promise<UnlistenFn> => listen<WidgetState>('widget-state', (e) => f(e.payload)),
};

// -- key and light helpers (mirror crates/clicker/src/model.rs) ----------------------------

export const MODE_DEFAULT = 0x00;
export const MODE_KEYBOARD = 0x01;
export const MODE_MEDIA = 0x03;
export const MODE_CONTROL = 0x3f;

/** Things the pad does by itself (firmware control options). */
export const PAD_CONTROLS: { op: number; label: string }[] = [
  { op: 0x11, label: 'Brightness up' },
  { op: 0x10, label: 'Brightness down' },
  { op: 0x03, label: 'Lights on/off' },
  { op: 0x14, label: 'Next light effect' },
];
export const control = (op: number): KeyAction => ({ mode: MODE_CONTROL, reserved: [0, 0, 0], val: [op, 0, 0, 0] });

export const isNothing = (a: KeyAction) => a.mode === MODE_DEFAULT && a.val.every((v) => v === 0);
export const nothing = (): KeyAction => ({ mode: MODE_DEFAULT, reserved: [0, 0, 0], val: [0, 0, 0, 0] });
export const media = (code: number): KeyAction => ({ mode: MODE_MEDIA, reserved: [0, 0, 0], val: [code, 0, 0, 0] });

export type Effect = 'static' | 'indicator' | 'breathing' | 'blink';
const EFFECT_BITS: Record<Effect, number> = { static: 0x0, indicator: 0x1, breathing: 0x2, blink: 0x8 };

export function effectOf(a: LedAction): Effect | 'other' {
  const bits = a.mode & 0x0f;
  const hit = (Object.keys(EFFECT_BITS) as Effect[]).find((k) => EFFECT_BITS[k] === bits);
  return hit ?? 'other';
}

/** 0 = fastest .. 3 = slowest, as the firmware stores it. */
export const speedOf = (a: LedAction) => a.mode >> 6;

export function withEffect(a: LedAction, effect: Effect, speed = speedOf(a)): LedAction {
  const timing = effect === 'blink' ? { on_time: 15, off_time: 15 } : effect === 'breathing' ? { on_time: 60, off_time: 60 } : {};
  return { ...a, ...timing, mode: EFFECT_BITS[effect] | ((speed & 3) << 6), color_table: 0 };
}

export const hex = (c: Rgb) => `#${[c.r, c.g, c.b].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
export function rgb(h: string): Rgb {
  const n = parseInt(h.replace('#', ''), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

/** What the pad's LED looks like for a layer-0 light (used to draw the keycap). */
export function ledLook(a: LedAction, pressed: boolean): { color: string; pattern: LightPattern } {
  const color = hex(a.color);
  const e = effectOf(a);
  // "Light while held" / indicator: dark until pressed.
  if (a.event === 1 || e === 'indicator') return { color, pattern: pressed ? 'solid' : 'off' };
  if (a.event === 2) return { color, pattern: pressed ? 'off' : 'solid' };
  if (e === 'breathing') return { color, pattern: 'pulse' };
  if (e === 'blink') return { color, pattern: 'blink' };
  return { color, pattern: 'solid' };
}

/** `KeyboardEvent.key` of the modifier keys: a recorded shortcut waits for the key after them. */
export const MODIFIER_KEYS = ['Control', 'Shift', 'Alt', 'Meta', 'Super', 'Hyper', 'OS'];
/** The Win / Cmd / Super key: "Meta" in WebView2 and WKWebView, "Super" in WebKitGTK. */
export const SUPER_KEYS = ['Meta', 'Super', 'Hyper', 'OS'];

/**
 * Browser KeyboardEvent -> the chord syntax the Rust side parses ("Ctrl+Shift+C"). Canonical on
 * every OS: a Mac's Command key is "Win" and Option is "Alt".
 *
 * Linux: WebKitGTK names the Super key but leaves it out of `metaKey`, and GTK can report Alt as
 * Alt plus Meta, so there the caller says whether a Super key is held (`superDown`).
 */
export function chordFromEvent(e: KeyboardEvent, superDown = false, target: Os = os): string | null {
  const code = e.code;
  let key: string | null = null;
  if (/^Key[A-Z]$/.test(code)) key = code.slice(3);
  else if (/^Digit[0-9]$/.test(code)) key = code.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) key = code;
  else {
    const named: Record<string, string> = {
      Enter: 'Enter',
      Escape: 'Esc',
      Backspace: 'Backspace',
      Tab: 'Tab',
      Space: 'Space',
      Minus: '-',
      Equal: '=',
      BracketLeft: '[',
      BracketRight: ']',
      Backslash: '\\',
      Semicolon: ';',
      Quote: "'",
      Backquote: '`',
      Comma: ',',
      Period: '.',
      Slash: '/',
      Insert: 'Insert',
      Delete: 'Delete',
      Home: 'Home',
      End: 'End',
      PageUp: 'PageUp',
      PageDown: 'PageDown',
      ArrowUp: 'Up',
      ArrowDown: 'Down',
      ArrowLeft: 'Left',
      ArrowRight: 'Right',
      PrintScreen: 'PrintScreen',
      Pause: 'Pause',
      ContextMenu: 'Menu',
    };
    key = named[code] ?? null;
  }
  if (!key) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('Ctrl');
  if (e.shiftKey) parts.push('Shift');
  if (e.altKey) parts.push('Alt');
  if (target === 'linux' ? superDown || (e.metaKey && !e.altKey) : e.metaKey) parts.push('Win');
  parts.push(key);
  return parts.join('+');
}
