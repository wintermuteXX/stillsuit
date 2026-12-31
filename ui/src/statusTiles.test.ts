import { describe, expect, it } from 'vitest';
import { average, clampTicks, fmtKb, line, barOf, bars, eta, fmtBig, fmtSpan, fmtTick, shortEndpoint } from './statusTiles';

describe('status tiles', () => {
  it('one bar is a tick, or several short ones', () => {
    expect(barOf(4200)).toEqual({ ticks: 1, ms: 4200 });
    expect(barOf(200)).toEqual({ ticks: 5, ms: 1000 });
    expect(barOf(null)).toEqual({ ticks: null, ms: 3000 });
  });
  it('counts requests per bar and keeps finished bars as they are', () => {
    expect(bars([2500, 1100, 1000, 0, 99_000], 1000, 4, 10_500)).toEqual([0, 1, 2, 1]);
    // Half a second later, with every request that much older: nothing moved.
    expect(bars([2900, 1500, 1400, 400, 99_400], 1000, 4, 10_900)).toEqual([0, 1, 2, 1]);
    // The next bar begins: all move one to the left.
    expect(bars([3500, 2100, 2000, 1000], 1000, 4, 11_500)).toEqual([1, 2, 1, 0]);
  });
  it('guesses the next level only from enough progress', () => {
    const first = { at: 0, points: 1000 };
    expect(eta(first, 5 * 60_000, 2000, 1000)).toBeNull();
    expect(eta(first, 20 * 60_000, 1000, 1000)).toBeNull();
    expect(eta(first, 20 * 60_000, 2000, 3000)).toBe(60 * 60_000);
  });
  it('draws the last ticks, the newest at the right edge', () => {
    expect(line([0, 5, 10], 3, 0, 10)).toBe('0,100 50,50 100,0');
    // Not enough ticks yet: the line starts further right.
    expect(line([10, 0], 5, 0, 10)).toBe('75,0 100,100');
    expect(line([7], 5, 7, 7)).toBe('100,100');
    expect(average([1, 2, 6])).toBe(3);
    expect([clampTicks(0), clampTicks(250.4), clampTicks(5000), clampTicks(NaN)]).toEqual([2, 250, 1000, 100]);
  });
  it('writes numbers', () => {
    expect([fmtTick(4213), fmtTick(723.5), fmtTick(null)]).toEqual(['4.2 s', '724 ms', '—']);
    expect([fmtBig(950), fmtBig(12_300), fmtBig(4_560_000)]).toEqual(['950', '12.3K', '4.56M']);
    expect([fmtKb(31_130), fmtKb(1_263_616)]).toEqual(['30.4 KB', '1,234 KB']);
    expect([fmtSpan(60_000), fmtSpan(5 * 3_600_000), fmtSpan(80 * 3_600_000)]).toEqual(['1 min', '5 h', '3 days']);
    expect([shortEndpoint('/api/game/map-stats'), shortEndpoint('/season/api/auth/me')]).toEqual(['map-stats', 'auth/me']);
  });
});
