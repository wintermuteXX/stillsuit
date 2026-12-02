// RoomVisuals: reading the server's lines and drawing them at the right place.
import { describe, expect, it } from 'vitest';
import { drawVisuals, parseFont, parseVisuals } from './visuals';

describe('room visuals', () => {
  it('skips broken lines', () => {
    const v = parseVisuals('{"t":"c","x":1,"y":2}\nnot json\n\n{"x":3}\n{"t":"l","x1":0,"y1":0,"x2":1,"y2":1}');
    expect(v.map((x) => x.t)).toEqual(['c', 'l']);
  });
  it('reads fonts as the game writes them', () => {
    expect(parseFont(0.7).size).toBe(0.7);
    const f = parseFont('bold italic 1.5 Times New Roman');
    expect(f.size).toBe(1.5);
    expect(f.css(30)).toBe('bold italic 30px Times New Roman');
    expect(parseFont(undefined).size).toBe(0.5);
  });
  it('draws at the centre of the tile with the default styles', () => {
    const calls: unknown[][] = [];
    const ctx = new Proxy({} as Record<string, unknown>, {
      get: (t, k) => (k in t ? t[k as string] : (...a: unknown[]) => calls.push([k, ...a])),
      set: (t, k, v) => ((t[k as string] = v), true),
    }) as unknown as CanvasRenderingContext2D;
    drawVisuals(ctx, [{ t: 'c', x: 10, y: 20 }], 10);
    expect(calls).toContainEqual(['arc', 105, 205, 1.5, 0, Math.PI * 2]);
    expect(calls.some((c) => c[0] === 'fill')).toBe(true);
  });
});
