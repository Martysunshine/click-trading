/**
 * Shared primitives. Card, Stat, Delta, Odometer, Pill, Chip and Segmented are ported from the
 * trading-stockbot console (ui/src/design/primitives.tsx at 3a421b3); Button and Field are new.
 */
import { useId, type ButtonHTMLAttributes, type ReactNode } from 'react';
import { motion, useReducedMotion } from 'motion/react';
import { ArrowDownRight, ArrowUpRight } from 'lucide-react';
import { pct, sign, usd, type Dec } from './format';
import s from './primitives.module.css';

export const SPRING = { type: 'spring', stiffness: 420, damping: 34, mass: 0.8 } as const;
export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(' ');

export function Card(props: {
  title?: ReactNode;
  sub?: ReactNode;
  action?: ReactNode;
  children?: ReactNode;
  flush?: boolean;
  className?: string;
  style?: React.CSSProperties;
}) {
  return (
    <section className={cx(s.card, props.flush && s.cardFlush, props.className)} style={props.style}>
      {(props.title || props.action) && (
        <header className={cx(s.cardHead, props.flush && s.cardHeadFlush)}>
          <div>
            {props.title && <h2 className={s.cardTitle}>{props.title}</h2>}
            {props.sub && <p className={s.cardSub}>{props.sub}</p>}
          </div>
          {props.action}
        </header>
      )}
      {props.children}
    </section>
  );
}

/** Rolling digits for money that changes in front of you. */
export function Odometer({ text, className }: { text: string; className?: string }) {
  const reduce = useReducedMotion();
  return (
    <span className={cx(s.odo, className)} aria-label={text}>
      {text.split('').map((ch, i) => {
        const d = ch.charCodeAt(0) - 48;
        if (d < 0 || d > 9 || reduce) return <span key={`${i}-${ch}`} aria-hidden>{ch}</span>;
        return (
          <span key={i} className={s.odoDigit} aria-hidden>
            <motion.span className={s.odoStrip} initial={false} animate={{ y: `${-d * 1.15}em` }} transition={SPRING}>
              {Array.from({ length: 10 }, (_, n) => (
                <span key={n}>{n}</span>
              ))}
            </motion.span>
          </span>
        );
      })}
    </span>
  );
}

export function Delta({ value, kind = 'usd', pill }: { value: Dec | null; kind?: 'usd' | 'pct'; pill?: boolean }) {
  const sg = sign(value);
  const Icon = sg > 0 ? ArrowUpRight : sg < 0 ? ArrowDownRight : null;
  const tone = sg > 0 ? s.gain : sg < 0 ? s.loss : s.flat;
  const text = value === null ? '—' : kind === 'usd' ? usd(value, { sign: true }) : pct(value, 2, true);
  return (
    <span className={cx(s.delta, tone, pill && s.deltaPill)}>
      {Icon && <Icon size={14} strokeWidth={2.25} aria-hidden />}
      {text}
    </span>
  );
}

export function Stat(props: { label: ReactNode; value: ReactNode; foot?: ReactNode }) {
  return (
    <div className={s.stat}>
      <span className={s.label}>{props.label}</span>
      <span className={s.statValue}>{props.value}</span>
      {props.foot && <span className={s.statFoot}>{props.foot}</span>}
    </div>
  );
}

export type Tone = 'good' | 'warn' | 'alert' | 'idle' | 'accent';
const TONE_COLOR: Record<Tone, string> = {
  good: 'var(--good)',
  warn: 'var(--warning)',
  alert: 'var(--critical)',
  idle: 'var(--ink-3)',
  accent: 'var(--accent)',
};

export function Dot({ tone, live }: { tone: Tone; live?: boolean }) {
  return <span className={cx(s.dot, live && s.dotLive)} style={{ background: TONE_COLOR[tone], color: TONE_COLOR[tone] }} />;
}

export function Pill({ tone, children, live, title }: { tone: Tone; children: ReactNode; live?: boolean; title?: string }) {
  return (
    <span className={s.pill} title={title}>
      <Dot tone={tone} live={live} />
      {children}
    </span>
  );
}

export function Chip({ children, strong, title, onClick, active }: { children: ReactNode; strong?: boolean; title?: string; onClick?: () => void; active?: boolean }) {
  const cls = cx(s.chip, strong && s.chipStrong, onClick && s.chipButton, active && s.chipActive);
  return onClick ? (
    <button type="button" className={cls} title={title} onClick={onClick}>
      {children}
    </button>
  ) : (
    <span className={cls} title={title}>
      {children}
    </span>
  );
}

export function Segmented<T extends string | number>(props: {
  options: { value: T; label: ReactNode }[];
  value: T;
  onChange: (v: T) => void;
  label: string;
  size?: 'sm' | 'md';
}) {
  const id = useId();
  return (
    <div className={cx(s.segmented, props.size === 'sm' && s.segmentedSm)} role="radiogroup" aria-label={props.label}>
      {props.options.map((o) => {
        const active = o.value === props.value;
        return (
          <button
            key={String(o.value)}
            type="button"
            role="radio"
            aria-checked={active}
            className={cx(s.segment, active && s.segmentActive)}
            onClick={() => props.onChange(o.value)}
          >
            {active && <motion.span layoutId={`thumb-${id}`} className={s.segmentThumb} transition={SPRING} />}
            {o.label}
          </button>
        );
      })}
    </div>
  );
}

type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'buy' | 'sell';
export function Button({
  variant = 'secondary',
  size = 'md',
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: ButtonVariant; size?: 'sm' | 'md' | 'lg' }) {
  return (
    <button type="button" className={cx(s.button, s[`b_${variant}`], s[`bs_${size}`], className)} {...rest}>
      {children}
    </button>
  );
}

export function Field({ label, hint, children }: { label: ReactNode; hint?: ReactNode; children: ReactNode }) {
  return (
    <label className={s.field}>
      <span className={s.label}>{label}</span>
      {children}
      {hint && <span className={s.fieldHint}>{hint}</span>}
    </label>
  );
}

export function Empty({ title, body }: { title: ReactNode; body?: ReactNode }) {
  return (
    <div className={s.empty}>
      <span className={s.emptyTitle}>{title}</span>
      {body && <span className={s.emptyBody}>{body}</span>}
    </div>
  );
}

export function KV({ items }: { items: [ReactNode, ReactNode][] }) {
  return (
    <dl className={s.kv}>
      {items.map(([k, v], i) => (
        <div key={i} style={{ display: 'contents' }}>
          <dt>{k}</dt>
          <dd>{v}</dd>
        </div>
      ))}
    </dl>
  );
}

export const styles = s;
