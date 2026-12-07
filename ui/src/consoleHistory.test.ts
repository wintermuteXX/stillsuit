import { describe, expect, it } from 'vitest';
import { HISTORY_MAX, step, withEntry } from './consoleHistory';

describe('console history', () => {
  it('puts the newest on top without repeats and keeps at most HISTORY_MAX', () => {
    expect(withEntry(['a', 'b', 'c'], 'b')).toEqual(['b', 'a', 'c']);
    const long = Array.from({ length: HISTORY_MAX }, (_, i) => String(i));
    expect(withEntry(long, 'x')).toHaveLength(HISTORY_MAX);
    expect(withEntry(long, 'x')[0]).toBe('x');
  });
  it('steps through it and back to the typed text', () => {
    expect(step(-1, 1, 3)).toBe(0);
    expect(step(2, 1, 3)).toBe(2);
    expect(step(0, -1, 3)).toBe(-1);
    expect(step(-1, -1, 3)).toBe(-1);
  });
});
