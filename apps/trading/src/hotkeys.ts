/**
 * The desk's keyboard shortcuts: Alt+B / Alt+S / Alt+F act and Alt+1..5 pick a size preset.
 * On a Mac the key is Option (shown as osWords.modifiers.Alt).
 */
import { os, type Os } from '@click/ui';

/** The parts of a keyboard event a shortcut depends on. */
export type KeyPress = Pick<KeyboardEvent, 'key' | 'code' | 'altKey' | 'ctrlKey' | 'metaKey' | 'repeat'>;

/**
 * The letter or digit of a desk shortcut ("b", "1"), or null when the event is not one.
 * - Letters are read as typed, so Alt+B means the key labelled B on any layout.
 * - Digits fall back to the physical key: many layouts type something else on the number row
 *   without Shift (Czech "+ěščř", French "&é\"'(").
 * - macOS: Option changes the character (Option+B types "∫"), so letters use the physical key too.
 * - Linux: GTK can report Alt as Alt plus Meta, so Meta does not cancel the shortcut there.
 */
export function hotkeyOf(e: KeyPress, target: Os = os): string | null {
  if (!e.altKey || e.ctrlKey || (e.metaKey && target !== 'linux') || e.repeat) return null;
  const k = e.key.toLowerCase();
  if (/^[a-z0-9]$/.test(k)) return k;
  const physical = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(e.code);
  if (physical?.[2]) return physical[2];
  if (target === 'macos' && physical?.[1]) return physical[1].toLowerCase();
  return k;
}
