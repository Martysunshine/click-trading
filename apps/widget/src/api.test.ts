import { describe, expect, it } from 'vitest';
import { chordFromEvent } from './api';

type Mods = Partial<Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'>>;
const press = (code: string, mods: Mods = {}) =>
  ({ code, key: '', ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...mods }) as KeyboardEvent;

describe('chordFromEvent', () => {
  it('records the canonical chord on Windows, as before', () => {
    expect(chordFromEvent(press('KeyL', { metaKey: true }), false, 'windows')).toBe('Win+L');
    expect(chordFromEvent(press('Escape', { ctrlKey: true, shiftKey: true }), false, 'windows')).toBe('Ctrl+Shift+Esc');
    expect(chordFromEvent(press('Digit5', { ctrlKey: true, shiftKey: true, altKey: true, metaKey: true }), false, 'windows')).toBe('Ctrl+Shift+Alt+Win+5');
    expect(chordFromEvent(press('F13'), false, 'windows')).toBe('F13');
    // Only metaKey counts on Windows.
    expect(chordFromEvent(press('KeyL'), true, 'windows')).toBe('L');
  });

  it('stores a Mac shortcut canonically: Command is Win, Option is Alt', () => {
    expect(chordFromEvent(press('Digit4', { metaKey: true, shiftKey: true }), false, 'macos')).toBe('Shift+Win+4');
    expect(chordFromEvent(press('Escape', { altKey: true, metaKey: true }), false, 'macos')).toBe('Alt+Win+Esc');
    // Option changes the character ("∫"); the physical key is what counts.
    expect(chordFromEvent(press('KeyB', { altKey: true, key: '∫' }), false, 'macos')).toBe('Alt+B');
  });

  it('follows the Super key on Linux, where WebKitGTK leaves it out of metaKey', () => {
    expect(chordFromEvent(press('KeyL'), true, 'linux')).toBe('Win+L');
    expect(chordFromEvent(press('KeyX', { altKey: true }), true, 'linux')).toBe('Alt+Win+X');
    expect(chordFromEvent(press('KeyD', { metaKey: true }), false, 'linux')).toBe('Win+D');
    // GTK reports Alt as Alt plus Meta: that is still just Alt.
    expect(chordFromEvent(press('KeyT', { ctrlKey: true, altKey: true, metaKey: true }), false, 'linux')).toBe('Ctrl+Alt+T');
  });

  it('ignores keys the pad cannot send', () => {
    expect(chordFromEvent(press('MetaLeft', { metaKey: true }), false, 'windows')).toBeNull();
    expect(chordFromEvent(press('AltRight', { altKey: true }), false, 'linux')).toBeNull();
  });
});
