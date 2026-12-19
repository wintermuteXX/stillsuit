import { describe, expect, it } from 'vitest';
import { Heat, level } from './heat';

describe('traffic heat', () => {
  it('counts arrivals, not standing', () => {
    const h = new Heat();
    h.add('W1N1', [10, 20]); // first tick: what stands
    expect(h.room('W1N1')).toBeUndefined();
    h.add('W1N1', [10, 21]); // 20 → 21: one arrival; 10 stands
    h.add('W1N1', [10, 22]);
    h.add('W1N1', [10, 21]);
    const r = h.room('W1N1')!;
    expect(r.cells[10]).toBe(0);
    expect(r.cells[21]).toBe(2);
    expect(r.cells[22]).toBe(1);
    expect(r.total).toBe(3);
    expect(r.max).toBe(2);
    expect(h.maxTotal()).toBe(3);
  });

  it('starts afresh after a room was let go', () => {
    const h = new Heat();
    h.add('W1N1', [1]);
    h.forget('W1N1');
    h.add('W1N1', [2]);
    expect(h.room('W1N1')).toBeUndefined();
  });

  it('levels on a log scale', () => {
    expect(level(0, 10)).toBe(0);
    expect(level(10, 10)).toBe(1);
    expect(level(1, 100)).toBeGreaterThan(0.1);
  });
});
