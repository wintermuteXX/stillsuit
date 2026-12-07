import { describe, expect, it } from 'vitest';
import { full, price, short } from './format';

describe('number formats', () => {
  it('shortens large numbers', () => {
    expect(short(null)).toBe('—');
    expect(short(9999)).toBe((9999).toLocaleString());
    expect(short(12_345)).toBe('12.3k');
    expect(short(-2_500_000)).toBe('-2.50M');
    expect(short(1.25, 1)).toBe((1.3).toLocaleString());
  });
  it('writes prices and tables in full', () => {
    expect(price(1.5)).toBe((1.5).toLocaleString(undefined, { minimumFractionDigits: 3 }));
    expect(full(1234.5, 1)).toBe((1234.5).toLocaleString(undefined, { minimumFractionDigits: 1 }));
  });
});
