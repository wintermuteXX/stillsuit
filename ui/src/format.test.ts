import { describe, expect, it } from 'vitest';
import { full, price, priceDigits, short, wholePrice } from './format';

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
  it('writes list prices without decimals, never shortened', () => {
    expect(wholePrice(79.34)).toBe('79');
    expect(wholePrice(1608.2)).toBe((1608).toLocaleString());
    expect(wholePrice(42391.1)).toBe((42391).toLocaleString());
    expect(wholePrice(0.4)).toBe('<1');
    expect(wholePrice(0)).toBe('0');
  });
  it('gives a price axis decimals only where its values need them', () => {
    expect(priceDigits([330, 410.5])).toBe(0);
    expect(priceDigits([33.1, 41])).toBe(1); // steps of 2.5
    expect(priceDigits([36.2, 38.9])).toBe(0);
    expect(priceDigits([0.5, 0.55])).toBe(2);
    expect(priceDigits([0.501, 0.503])).toBe(3);
  });
});
