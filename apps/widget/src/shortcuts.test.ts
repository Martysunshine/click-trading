import { describe, expect, it } from 'vitest';
import { displayChord, type Os } from '@click/ui';
import { FRIENDLY_BY_OS, SHORTCUT_PRESETS_BY_OS, displayDescribe, shortLabel } from './shortcuts';

const OSES: Os[] = ['windows', 'macos', 'linux'];

// Key names the Rust side parses (crates/clicker/src/keycodes.rs).
const KEY = /^([A-Z0-9]|F([1-9]|1[0-9]|2[0-4])|Num[0-9]|Num[/*\-+.]|NumEnter|NumLock|Enter|Esc|Backspace|Tab|Space|CapsLock|PrintScreen|ScrollLock|Pause|Insert|Home|PageUp|Delete|End|PageDown|Right|Left|Down|Up|Menu|[-=[\]\\;'`,./])$/;
const MODS = ['Ctrl', 'Shift', 'Alt', 'Win'];

/** Canonical: the Rust side's modifier names in its order, then up to three key names. */
function isCanonical(chord: string): boolean {
  const parts = chord.split('+');
  const mods = parts.filter((p) => MODS.includes(p));
  const keys = parts.slice(mods.length);
  const ordered = mods.every((m, i) => i === 0 || MODS.indexOf(m) > MODS.indexOf(mods[i - 1]!));
  return ordered && keys.length <= 3 && keys.every((k) => KEY.test(k)) && parts.length > 0;
}

// The Windows keycap text as it was before macOS and Linux support, to prove it did not change.
const OLD_FRIENDLY: Record<string, string> = {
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
function oldShortLabel(d: string) {
  if (d === 'nothing') return '—';
  if (OLD_FRIENDLY[d]) return OLD_FRIENDLY[d];
  if (d.startsWith('media: ')) return d.slice(7);
  if (d.startsWith('mouse ')) return 'Mouse';
  if (d.startsWith('tap ')) return 'Tap / hold';
  if (d.startsWith('FN layer ')) return `FN ${d.slice(9)}`;
  if (d.startsWith('switch to layer ')) return `Layer ${d.slice(16)}`;
  if (d.startsWith('mode 0x')) return 'Custom';
  return d.replace('Ctrl+', 'Ctrl ').replace('Shift+', 'Shift ').replace('Alt+', 'Alt ').replace('Win+', 'Win ');
}

// Descriptions the Rust side sends for a key (KeyAction::describe, hostactions::describe).
const DESCRIPTIONS = [
  'nothing',
  'Ctrl+C',
  'Ctrl+Y',
  'Win+L',
  'Shift+Win+S',
  'Win+Shift+S',
  'Ctrl+Shift+Alt+Win+K',
  'Alt+F4',
  'Win',
  'F13',
  'Ctrl+Num+',
  'media: Volume up',
  'mouse buttons 0x01 dx 0 dy 0 wheel 0',
  'tap Ctrl+C / hold Win+L',
  'FN layer 2',
  'switch to layer 3',
  'mode 0x42 [00 00 00 00]',
  'Brightness up',
  'Run: git status',
  'Open C:\\Projects',
  'Terminal (Admin)',
];

describe('shortcut presets', () => {
  it('keep the Windows list, with Snip spelled the way the pad describes it', () => {
    expect(SHORTCUT_PRESETS_BY_OS.windows).toEqual([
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
    ]);
  });

  it('are stored canonically, in the order the pad describes them', () => {
    // Otherwise a preset never matches the pad's description of the key it set (Snip once did).
    for (const os of OSES) {
      for (const [name, chord] of SHORTCUT_PRESETS_BY_OS[os]) expect(isCanonical(chord), `${os} ${name}: ${chord}`).toBe(true);
    }
  });

  it('never store what a Mac or Linux calls the keys', () => {
    for (const os of OSES) {
      for (const [, chord] of SHORTCUT_PRESETS_BY_OS[os]) expect(chord).not.toMatch(/Cmd|Command|Option|Super|Meta/);
    }
  });

  it('have no duplicates', () => {
    for (const os of OSES) {
      const list = SHORTCUT_PRESETS_BY_OS[os];
      expect(new Set(list.map(([n]) => n)).size, os).toBe(list.length);
      expect(new Set(list.map(([, c]) => c)).size, os).toBe(list.length);
    }
  });

  it('read the way each OS names its keys', () => {
    const shown = (os: Os) => Object.fromEntries(SHORTCUT_PRESETS_BY_OS[os].map(([n, c]) => [n, displayChord(c, os)]));
    expect(shown('macos')).toEqual({
      Copy: 'Cmd+C',
      Paste: 'Cmd+V',
      Cut: 'Cmd+X',
      Undo: 'Cmd+Z',
      Redo: 'Shift+Cmd+Z',
      Spotlight: 'Cmd+Space',
      'Lock screen': 'Ctrl+Cmd+Q',
      Screenshot: 'Shift+Cmd+5',
      'Force Quit': 'Option+Cmd+Esc',
      'Mission Control': 'Ctrl+Up',
      Emoji: 'Ctrl+Cmd+Space',
      F13: 'F13',
    });
    expect(shown('linux')).toEqual({
      Copy: 'Ctrl+C',
      Paste: 'Ctrl+V',
      Cut: 'Ctrl+X',
      Undo: 'Ctrl+Z',
      Redo: 'Ctrl+Shift+Z',
      Overview: 'Super',
      'Lock screen': 'Super+L',
      Screenshot: 'PrintScreen',
      'Show desktop': 'Super+D',
      Terminal: 'Ctrl+Alt+T',
      'Run dialog': 'Alt+F2',
    });
  });
});

describe('keycap names', () => {
  it('are unchanged on Windows, except that Snip is now recognised', () => {
    const { 'Win+Shift+S': snip, ...rest } = OLD_FRIENDLY;
    expect(FRIENDLY_BY_OS.windows).toEqual({ ...rest, 'Shift+Win+S': snip });
    for (const d of DESCRIPTIONS) {
      // The pad describes the snip shortcut as Shift+Win+S; the old table never matched it.
      const want = d === 'Shift+Win+S' ? 'Snip' : d === 'Win+Shift+S' ? 'Win Shift S' : oldShortLabel(d);
      expect(shortLabel(d, 'windows'), d).toBe(want);
    }
  });

  it('use canonical chords as keys', () => {
    for (const os of OSES) {
      for (const chord of Object.keys(FRIENDLY_BY_OS[os])) expect(isCanonical(chord), `${os} ${chord}`).toBe(true);
    }
  });

  it('follow the Mac', () => {
    expect(shortLabel('Win+C', 'macos')).toBe('Copy');
    expect(shortLabel('Shift+Win+5', 'macos')).toBe('Screenshot');
    expect(shortLabel('Ctrl+Up', 'macos')).toBe('Mission Control');
    // Ctrl+C is not Copy on a Mac.
    expect(shortLabel('Ctrl+C', 'macos')).toBe('Ctrl C');
    expect(shortLabel('Ctrl+Shift+Alt+Win+K', 'macos')).toBe('Ctrl Option Shift Cmd K');
    expect(shortLabel('Win', 'macos')).toBe('Cmd');
    expect(shortLabel('media: Volume up', 'macos')).toBe('Volume up');
  });

  it('follow Linux', () => {
    expect(shortLabel('Win', 'linux')).toBe('Overview');
    expect(shortLabel('PrintScreen', 'linux')).toBe('Screenshot');
    expect(shortLabel('Ctrl+Shift+Z', 'linux')).toBe('Redo');
    expect(shortLabel('Ctrl+Alt+Win+K', 'linux')).toBe('Ctrl Alt Super K');
    expect(shortLabel('tap Ctrl+C / hold Win+L', 'linux')).toBe('Tap / hold');
  });
});

describe('displayDescribe', () => {
  it('changes nothing on Windows', () => {
    for (const d of DESCRIPTIONS) expect(displayDescribe(d, 'windows')).toBe(d);
  });

  it('shows the chords in a description the OS way', () => {
    expect(displayDescribe('Shift+Win+S', 'macos')).toBe('Shift+Cmd+S');
    expect(displayDescribe('tap Ctrl+C / hold Win+L', 'macos')).toBe('tap Ctrl+C / hold Cmd+L');
    expect(displayDescribe('tap Win+D / hold Alt+F2', 'linux')).toBe('tap Super+D / hold Alt+F2');
    expect(displayDescribe('Alt+Win+Esc', 'linux')).toBe('Alt+Super+Esc');
  });

  it('leaves the rest alone', () => {
    for (const d of ['nothing', 'media: Volume up', 'Run: git status', 'Admin: brew upgrade', 'Open ~/Projects', 'Terminal (Admin)', 'Brightness up']) {
      expect(displayDescribe(d, 'macos')).toBe(d);
      expect(displayDescribe(d, 'linux')).toBe(d);
    }
  });
});
