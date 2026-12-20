import { describe, expect, it } from 'vitest';
import { hotkeyOf, type KeyPress } from './hotkeys';

const press = (key: string, code: string, mods: Partial<KeyPress> = {}): KeyPress => ({
  key,
  code,
  altKey: true,
  ctrlKey: false,
  metaKey: false,
  repeat: false,
  ...mods,
});

describe('hotkeyOf', () => {
  it('reads Windows events by the typed character', () => {
    expect(hotkeyOf(press('b', 'KeyB'), 'windows')).toBe('b');
    expect(hotkeyOf(press('S', 'KeyS'), 'windows')).toBe('s');
    expect(hotkeyOf(press('3', 'Digit3'), 'windows')).toBe('3');
    // Letters follow the layout: on AZERTY the key labelled B is still B.
    expect(hotkeyOf(press('b', 'KeyN'), 'windows')).toBe('b');
    expect(hotkeyOf(press('b', 'KeyB', { altKey: false }), 'windows')).toBeNull();
    expect(hotkeyOf(press('b', 'KeyB', { ctrlKey: true }), 'windows')).toBeNull();
    expect(hotkeyOf(press('b', 'KeyB', { metaKey: true }), 'windows')).toBeNull();
    expect(hotkeyOf(press('b', 'KeyB', { repeat: true }), 'windows')).toBeNull();
  });

  it('uses the physical key on a Mac, where Option changes the character', () => {
    expect(hotkeyOf(press('∫', 'KeyB'), 'macos')).toBe('b');
    expect(hotkeyOf(press('ß', 'KeyS'), 'macos')).toBe('s');
    expect(hotkeyOf(press('ƒ', 'KeyF'), 'macos')).toBe('f');
    expect(['¡', '™', '£', '¢', '∞'].map((k, i) => hotkeyOf(press(k, `Digit${i + 1}`), 'macos'))).toEqual(['1', '2', '3', '4', '5']);
    // A layout that keeps the letter under Option.
    expect(hotkeyOf(press('b', 'KeyB'), 'macos')).toBe('b');
    // Option+Command shortcuts belong to the app and the system.
    expect(hotkeyOf(press('∫', 'KeyB', { metaKey: true }), 'macos')).toBeNull();
  });

  it('finds the size presets on layouts whose number row types other characters', () => {
    // Czech QWERTZ types "+ěščř" on 1-5 without Shift; French AZERTY "&é\"'(".
    for (const target of ['windows', 'linux', 'macos'] as const) {
      expect(['+', 'ě', 'š', 'č', 'ř'].map((k, i) => hotkeyOf(press(k, `Digit${i + 1}`), target)), target).toEqual(['1', '2', '3', '4', '5']);
      expect(['&', 'é', '"', "'", '('].map((k, i) => hotkeyOf(press(k, `Digit${i + 1}`), target)), target).toEqual(['1', '2', '3', '4', '5']);
    }
    // A symbol off the number row stays what it is.
    expect(hotkeyOf(press('+', 'Equal'), 'windows')).toBe('+');
  });

  it('accepts Alt reported as Alt plus Meta on Linux', () => {
    expect(hotkeyOf(press('b', 'KeyB', { metaKey: true }), 'linux')).toBe('b');
    expect(hotkeyOf(press('f', 'KeyF'), 'linux')).toBe('f');
    expect(hotkeyOf(press('b', 'KeyB', { ctrlKey: true }), 'linux')).toBeNull();
  });
});
