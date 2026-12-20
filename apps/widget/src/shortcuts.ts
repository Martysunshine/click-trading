/**
 * Shortcut presets, short keycap names and readable descriptions, for each OS.
 *
 * Chords here are canonical, the way the pad and the Rust side spell them (see displayChord in
 * @click/ui): on a Mac, Win is the Command key and Alt is Option; on Linux, Win is Super.
 * Modifiers follow the Rust side's order (Ctrl, Shift, Alt, Win), so a chord matches the pad's
 * own description of a key exactly.
 */
import { OS_WORDS, displayChord, os, type Os } from '@click/ui';

/** Each OS's standard shortcuts (only defaults that ship with it), then spare keys. */
export const SHORTCUT_PRESETS_BY_OS: Record<Os, [string, string][]> = {
  windows: [
    ['Copy', 'Ctrl+C'],
    ['Paste', 'Ctrl+V'],
    ['Cut', 'Ctrl+X'],
    ['Undo', 'Ctrl+Z'],
    ['Redo', 'Ctrl+Y'],
    ['Task Manager', 'Ctrl+Shift+Esc'],
    ['Lock PC', 'Win+L'],
    ['Snip', 'Shift+Win+S'],
    ['Clipboard', 'Win+V'],
    ['Desktop', 'Win+D'],
    ['Explorer', 'Win+E'],
    ['Run box', 'Win+R'],
    ['Emoji', 'Win+.'],
    ['F13', 'F13'],
    ['F14', 'F14'],
    ['F15', 'F15'],
  ],
  // No F14 or F15: macOS can use them for display brightness.
  macos: [
    ['Copy', 'Win+C'],
    ['Paste', 'Win+V'],
    ['Cut', 'Win+X'],
    ['Undo', 'Win+Z'],
    ['Redo', 'Shift+Win+Z'],
    ['Spotlight', 'Win+Space'],
    ['Lock screen', 'Ctrl+Win+Q'],
    ['Screenshot', 'Shift+Win+5'],
    ['Force Quit', 'Alt+Win+Esc'],
    ['Mission Control', 'Ctrl+Up'],
    ['Emoji', 'Ctrl+Win+Space'],
    ['F13', 'F13'],
  ],
  // Defaults GNOME and KDE share. No F13-F15: Linux maps them to the Tools, Launch5 and Launch6
  // keys, and GNOME opens Settings on Tools.
  linux: [
    ['Copy', 'Ctrl+C'],
    ['Paste', 'Ctrl+V'],
    ['Cut', 'Ctrl+X'],
    ['Undo', 'Ctrl+Z'],
    ['Redo', 'Ctrl+Shift+Z'],
    ['Overview', 'Win'],
    ['Lock screen', 'Win+L'],
    ['Screenshot', 'PrintScreen'],
    ['Show desktop', 'Win+D'],
    ['Terminal', 'Ctrl+Alt+T'],
    ['Run dialog', 'Alt+F2'],
  ],
};

export const SHORTCUT_PRESETS = SHORTCUT_PRESETS_BY_OS[os];

/** Short names for well-known chords, shown big on a keycap with the chord underneath. */
export const FRIENDLY_BY_OS: Record<Os, Record<string, string>> = {
  windows: {
    'Ctrl+C': 'Copy',
    'Ctrl+V': 'Paste',
    'Ctrl+X': 'Cut',
    'Ctrl+Z': 'Undo',
    'Ctrl+Y': 'Redo',
    'Ctrl+S': 'Save',
    'Ctrl+A': 'Select all',
    'Ctrl+Shift+Esc': 'Task Mgr',
    'Win+L': 'Lock',
    'Shift+Win+S': 'Snip',
    'Win+V': 'Clipboard',
    'Win+D': 'Desktop',
    'Win+E': 'Explorer',
    'Win+R': 'Run',
  },
  macos: {
    'Win+C': 'Copy',
    'Win+V': 'Paste',
    'Win+X': 'Cut',
    'Win+Z': 'Undo',
    'Shift+Win+Z': 'Redo',
    'Win+S': 'Save',
    'Win+A': 'Select all',
    'Win+Space': 'Spotlight',
    'Ctrl+Win+Q': 'Lock',
    'Shift+Win+5': 'Screenshot',
    'Alt+Win+Esc': 'Force Quit',
    'Ctrl+Up': 'Mission Control',
    'Ctrl+Win+Space': 'Emoji',
  },
  linux: {
    'Ctrl+C': 'Copy',
    'Ctrl+V': 'Paste',
    'Ctrl+X': 'Cut',
    'Ctrl+Z': 'Undo',
    'Ctrl+Shift+Z': 'Redo',
    'Ctrl+S': 'Save',
    'Ctrl+A': 'Select all',
    Win: 'Overview',
    'Win+L': 'Lock',
    PrintScreen: 'Screenshot',
    'Win+D': 'Desktop',
    'Ctrl+Alt+T': 'Terminal',
    'Alt+F2': 'Run',
  },
};

export const FRIENDLY = FRIENDLY_BY_OS[os];

/** A key's or combo's description from the Rust side, with its chords in the OS's words. */
export function displayDescribe(d: string, target: Os = os): string {
  const tapHold = /^tap (.+) \/ hold (.+)$/.exec(d);
  if (tapHold) return `tap ${displayChord(tapHold[1]!, target)} / hold ${displayChord(tapHold[2]!, target)}`;
  return displayChord(d, target);
}

/** What a keycap shows for a key's own (pad) action. */
export function shortLabel(d: string, target: Os = os): string {
  if (d === 'nothing') return '—';
  const friendly = FRIENDLY_BY_OS[target][d];
  if (friendly) return friendly;
  if (d.startsWith('media: ')) return d.slice(7);
  // Pad-only actions from other tools have long technical names; keep the key readable.
  if (d.startsWith('mouse ')) return 'Mouse';
  if (d.startsWith('tap ')) return 'Tap / hold';
  if (d.startsWith('FN layer ')) return `FN ${d.slice(9)}`;
  if (d.startsWith('switch to layer ')) return `Layer ${d.slice(16)}`;
  if (d.startsWith('mode 0x')) return 'Custom';
  const m = OS_WORDS[target].modifiers;
  return displayChord(d, target)
    .replace(`${m.Ctrl}+`, `${m.Ctrl} `)
    .replace(`${m.Shift}+`, `${m.Shift} `)
    .replace(`${m.Alt}+`, `${m.Alt} `)
    .replace(`${m.Win}+`, `${m.Win} `);
}
