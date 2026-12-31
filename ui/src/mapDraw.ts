// Draws the world map on its canvas: terrain, owners, minerals, ways between rooms, traffic, and what the live rooms hold; each part
// only when it is switched on (mapLayers.ts).
import { Heat, heatColor, level as heatLevel } from './heat';
import { partOf, type Shows } from './mapLayers';
import type { MapPictures } from './mapPictures';
import { DETAIL_ROOM_SIZE, DETAIL_SIZE, INVADER, INVADER_RED, LIVE_SIZE, nameOf, parseRoom, type Info, type Layers, type MapRoom } from './mapView';
import { drawRoom, type Obj } from './roomDraw';

/** Terrain pictures only when at most this many rooms are in view. */
const MAX_TERRAIN = 1600;
/** Pixels per room from which the ways between rooms show: smaller, the strokes would only be noise. */
const EXIT_SIZE = 18;
/** Pixels per room from which the icons of mineral and sources show. */
export const ICON_SIZE = 28;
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
  shows: Shows;
  /** The rooms of the player searched for: they stand out, the rest is darker. */
  found: { rooms: Set<string>; color: string } | null;
  rooms: Map<string, MapRoom>;
  /** The newest map of each room followed live, and the objects of those followed in full. */
  live: Map<string, Layers>;
  details: Map<string, Obj[]>;
  heat: Heat;
  /** How many sources a room has; none while it is not known. */
  sourcesOf: (room: string) => number | undefined;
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
function drawLive(ctx: CanvasRenderingContext2D, size: number, X: number, Y: number, layers: Layers, shows: Shows, userColor: (id: string | undefined) => string, mineral?: string | null) {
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
  if (shows.roads) {
    cell('w', 0);
    ctx.globalAlpha = 0.6;
    cell('r', t * 0.3);
    ctx.globalAlpha = 1;
  }
  if (shows.places) for (const k of ['k', 'pb', 'p']) cell(k, t * 0.1);
  for (const [k, on] of [['s', shows.sources], ['m', shows.minerals]] as const) if (on && layers[k]) dot(layers[k], (k === 'm' && mineral && MINERAL_COLOR[mineral]) || LIVE_COLOR[k], Math.max(1.5, t * 0.45));
  if (shows.places && layers.c) {
    ctx.strokeStyle = LIVE_COLOR.c;
    ctx.lineWidth = Math.max(1, t * 0.15);
    for (const [x, y] of layers.c) {
      ctx.beginPath();
      ctx.arc(X + (x + 0.5) * t, Y + (y + 0.5) * t, t * 0.6, 0, Math.PI * 2);
      ctx.stroke();
    }
  }
  if (!shows.units) return;
  // Players last: a dot per tile of their creeps and structures, a dark rim to stand out on any ground.
  for (const [k, cells] of Object.entries(layers)) {
    if (k in LIVE_COLOR) continue;
    dot(cells, 'rgba(0,0,0,0.55)', Math.max(1.6, t * 0.5));
    dot(cells, userColor(k), Math.max(1.1, t * 0.38));
  }
}

/** The controller's level: in the middle of the room, or, when that shows what stands there, in the top right corner. */
function drawLevel(ctx: CanvasRenderingContext2D, level: number, X: number, Y: number, size: number, corner: boolean) {
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  if (!corner) {
    ctx.fillStyle = '#fff';
    ctx.font = `600 ${Math.min(16, size / 3)}px system-ui, sans-serif`;
    ctx.fillText(String(level), X + size / 2, Y + size / 2);
    return;
  }
  const d = Math.min(22, size / 5);
  ctx.fillStyle = 'rgba(13,14,16,0.8)';
  ctx.beginPath();
  ctx.roundRect(X + size - d - 4, Y + 4, d, d, d / 4);
  ctx.fill();
  ctx.fillStyle = '#fff';
  ctx.font = `700 ${(d * 0.72).toFixed(1)}px system-ui, sans-serif`;
  ctx.fillText(String(level), X + size - d / 2 - 4, Y + 4 + d * 0.54);
}

const iconRadius = (size: number) => Math.min(12, size / 5.5);
const iconGap = (size: number) => (size < 48 ? 1.5 : 4);

/** The room's mineral in the bottom right corner: the letter in a ring, both in the mineral's colour, as in the game. */
function drawMineral(ctx: CanvasRenderingContext2D, mineral: string, X: number, Y: number, size: number) {
  const rad = iconRadius(size);
  const gap = iconGap(size);
  const [x, y] = [X + size - rad - gap, Y + size - rad - gap];
  const color = MINERAL_COLOR[mineral] ?? '#fff';
  ctx.fillStyle = 'rgba(13,14,16,0.85)';
  ctx.strokeStyle = color;
  ctx.lineWidth = Math.max(1, rad * 0.18);
  ctx.beginPath();
  ctx.arc(x, y, rad - ctx.lineWidth / 2, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = color;
  ctx.font = `700 ${(rad * 1.25).toFixed(1)}px system-ui, sans-serif`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(mineral, x, y + rad * 0.08);
}

/** How many sources the room has, in the bottom left corner: the number on a yellow source. */
function drawSources(ctx: CanvasRenderingContext2D, n: number, X: number, Y: number, size: number) {
  const rad = iconRadius(size);
  const gap = iconGap(size);
  const [x, y] = [X + rad + gap, Y + size - rad - gap];
  const side = rad * 1.8;
  ctx.beginPath();
  ctx.roundRect(x - side / 2, y - side / 2, side, side, side * 0.28);
  ctx.fillStyle = LIVE_COLOR.s;
  ctx.fill();
  ctx.strokeStyle = 'rgba(13,14,16,0.85)';
  ctx.lineWidth = Math.max(1, rad * 0.18);
  ctx.stroke();
  ctx.fillStyle = '#1b1a10';
  ctx.font = `800 ${(rad * 1.35).toFixed(1)}px system-ui, sans-serif`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(String(n), x, y + rad * 0.08);
}

/** A stroke over the border of every two rooms with a way between them: one in the middle from afar, else at each opening. */
function drawExits(ctx: CanvasRenderingContext2D, m: MapPicture, v: ReturnType<typeof viewOf>, px: (x: number) => number, py: (y: number) => number) {
  const { size } = m;
  const close = size >= LIVE_SIZE;
  const t = size / 50;
  const reach = close ? Math.max(4, 1.6 * t) : Math.max(2, size * 0.13);
  const there = (x: number, y: number) => m.inWorld(x, y) && m.rooms.get(nameOf(x, y))?.exists !== false;
  ctx.beginPath();
  for (let y = v.y0 - 1; y < v.y1; y++)
    for (let x = v.x0 - 1; x < v.x1; x++) {
      if (!there(x, y)) continue;
      const ways = m.pictures.exits(nameOf(x, y));
      if (!ways) continue;
      if (ways.east.length && there(x + 1, y))
        for (const i of close ? ways.east : [25]) {
          ctx.moveTo(px(x + 1) - reach, py(y) + i * t);
          ctx.lineTo(px(x + 1) + reach, py(y) + i * t);
        }
      if (ways.south.length && there(x, y + 1))
        for (const i of close ? ways.south : [25]) {
          ctx.moveTo(px(x) + i * t, py(y + 1) - reach);
          ctx.lineTo(px(x) + i * t, py(y + 1) + reach);
        }
    }
  ctx.lineCap = 'round';
  // A dark rim, so the stroke shows on any player's colour.
  const wide = Math.min(4, Math.max(1.2, size * 0.04));
  ctx.strokeStyle = 'rgba(0,0,0,0.4)';
  ctx.lineWidth = wide + 1.5;
  ctx.stroke();
  ctx.strokeStyle = 'rgba(205,212,222,0.6)';
  ctx.lineWidth = wide;
  ctx.stroke();
  ctx.lineCap = 'butt';
}

/** Darkens all but the rooms searched for and frames those; from afar they are at least 10 px. */
function drawFound(ctx: CanvasRenderingContext2D, m: MapPicture, px: (x: number) => number, py: (y: number) => number) {
  if (!m.found) return;
  const { size } = m;
  const at = [...m.found.rooms].map(parseRoom).filter((p) => p != null);
  ctx.beginPath();
  ctx.rect(0, 0, m.w, m.h);
  for (const p of at) ctx.rect(px(p.x), py(p.y), size, size);
  ctx.fillStyle = 'rgba(8,9,11,0.55)';
  ctx.fill('evenodd');
  const side = Math.max(10, size);
  for (const p of at) {
    const X = px(p.x) + (size - side) / 2;
    const Y = py(p.y) + (size - side) / 2;
    // From afar, or where the owners are not read yet, in the player's colour.
    if (size < 24 || !m.rooms.has(nameOf(p.x, p.y))) {
      ctx.globalAlpha = size < 24 ? 1 : 0.5;
      ctx.fillStyle = m.found.color;
      ctx.fillRect(X, Y, side, side);
      ctx.globalAlpha = 1;
    }
    ctx.strokeStyle = '#fff';
    ctx.lineWidth = size < 24 ? 1.5 : 3;
    ctx.strokeRect(X, Y, side, side);
  }
}

export function drawMap(ctx: CanvasRenderingContext2D, dpr: number, m: MapPicture) {
  const { w, h, cx, cy, size, info, shows, rooms, live, details, heat, pictures, inWorld, ownerColor, userColor } = m;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = '#0d0e10';
  ctx.fillRect(0, 0, w, h);
  const v = viewOf(m);
  const few = (v.x1 - v.x0) * (v.y1 - v.y0) <= MAX_TERRAIN;
  const showPics = shows.terrain && few;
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
      const drawn = shows.terrain && size >= DETAIL_SIZE ? pictures.close(room, scale) : null;
      const img = showPics && !drawn ? pictures.terrain(room) : null;
      if (drawn) ctx.drawImage(drawn, X, Y, size, size);
      else if (img) ctx.drawImage(img, X, Y, size, size);
      else {
        // Without terrain, highways (every tenth room: W0, W10, … E0, E10, …) are lighter.
        ctx.fillStyle = (x < 0 ? -x - 1 : x) % 10 === 0 || (y < 0 ? -y - 1 : y) % 10 === 0 ? '#383c44' : '#2a2d33';
        ctx.fillRect(X, Y, size, size);
      }
      const owner = r?.owner ?? (own.has(room) ? info.username : null);
      const lm = live.get(room);
      const objs = size >= DETAIL_ROOM_SIZE ? details.get(room) : undefined;
      const reserved = (r?.level ?? 1) === 0;
      if (owner && shows.owners) {
        const col = ownerColor(owner);
        // Faint when the room is live: its contents tell more than the colour.
        ctx.globalAlpha = (reserved ? 0.22 : 0.5) * (objs ? 0.12 : lm ? 0.35 : 1);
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
      } else if (!owner && shows.zones && r && (r.novice || r.respawn)) {
        ctx.globalAlpha = 0.18;
        ctx.fillStyle = r.novice ? '#4cc38a' : '#64b5f6';
        ctx.fillRect(X, Y, size, size);
        ctx.globalAlpha = 1;
      }
      // The player's badge in the corner when the rooms are big enough.
      if (owner && owner !== INVADER && shows.badges && size >= 48) {
        const b = pictures.badge(owner);
        // A third of the room from afar, never more than 40 px close up, where it would hide the room.
        const bs = Math.round(Math.min(size / 3.2, 40));
        if (b) ctx.drawImage(b, X + 4, Y + 4, bs, bs);
      }
      if (objs) {
        const creepsAt = lm ? Object.fromEntries(Object.entries(lm).filter(([k]) => !(k in LIVE_COLOR))) : undefined;
        drawRoom({ ctx, X, Y, t: size / 50, color: userColor }, objs, creepsAt, (type) => shows[partOf(type)]);
      } else if (lm) drawLive(ctx, size, X, Y, lm, shows, userColor, r?.mineral);
      if (shows.traffic) drawHeat(ctx, heat, size, room, X, Y, heatMax);
      if (owner && shows.levels && r?.level && size >= 22) drawLevel(ctx, r.level, X, Y, size, !!lm);
      if (shows.minerals && r?.mineral && size >= ICON_SIZE) drawMineral(ctx, r.mineral, X, Y, size);
      const sources = shows.sources && size >= ICON_SIZE ? m.sourcesOf(room) : 0;
      if (sources) drawSources(ctx, sources, X, Y, size);
      if (shows.names && size >= 44) {
        ctx.font = `600 ${Math.min(13, size / 5).toFixed(1)}px system-ui, sans-serif`;
        ctx.textAlign = 'left';
        ctx.textBaseline = 'bottom';
        ctx.lineWidth = 3;
        ctx.strokeStyle = 'rgba(0,0,0,0.6)';
        // Above the sources, when they are there.
        const low = Y + size - 3 - (sources ? 2 * iconRadius(size) + 3 : 0);
        ctx.strokeText(room, X + 4, low);
        ctx.fillStyle = 'rgba(255,255,255,0.85)';
        ctx.fillText(room, X + 4, low);
      }
    }
  }
  // Room lines when big enough (the highways are tinted above).
  if (shows.grid && size >= 14) {
    ctx.lineWidth = 1;
    // Fainter from afar, where there are many of them.
    ctx.strokeStyle = `rgba(255,255,255,${Math.min(0.24, 0.05 + size / 250).toFixed(2)})`;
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
  if (shows.exits && size >= EXIT_SIZE && few) drawExits(ctx, m, v, px, py);
  drawFound(ctx, m, px, py);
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
