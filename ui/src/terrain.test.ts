import { describe, expect, it } from 'vitest';
import { classify, corners, decode, demo, EXIT, exits, PLAIN, SWAMP, WALL } from './terrain';

describe('terrain from map pictures', () => {
  it('reads the official and the drawn colours', () => {
    expect(classify(43, 43, 43)).toBe(PLAIN);
    expect(classify(0, 0, 0)).toBe(WALL);
    expect(classify(35, 37, 19)).toBe(SWAMP);
    expect(classify(50, 50, 50)).toBe(EXIT);
    expect(classify(0x2b, 0x2b, 0x2b)).toBe(PLAIN);
    expect(classify(0x11, 0x11, 0x11)).toBe(WALL);
    expect(classify(0x2a, 0x3b, 0x1d)).toBe(SWAMP);
  });

  it('decodes a picture tile by tile', () => {
    const px = new Uint8ClampedArray(150 * 150 * 4);
    const put = (tx: number, ty: number, rgb: number[]) => {
      for (let y = ty * 3; y < ty * 3 + 3; y++)
        for (let x = tx * 3; x < tx * 3 + 3; x++) px.set([...rgb, 255], (y * 150 + x) * 4);
    };
    for (let i = 0; i < 2500; i++) put(i % 50, Math.floor(i / 50), [43, 43, 43]);
    put(0, 0, [0, 0, 0]);
    put(49, 0, [35, 37, 19]);
    put(10, 49, [50, 50, 50]);
    const t = decode(px);
    expect(t[0]).toBe(WALL);
    expect(t[49]).toBe(SWAMP);
    expect(t[49 * 50 + 10]).toBe(EXIT);
    expect(t[25 * 50 + 25]).toBe(PLAIN);
  });

  it('rounds only corners with both sides open, the edge counting as wall', () => {
    const t = new Uint8Array(2500);
    t[10 * 50 + 10] = WALL; // a lone wall: round all round
    expect(corners(t, 10, 10, WALL, 4)).toEqual([4, 4, 4, 4]);
    t[10 * 50 + 11] = WALL; // a neighbour to the east: the east corners stay square
    expect(corners(t, 10, 10, WALL, 4)).toEqual([4, 0, 0, 4]);
    t[0] = WALL; // in the room's corner: the edge is wall, so only the inner corner rounds
    expect(corners(t, 0, 0, WALL, 4)).toEqual([0, 0, 4, 0]);
  });

  it('makes demo terrain with walls along the edge', () => {
    const t = demo('W1N4');
    expect(t[0]).toBe(WALL);
    expect(t.length).toBe(2500);
    expect(demo('W1N4')).toEqual(t);
  });
});

it('where a room is open to the east and south', () => {
  const t = new Uint8Array(2500).fill(WALL);
  for (let y = 10; y < 20; y++) t[y * 50 + 49] = EXIT;
  for (let y = 40; y < 42; y++) t[y * 50 + 49] = PLAIN;
  for (let x = 0; x < 4; x++) t[49 * 50 + x] = SWAMP;
  expect(exits(t)).toEqual({ east: [15, 41], south: [2] });
  expect(exits(new Uint8Array(2500))).toEqual({ east: [25], south: [25] });
});
