/**
 * A key of the physical pad, drawn so the screen and the device always agree: same label, same
 * light colour, same pattern, and it dips when the real key is pressed.
 */
import type { CSSProperties, ReactNode } from 'react';
import { cx } from './primitives';
import s from './keycap.module.css';

export type LightPattern = 'solid' | 'pulse' | 'flash' | 'blink' | 'off';

export interface KeycapProps {
  /** Big label: what the key does ("BUY", "Ctrl+C"). */
  label: ReactNode;
  /** Small caption under the label ("K1", "long 10"). */
  caption?: ReactNode;
  /** LED colour as #rrggbb. */
  color: string;
  pattern?: LightPattern;
  pressed?: boolean;
  selected?: boolean;
  disabled?: boolean;
  /** Looks inactive but stays clickable, draggable and hoverable. */
  dimmed?: boolean;
  size?: 'sm' | 'md' | 'lg';
  onClick?: () => void;
  title?: string;
}

/** Perceived brightness 0..1, so near-black LEDs read as "off" rather than a black glow. */
function luminance(hex: string): number {
  const n = parseInt(hex.replace('#', '').padEnd(6, '0').slice(0, 6), 16);
  const r = (n >> 16) & 255;
  const g = (n >> 8) & 255;
  const b = n & 255;
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
}

export function Keycap({ label, caption, color, pattern = 'solid', pressed, selected, disabled, dimmed, size = 'md', onClick, title }: KeycapProps) {
  const lit = pattern !== 'off' && luminance(color) > 0.04;
  const style = { '--led': lit ? color : 'transparent' } as CSSProperties;
  const Tag = onClick ? 'button' : 'div';
  return (
    <Tag
      type={onClick ? 'button' : undefined}
      className={cx(
        s.key,
        s[size],
        lit && s.lit,
        lit && s[pattern],
        pressed && s.pressed,
        selected && s.selected,
        disabled && s.disabled,
        dimmed && s.dimmed,
      )}
      style={style}
      onClick={disabled ? undefined : onClick}
      title={title}
      aria-pressed={onClick ? selected : undefined}
    >
      <span className={s.glow} aria-hidden />
      <span className={s.cap}>
        <span className={s.label}>{label}</span>
        {caption && <span className={s.caption}>{caption}</span>}
      </span>
    </Tag>
  );
}

/** Three keycaps in a row, the way the pad sits on the desk. */
export function KeyRow({ children }: { children: ReactNode }) {
  return <div className={s.row}>{children}</div>;
}
