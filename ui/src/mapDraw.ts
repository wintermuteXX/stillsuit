// Draws the world map on its canvas: terrain, owners, minerals or traffic, and what the live rooms hold.
import { Heat, heatColor, level as heatLevel } from './heat';
import type { MapPictures } from './mapPictures';
import { DETAIL_ROOM_SIZE, DETAIL_SIZE, INVADER, INVADER_RED, LIVE_SIZE, nameOf, parseRoom, type Info, type Layer, type Layers, type MapRoom } from './mapView';
import { drawRoom, type Obj } from './roomDraw';

/** Terrain pictures only when at most this many rooms are in view. */
const MAX_TERRAIN = 1600;
/** The live map's fixed keys (every other key is a user id) and their colours. */
export const LIVE_COLOR: Record<string, string> = { w: '#5a606a', r: '#9aa0a8', s: '#ffe56d', m: '#e8e8e8', c: '#ffffff', k: '#9b1c1c', p: '#7be0ff', pb: '#f41f33' };
/** NPC user ids: Invader and Source Keeper. */
export const NPC: Record<string, string> = { '2': '#e53935', '3': '#9b1c1c' };
/** The game's colours of the minerals. */
export const MINERAL_COLOR: Record<string, string> = { H: '#cccccc', O: '#cccccc', U: '#48c5e5', L: '#24d490', K: '#9370ff', Z: '#fdd388', X: '#ff7a7a' };
/** Density 1 low … 4 ultra. */
export const DENSITY = ['', 'low', 'moderate', 'high', 'ultra'];

/** The view and everything it shows. */
export type MapPicture = {
  /** The canvas in CSS pixels, the room coordinate at its centre, and pixels per room. */
  w: number; h: number; cx: number; cy: number; size: number;
  info: Info;
  layer: Layer;
  rooms: Map<string, MapRoom>;
  /** The newest map of each room followed live, and the objects of those followed in full. */
  live: Map<string, Layers>;
  details: Map<string, Obj[]>;
  heat: Heat;
  hover: string | null;
  picked: string | null;
  pictures: MapPictures;
  inWorld: (x: number, y: number) => boolean;
  ownerColor: (name: string) => string;
  /** The colour of a user id of the live map. */
  userColor: (id: string | undefined) => string;
};

/** A player's colour, from the name. */
export function playerColor(name: string): string {
  if (name === INVADER) return INVADER_RED;
  let hsh = 0;
  for (const c of name) hsh = (hsh * 31 + c.charCodeAt(0)) | 0;
  // Players never get red: it is kept for the invaders.
  return `hsl(${25 + (Math.abs(hsh) % 310)} 65% 58%)`;
}

/** The rooms in view, as a range of coordinates. */
export function viewOf({ w, h, cx, cy, size }: { w: number; h: number; cx: number; cy: number; size: number }) {
  const x0 = Math.floor(cx - w / 2 / size);
  const y0 = Math.floor(cy - h / 2 / size);
  const x1 = Math.ceil(cx + w / 2 / size);
  const y1 = Math.ceil(cy + h / 2 / size);
  return { x0, y0, x1, y1 };
}

/** A room's traffic over its square: per tile close up, the room as a whole from afar. */
function drawHeat(ctx: CanvasRenderingContext2D, heat: Heat, size: number, room: string, X: number, Y: number, maxTotal: number) {
  const r = heat.room(room);
  if (!r) return;
  if (size < LIVE_SIZE) {
    ctx.globalAlpha = 0.25 + 0.5 * heatLevel(r.total, maxTotal);
    ctx.fillStyle = heatColor(heatLevel(r.total, maxTotal));
    ctx.fillRect(X, Y, size, size);
    ctx.globalAlpha = 1;
    return;
  }
  const t = size / 50;
  for (let i = 0; i < 2500; i++) {
    const n = r.cells[i];
    if (!n) continue;
    const f = heatLevel(n, r.max);
    ctx.globalAlpha = 0.2 + 0.65 * f;
    ctx.fillStyle = heatColor(f);
    ctx.fillRect(X + (i % 50) * t, Y + Math.floor(i / 50) * t, t, t);
  }
  ctx.globalAlpha = 1;
}

/** A room's live map over its square at X, Y. */
function drawLive(ctx: CanvasRenderingContext2D, size: number, X: number, Y: number, layers: Layers, userColor: (id: string | undefined) => string) {
  const t = size / 50;
  const cell = (key: string, inset: number) => {
    const cells = layers[key];
    if (!cells) return;
    ctx.fillStyle = LIVE_COLOR[key];
    for (const [x, y] of cells) ctx.fillRect(X + x * t + inset, Y + y * t + inset, t - 2 * inset, t - 2 * inset);
  };
  const dot = (cells: [number, number][], color: string, r: number) => {
    ctx.fillStyle = color;
    ctx.beginPath();
    for (const [x, y] of cells) {
      ctx.moveTo(X + (x + 0.5) * t + r, Y + (y + 0.5) * t);
      ctx.arc(X + (x + 0.5) * t, Y + (y + 0.5) * t, r, 0, Math.PI * 2);
    }
    ctx.fill();
  };
  cell('w', 0);
  ctx.globalAlpha = 0.6;
  cell('r', t * 0.3);
  ctx.globalAlpha = 1;
  for (const k of ['k', 'pb', 'p']) cell(k, t * 0.1);
  for (const k of ['s', 'm']) if (layers[k]) dot(layers[k], LIVE_COLOR[k], Math.max(1.5, t * 0.45));
  if (layers.c) {
    ctx.strokeStyle = LIVE_COLOR.c;
    ctx.lineWidth = Math.max(1, t * 0.15);
    for (const [x, y] of layers.c) {
      ctx.beginPath();
      ctx.arc(X + (x + 0.5) * t, Y + (y + 0.5) * t, t * 0.6, 0, Math.PI * 2);
      ctx.stroke();
    }
  }
  // Players last: a dot per tile of their creeps and structures, a dark rim to stand out on any ground.
  for (const [k, cells] of Object.entries(layers)) {
    if (k in LIVE_COLOR) continue;
    dot(cells, 'rgba(0,0,0,0.55)', Math.max(1.6, t * 0.5));
    dot(cells, userColor(k), Math.max(1.1, t * 0.38));
  }
}

export function drawMap(ctx: CanvasRenderingContext2D, dpr: number, m: MapPicture) {
  const { w, h, cx, cy, size, info, layer, rooms, live, details, heat, pictures, inWorld, ownerColor, userColor } = m;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = '#0d0e10';
  ctx.fillRect(0, 0, w, h);
  const v = viewOf(m);
  const showPics = (v.x1 - v.x0) * (v.y1 - v.y0) <= MAX_TERRAIN;
  // Pixels per tile of the drawn rooms: a few fixed steps, so zooming does not draw them again at every step.
  const scale = [8, 12, 16, 24, 32].find((t) => t * 50 >= size * dpr) ?? 32;
  const heatMax = heat.maxTotal();
  const own = new Set(info.own);
  const px = (x: number) => (x - cx) * size + w / 2;
  const py = (y: number) => (y - cy) * size + h / 2;
  for (let y = v.y0; y < v.y1; y++) {
    for (let x = v.x0; x < v.x1; x++) {
      if (!inWorld(x, y)) continue;
      const room = nameOf(x, y);
      const r = rooms.get(room);
      const X = px(x);
      const Y = py(y);
      if (r && !r.exists) continue;
      const drawn = size >= DETAIL_SIZE ? pictures.close(room, scale) : null;
      const img = showPics && !drawn ? pictures.terrain(room) : null;
      if (drawn) ctx.drawImage(drawn, X, Y, size, size);
      else if (img) ctx.drawImage(img, X, Y, size, size);
      else {
        // Without terrain, highways (every tenth room: W0, W10, … E0, E10, …) are lighter.
        ctx.fillStyle = (x < 0 ? -x - 1 : x) % 10 === 0 || (y < 0 ? -y - 1 : y) % 10 === 0 ? '#383c44' : '#2a2d33';
        ctx.fillRect(X, Y, size, size);
      }
      const owner = r?.owner ?? (own.has(room) ? info.username : null);
      if (layer === 'minerals') {
        if (r?.mineral) {
          ctx.globalAlpha = 0.12 + 0.12 * (r.density ?? 1);
          ctx.fillStyle = MINERAL_COLOR[r.mineral] ?? '#fff';
          ctx.fillRect(X, Y, size, size);
          ctx.globalAlpha = 1;
          if (size >= 14) {
            ctx.fillStyle = MINERAL_COLOR[r.mineral] ?? '#fff';
            ctx.font = `700 ${Math.min(18, size / 2.4)}px system-ui, sans-serif`;
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText(r.mineral, X + size / 2, Y + size / 2);
          }
        }
        if (owner && size >= 8) {
          ctx.strokeStyle = owner === info.username ? '#fff' : ownerColor(owner);
          ctx.lineWidth = 1.5;
          if ((r?.level ?? 1) === 0) ctx.setLineDash([3, 3]);
          ctx.strokeRect(X + 1, Y + 1, size - 2, size - 2);
          ctx.setLineDash([]);
        }
        continue;
      }
      if (owner) {
        const col = ownerColor(owner);
        const reserved = (r?.level ?? 1) === 0;
        // Faint when the room is live: its contents tell more than the colour.
        ctx.globalAlpha = (reserved ? 0.22 : 0.5) * (details.has(room) && size >= DETAIL_ROOM_SIZE ? 0.12 : live.has(room) ? 0.35 : 1);
        ctx.fillStyle = col;
        ctx.fillRect(X, Y, size, size);
        ctx.globalAlpha = 1;
        if (size >= 8) {
          // Your rooms get a white frame: another player's colour may come close to the shard's.
          ctx.strokeStyle = owner === info.username ? '#fff' : col;
          ctx.lineWidth = reserved ? 1 : 2;
          if (reserved) ctx.setLineDash([3, 3]);
          ctx.strokeRect(X + 1, Y + 1, size - 2, size - 2);
          ctx.setLineDash([]);
        }
        if (!reserved && r?.level && size >= 22 && !live.has(room)) {
          ctx.fillStyle = '#fff';
          ctx.font = `600 ${Math.min(16, size / 3)}px system-ui, sans-serif`;
          ctx.textAlign = 'center';
          ctx.textBaseline = 'middle';
          ctx.fillText(String(r.level), X + size / 2, Y + size / 2);
        }
        // The player's badge in the corner when the rooms are big enough.
        if (size >= 48) {
          const b = owner === INVADER ? null : pictures.badge(owner);
          // A third of the room from afar, never more than 40 px close up, where it would hide the room.
          const bs = Math.round(Math.min(size / 3.2, 40));
          if (b) ctx.drawImage(b, X + 4, Y + 4, bs, bs);
        }
      } else if (r && (r.novice || r.respawn)) {
        ctx.globalAlpha = 0.18;
        ctx.fillStyle = r.novice ? '#4cc38a' : '#64b5f6';
        ctx.fillRect(X, Y, size, size);
        ctx.globalAlpha = 1;
      }
      const lm = live.get(room);
      const objs = size >= DETAIL_ROOM_SIZE ? details.get(room) : undefined;
      if (objs) {
        const creepsAt = lm ? Object.fromEntries(Object.entries(lm).filter(([k]) => !(k in LIVE_COLOR))) : undefined;
        drawRoom({ ctx, X, Y, t: size / 50, color: userColor }, objs, creepsAt);
      } else if (lm) drawLive(ctx, size, X, Y, lm, userColor);
      if (r?.mineral && size >= 48 && !lm) {
        ctx.fillStyle = MINERAL_COLOR[r.mineral] ?? '#fff';
        ctx.font = `700 ${Math.round(size / 6)}px system-ui, sans-serif`;
        ctx.textAlign = 'right';
        ctx.textBaseline = 'bottom';
        ctx.fillText(r.mineral, X + size - 4, Y + size - 3);
      }
      if (layer === 'traffic') drawHeat(ctx, heat, size, room, X, Y, heatMax);
    }
  }
  // Room lines when big enough (the highways are tinted above).
  if (size >= 14) {
    ctx.lineWidth = 1;
    ctx.strokeStyle = 'rgba(255,255,255,0.05)';
    ctx.beginPath();
    for (let x = v.x0; x <= v.x1; x++) {
      ctx.moveTo(Math.round(px(x)) + 0.5, 0);
      ctx.lineTo(Math.round(px(x)) + 0.5, h);
    }
    for (let y = v.y0; y <= v.y1; y++) {
      ctx.moveTo(0, Math.round(py(y)) + 0.5);
      ctx.lineTo(w, Math.round(py(y)) + 0.5);
    }
    ctx.stroke();
  }
  // The map is dark in both themes: the highlight's shade for dark surfaces.
  const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent-dark').trim() || '#f0b43c';
  for (const [room, color] of [[m.hover, 'rgba(255,255,255,0.8)'], [m.picked, accent]] as const) {
    const p = room ? parseRoom(room) : null;
    if (!p) continue;
    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.strokeRect(px(p.x) + 1, py(p.y) + 1, size - 2, size - 2);
  }
}
