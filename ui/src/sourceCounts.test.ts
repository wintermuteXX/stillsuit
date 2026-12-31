import { expect, test } from 'vitest';
import { byName, fromTheMiddle, SourceCounts } from './sourceCounts';

test('what a name tells', () => {
  expect(['W10N3', 'E0S0', 'W5N5', 'E14S26', 'W7N7'].map(byName)).toEqual([0, 0, 3, 3, null]);
});

test('asks for what is not known, once', () => {
  const saved: Record<string, number>[] = [];
  const c = new SourceCounts(true, (s) => saved.push(s));
  c.kept({ W1N1: 2 });
  expect(c.next(['W1N1', 'W2N1', 'W10N1', 'W3N1', 'W4N3'], 2)).toEqual(['W2N1', 'W3N1']);
  c.learn('W2N1', 1);
  c.learn('W4N3', 0);
  c.giveUp(['W2N1', 'W3N1']);
  expect(c.next(['W1N1', 'W2N1', 'W3N1', 'W4N3'], 9)).toEqual([]);
  expect([c.of('W1N1'), c.of('W2N1'), c.of('W3N1'), c.of('W4N3'), c.of('W5N5')]).toEqual([2, 1, undefined, 0, 3]);
  c.flush();
  c.flush();
  expect(saved).toEqual([{ W2N1: 1 }]);
  // What was read just now is newer than what was kept.
  c.kept({ W2N1: 2 });
  expect(c.of('W2N1')).toBe(1);
  // On other servers the names tell nothing.
  expect(new SourceCounts(false, () => {}).of('W5N5')).toBeUndefined();
});

test('the middle of the view first', () => {
  const r = fromTheMiddle({ x0: 0, y0: 0, x1: 3, y1: 3 });
  expect(r[0]).toBe('E1S1');
  expect(r).toHaveLength(9);
});
