import { expect, test } from 'vitest';
import { frame, hits, type Known } from './mapSearch';

const p = (name: string, owned: number, reserved = 0): Known => ({ name, owned: Array(owned).fill('W1N1'), reserved: Array(reserved).fill('W2N1') });
const known = [p('Tigga', 5), p('BigTiger', 40, 3), p('tig', 1), p('Other', 9)];

test('rooms and players by what is typed', () => {
  expect(hits('  ', known)).toEqual([]);
  expect(hits('w7n3', known)).toEqual([{ kind: 'room', room: 'W7N3' }, { kind: 'ask', name: 'w7n3' }]);
  // The exact name, then names that begin so, then the rest; no question when the name is known.
  expect(hits('TIG', known).map((h) => (h.kind === 'room' ? h.room : h.name))).toEqual(['tig', 'Tigga', 'BigTiger']);
  expect(hits('tigg', known).at(-1)).toEqual({ kind: 'ask', name: 'tigg' });
  expect(hits('bigtiger', known)).toEqual([{ kind: 'player', name: 'BigTiger', rooms: 40, reserved: 3 }]);
  expect(hits('i', Array.from({ length: 30 }, (_, i) => p(`Mix${i}`, i)))).toHaveLength(9);
});

test('a view with all rooms in it', () => {
  expect(frame([], 800, 600, 60, 4)).toBeNull();
  expect(frame(['E0S0'], 800, 600, 60, 4)).toEqual({ cx: 0.5, cy: 0.5, size: 60 });
  const v = frame(['W0N0', 'E17S0'], 800, 600, 60, 4)!;
  expect(v).toEqual({ cx: 8.5, cy: 0, size: 800 / 21 });
  expect(frame(['W100N1', 'E100N1'], 100, 100, 60, 4)!.size).toBe(4);
});
