import { describe, expect, it } from 'vitest';
import { pct, price, qty, sign, usd } from './format';

describe('format', () => {
  it('formats money with sign and sub-cent precision', () => {
    expect(usd('1234.5')).toBe('$1,234.50');
    expect(usd('-12.3')).toBe('−$12.30');
    expect(usd('0.0049')).toBe('$0.0049');
    expect(usd('5', { sign: true })).toBe('+$5.00');
    expect(usd(null)).toBe('—');
  });

  it('formats prices by magnitude', () => {
    expect(price('187.234')).toBe('187.23');
    expect(price('1.23456')).toBe('1.2346');
    expect(price('0.00012345')).toBe('0.000123');
    expect(price('42', 0)).toBe('42');
  });

  it('formats quantities and percentages', () => {
    expect(qty('10')).toBe('10');
    expect(qty('0.00012')).toBe('0.00012');
    expect(pct('0.0123', 2, true)).toBe('+1.23%');
    expect(pct('-0.5', 1)).toBe('−50.0%');
    expect(sign('-0.01')).toBe(-1);
  });
});
