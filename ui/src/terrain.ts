// A room's terrain for the world map's close zoom.
//
// The map pictures (the official ones, 150 × 150, and the ones STILLSUIT draws for private servers) are exact: every
// tile is 3 × 3 pixels of one colour. Plain (43, 43, 43), wall (0, 0, 0), swamp (35, 37, 19) and exit tiles
// (50, 50, 50) on the official ones; plain 0x2b, wall 0x11 and swamp (0x2a, 0x3b, 0x1d) on the drawn ones. So the
// terrain comes back from the picture at no further request, and close in the map draws it tile by tile, sharp at
// any zoom, instead of blowing the picture up.
//
// The drawing follows the game's own client: a wall or swamp tile's corner is rounded when both its sides there are
// open, and an open corner between two walls gets the matching fillet, so walls read as smooth shapes, not stairs.
// The room's edge counts as wall, so nothing rounds against it.

export const PLAIN = 0;
export const WALL = 1;
export const SWAMP = 2;
export const EXIT = 3;

/** The kind of tile a map picture's pixel shows. */
export function classify(r: number, g: number, b: number): number {
  if (r < 24 && g < 24 && b < 24) return WALL;
  if (g - b > 10) return SWAMP;
  if (r >= 47 && g >= 47 && b >= 47) return EXIT;
  return PLAIN;
}

/** 2500 tiles, row by row, from a 150 × 150 picture's RGBA pixels (the centre pixel of each tile). */
export function decode(rgba: Uint8ClampedArray | Uint8Array, side = 150): Uint8Array {
  const step = side / 50;
  const out = new Uint8Array(2500);
  for (let y = 0; y < 50; y++)
    for (let x = 0; x < 50; x++) {
      const i = (Math.floor(y * step + step / 2) * side + Math.floor(x * step + step / 2)) * 4;
      out[y * 50 + x] = classify(rgba[i], rgba[i + 1], rgba[i + 2]);
    }
  return out;
}

/** A room's way out to the east and to the south: the middle of each opening in that edge, in tiles. */
export type Exits = { east: number[]; south: number[] };

/** Both rooms at a border have the same openings (checked on 1,371 official pairs), so east and south tell them all. */
export function exits(t: Uint8Array): Exits {
  const side = (tile: (i: number) => number) => {
    const out: number[] = [];
    let from = -1;
    for (let i = 0; i <= 50; i++) {
      const open = i < 50 && tile(i) !== WALL;
      if (open && from < 0) from = i;
      if (!open && from >= 0) {
        out.push((from + i) / 2);
        from = -1;
      }
    }
    return out;
  };
  return { east: side((i) => t[i * 50 + 49]), south: side((i) => t[49 * 50 + i]) };
}

export const COLORS = {
  plain: '#2a2d32',
  exit: '#33373d',
  swamp: '#33401f',
  swampEdge: '#3f5126',
  wall: '#101215',
  wallEdge: '#3b4048',
};

/** Whether tile (x, y) is of `kind`; off the room counts as wall. */
const is = (t: Uint8Array, x: number, y: number, kind: number) => (x < 0 || y < 0 || x > 49 || y > 49 ? kind === WALL : t[y * 50 + x] === kind);

/** Corner radii [top left, top right, bottom right, bottom left] of a `kind` tile: rounded where both sides are open. */
export function corners(t: Uint8Array, x: number, y: number, kind: number, r: number): [number, number, number, number] {
  const n = is(t, x, y - 1, kind);
  const e = is(t, x + 1, y, kind);
  const s = is(t, x, y + 1, kind);
  const w = is(t, x - 1, y, kind);
  return [!n && !w ? r : 0, !n && !e ? r : 0, !s && !e ? r : 0, !s && !w ? r : 0];
}

/** Draws a room's terrain at `t` pixels per tile onto a new canvas of 50 t × 50 t. */
export function paint(tiles: Uint8Array, t: number): HTMLCanvasElement {
  const c = document.createElement('canvas');
  c.width = c.height = 50 * t;
  const ctx = c.getContext('2d')!;
  ctx.fillStyle = COLORS.plain;
  ctx.fillRect(0, 0, c.width, c.height);
  ctx.fillStyle = COLORS.exit;
  for (let i = 0; i < 2500; i++) if (tiles[i] === EXIT) ctx.fillRect((i % 50) * t, Math.floor(i / 50) * t, t, t);

  const shape = (kind: number, fill: string, edge: string, edgeW: number) => {
    const r = t / 2;
    // The outline first, a little larger, then the fill over it: a rim of light where the shape meets the ground.
    for (const [color, grow] of [[edge, edgeW], [fill, 0]] as const) {
      ctx.fillStyle = color;
      ctx.beginPath();
      for (let y = 0; y < 50; y++)
        for (let x = 0; x < 50; x++) {
          if (tiles[y * 50 + x] !== kind) continue;
          const k = corners(tiles, x, y, kind, r + grow);
          ctx.roundRect(x * t - grow, y * t - grow, t + 2 * grow, t + 2 * grow, k);
        }
      ctx.fill();
    }
    // Fillets: an open tile's corner between two tiles of `kind` is filled in, rounded the other way.
    ctx.fillStyle = fill;
    for (let y = 0; y < 50; y++)
      for (let x = 0; x < 50; x++) {
        if (tiles[y * 50 + x] === kind) continue;
        for (const [dx, dy] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) {
          if (!is(tiles, x + dx, y, kind) || !is(tiles, x, y + dy, kind) || !is(tiles, x + dx, y + dy, kind)) continue;
          const cx = x * t + (dx < 0 ? 0 : t);
          const cy = y * t + (dy < 0 ? 0 : t);
          ctx.beginPath();
          ctx.moveTo(cx, cy);
          ctx.lineTo(cx - dx * r, cy);
          ctx.arc(cx - dx * r, cy - dy * r, r, dy < 0 ? -Math.PI / 2 : Math.PI / 2, dx < 0 ? Math.PI : 0, dx === dy);
          ctx.lineTo(cx, cy - dy * r);
          ctx.closePath();
          ctx.fill();
        }
      }
  };
  shape(SWAMP, COLORS.swamp, COLORS.swampEdge, Math.max(0.5, t * 0.06));
  shape(WALL, COLORS.wall, COLORS.wallEdge, Math.max(0.6, t * 0.08));
  return c;
}

/** Made-up terrain for the browser mock (no map pictures there): walls along the edge and in blobs, some swamp. */
export function demo(room: string): Uint8Array {
  let seed = [...room].reduce((n, c) => n * 31 + c.charCodeAt(0), 11) >>> 0;
  const rnd = () => (seed = (seed * 1103515245 + 12345) >>> 0) / 2 ** 32;
  const blobs = Array.from({ length: 7 }, () => ({ x: rnd() * 50, y: rnd() * 50, r: 3 + rnd() * 7, k: rnd() < 0.7 ? WALL : SWAMP }));
  const out = new Uint8Array(2500);
  for (let y = 0; y < 50; y++)
    for (let x = 0; x < 50; x++) {
      const edge = x === 0 || y === 0 || x === 49 || y === 49;
      const gate = (x === 0 || x === 49) ? y > 18 && y < 30 : (y === 0 || y === 49) ? x > 20 && x < 28 : false;
      if (edge) out[y * 50 + x] = gate ? EXIT : WALL;
      else for (const b of blobs) if ((x - b.x) ** 2 + (y - b.y) ** 2 < b.r ** 2) out[y * 50 + x] = b.k;
    }
  return out;
}
