/**
 * Number and time formatting. Ported from trading-stockbot ui/src/design/format.ts (3a421b3).
 * Values arrive from Rust as decimal strings so money is never rounded through floats on the way.
 */
import Decimal from 'decimal.js';

export type Dec = string | number;
export type Tz = 'market' | 'local';
export const MARKET_TZ = 'America/New_York';

const nf = (opts: Intl.NumberFormatOptions) => new Intl.NumberFormat('en-US', opts);

/** USD with cents; sub-cent amounts keep up to 4 decimals so $0.0049 is not shown as $0.00. */
export function usd(v: Dec | null | undefined, opts: { sign?: boolean; precise?: boolean } = {}): string {
  if (v === null || v === undefined || v === '') return '—';
  const d = new Decimal(v);
  const abs = d.abs();
  const decimals = opts.precise ? (abs.gt(0) && abs.lt(1) ? 4 : 2) : abs.gt(0) && abs.lt(0.01) ? 4 : 2;
  const s = nf({ minimumFractionDigits: 2, maximumFractionDigits: decimals }).format(abs.toNumber());
  const sign = d.isNeg() && !d.isZero() ? '−' : opts.sign && d.gt(0) ? '+' : '';
  return `${sign}$${s}`;
}

/** A price: 2-4 decimals, or exactly `digits`. */
export function price(v: Dec | null | undefined, digits?: number): string {
  if (v === null || v === undefined || v === '') return '—';
  if (digits !== undefined) {
    const d = Math.max(0, Math.min(8, Math.round(digits)));
    return nf({ minimumFractionDigits: d, maximumFractionDigits: d }).format(Number(v));
  }
  const n = Math.abs(Number(v));
  const max = n > 0 && n < 1 ? 6 : n < 10 ? 4 : 2;
  return nf({ minimumFractionDigits: 2, maximumFractionDigits: max }).format(Number(v));
}

/** Quantities: fractional amounts keep their precision. */
export function qty(v: Dec | null | undefined): string {
  if (v === null || v === undefined || v === '') return '—';
  const d = new Decimal(v);
  return nf({ maximumFractionDigits: d.abs().lt(1) ? 8 : 4 }).format(d.toNumber());
}

export function pct(fraction: Dec | null | undefined, digits = 2, sign = false): string {
  if (fraction === null || fraction === undefined || fraction === '') return '—';
  const n = Number(fraction) * 100;
  const s = nf({ minimumFractionDigits: digits, maximumFractionDigits: digits }).format(Math.abs(n));
  const sg = n < 0 && Math.abs(n) >= 0.5 * 10 ** -digits ? '−' : sign && n > 0 ? '+' : '';
  return `${sg}${s}%`;
}

export const compact = (n: number) => nf({ notation: 'compact', maximumFractionDigits: 1 }).format(n);

const tzName = (tz: Tz) => (tz === 'market' ? MARKET_TZ : undefined);

export function clock(iso: string | number | Date | null | undefined, tz: Tz = 'local', seconds = false): string {
  if (iso === null || iso === undefined) return '—';
  return new Intl.DateTimeFormat('en-GB', {
    hour: '2-digit',
    minute: '2-digit',
    second: seconds ? '2-digit' : undefined,
    hour12: false,
    timeZone: tzName(tz),
  }).format(new Date(iso));
}

export function ago(iso: string | number | null | undefined, now: number): string {
  if (iso === null || iso === undefined) return 'never';
  const s = Math.max(0, Math.round((now - new Date(iso).getTime()) / 1000));
  if (s < 5) return 'just now';
  if (s < 60) return `${s}s ago`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 48) return `${h} h ago`;
  return `${Math.round(h / 24)} days ago`;
}

export const sign = (v: Dec | null | undefined): -1 | 0 | 1 => {
  if (v === null || v === undefined || v === '') return 0;
  const n = Number(v);
  return n > 0 ? 1 : n < 0 ? -1 : 0;
};
