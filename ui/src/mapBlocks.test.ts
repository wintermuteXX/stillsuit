import { expect, test } from 'vitest';
import { blockInWorld, reachOf } from './mapBlocks';

const blocks = (rooms: number, mmo: boolean) => {
  const out: number[] = [];
  for (let b = -10; b < 10; b++) if (blockInWorld(b, reachOf(rooms, mmo))) out.push(b);
  return out;
};

test('a private world on one side of the centre is read to its edge', () => {
  // W0–W10: 11 rooms; W0–W20: 21; W0–W60: 61.
  expect(blocks(11, false)).toEqual([-1, 0]);
  expect(blocks(21, false)).toContain(-2);
  expect(blocks(61, false)).toContain(-4);
});

test('an official world lies around the centre', () => {
  expect(blocks(122, true)).toEqual([-4, -3, -2, -1, 0, 1, 2, 3]);
  expect(blocks(40, true)).toEqual([-1, 0]);
});
