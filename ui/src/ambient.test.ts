import { describe, expect, it } from 'vitest';
import { between, ease, flightMs, midSize, stops } from './ambient';

describe('ambient', () => {
  it('eases from 0 to 1', () => {
    expect(ease(0)).toBe(0);
    expect(ease(1)).toBe(1);
    expect(ease(0.5)).toBeCloseTo(0.5);
  });

  it('flies from stop to stop, out and in again', () => {
    const a = { cx: 0, cy: 0, size: 400 };
    const b = { cx: 10, cy: 4, size: 400 };
    const start = between(a, b, 0, 50);
    expect([start.cx, start.cy]).toEqual([0, 0]);
    expect(start.size).toBeCloseTo(400);
    const end = between(a, b, 1, 50);
    expect(end.cx).toBeCloseTo(10);
    expect(end.size).toBeCloseTo(400);
    const half = between(a, b, 0.5, 50);
    expect(half.size).toBeCloseTo(50);
    expect(half.cx).toBeCloseTo(5);
    // No dip when the middle is not further out than the stops.
    expect(between(a, b, 0.5, 800).size).toBeCloseTo(400);
  });

  it('zooms out more for far stops, and takes longer', () => {
    expect(midSize(1, 1000, 400, 4)).toBeCloseTo(333.3, 0);
    expect(midSize(50, 1000, 400, 4)).toBeCloseTo(19.2, 0);
    expect(midSize(5000, 1000, 400, 4)).toBe(4);
    expect(flightMs(0)).toBe(2500);
    expect(flightMs(100)).toBeGreaterThan(flightMs(3));
    expect(flightMs(1e6)).toBe(7000);
  });

  it('plans a round: own rooms, then the busiest, the last one shown at the end', () => {
    expect(stops(['W1N1', 'W2N2'], [['E5S5', 3], ['W9N9', 10], ['W1N1', 99]], 10)).toEqual(['W1N1', 'W2N2', 'W9N9', 'E5S5']);
    expect(stops(['W1N1', 'W2N2'], [], 10, 'W1N1')).toEqual(['W2N2', 'W1N1']);
    expect(stops(['A', 'B', 'C'], [], 2)).toEqual(['A', 'B']);
    expect(stops([], [], 5)).toEqual([]);
  });
});
