// Numbers as the market and credit views show them.
import { niceTicks, valueRange } from './chart';

/** Short: 12.3k and 1.23M from 10,000 on, below that in full with up to `digits` decimals; — for none. */
export const short = (v: number | undefined | null, digits = 0) =>
  v == null ? '—' : Math.abs(v) >= 1e6 ? `${(v / 1e6).toFixed(2)}M` : Math.abs(v) >= 1e4 ? `${(v / 1e3).toFixed(1)}k` : v.toLocaleString(undefined, { maximumFractionDigits: digits });

/** In full (no k or M) with exactly `digits` decimals, for tables. */
export const full = (v: number, digits = 0) => v.toLocaleString(undefined, { minimumFractionDigits: digits, maximumFractionDigits: digits });

/** A market price: always three decimals. */
export const price = (v: number) => full(v, 3);

/** A price for a list: no decimals and no k or M, so that a longer number is a higher price. */
export const wholePrice = (v: number) => (v > 0 && v < 1 ? '<1' : full(v));

/** Decimals (up to 3) that a price chart's axis needs to label its values right: none where they are whole. */
export function priceDigits(prices: number[]): number {
  const range = valueRange(prices);
  const exact = (d: number) => niceTicks(range.lo, range.hi).every((v) => Math.abs(v - +v.toFixed(d)) < 1e-9);
  return [0, 1, 2].find(exact) ?? 3;
}
