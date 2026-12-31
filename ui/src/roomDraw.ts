// A room's objects on the world map, drawn close up: each kind in a shape of its own, after the game's client
// (a spawn's ring and energy, an extension's dot, a tower's barrel, a creep's body ring, a controller's level), in
// plain 2D canvas, so a whole screen of rooms draws in one pass.
//
// The objects come slimmed from the room's full channel (livemap::slim in Rust): type, x, y, user, hits, hitsMax and
// per kind body (part types, dead ones with a leading "-"), stored / capacity, level, energy, mineralType,
// structureType. Creeps also come, more often, from the map channel as bare tiles; `creepsAt` draws those.

export type Obj = {
  type: string;
  x: number;
  y: number;
  user?: string;
  hits?: number;
  hitsMax?: number;
  body?: string[];
  stored?: number;
  capacity?: number;
  level?: number;
  energy?: number;
  energyCapacity?: number;
  mineralType?: string;
  structureType?: string;
  depositType?: string;
  progress?: number;
  progressTotal?: number;
  name?: string;
};

/** Body part colours, as the client draws them. */
export const PART: Record<string, string> = {
  move: '#a9b7c6',
  work: '#ffe56d',
  carry: '#777777',
  attack: '#f93842',
  ranged_attack: '#5d80b2',
  heal: '#65fd62',
  claim: '#b99cfb',
  tough: '#e8e8e8',
};
export const ENERGY = '#ffe56d';
const DARK = '#181a1e';
const LINE = '#c9ccd1';
const MINERAL: Record<string, string> = { H: '#cccccc', O: '#cccccc', U: '#48c5e5', L: '#24d490', K: '#9370ff', Z: '#fdd388', X: '#ff7a7a' };

/** Kinds that sit under everything else, kinds that are not structures of a player. */
const GROUND = new Set(['road', 'constructedWall']);
const MOBILE = new Set(['creep', 'powerCreep']);

export type Ctx = {
  ctx: CanvasRenderingContext2D;
  /** The room's top left corner on the canvas and pixels per tile. */
  X: number;
  Y: number;
  t: number;
  /** A user id's colour. */
  color: (user: string | undefined) => string;
};

const frac = (a: number | undefined, b: number | undefined) => (a && b ? Math.max(0, Math.min(1, a / b)) : 0);

function circle(c: Ctx, x: number, y: number, r: number, fill?: string, stroke?: string, lw = 0.08) {
  const { ctx, X, Y, t } = c;
  ctx.beginPath();
  ctx.arc(X + (x + 0.5) * t, Y + (y + 0.5) * t, r * t, 0, Math.PI * 2);
  if (fill) {
    ctx.fillStyle = fill;
    ctx.fill();
  }
  if (stroke) {
    ctx.strokeStyle = stroke;
    ctx.lineWidth = Math.max(1, lw * t);
    ctx.stroke();
  }
}

function box(c: Ctx, x: number, y: number, w: number, h: number, r: number, fill?: string, stroke?: string, lw = 0.08) {
  const { ctx, X, Y, t } = c;
  ctx.beginPath();
  ctx.roundRect(X + (x + 0.5 - w / 2) * t, Y + (y + 0.5 - h / 2) * t, w * t, h * t, r * t);
  if (fill) {
    ctx.fillStyle = fill;
    ctx.fill();
  }
  if (stroke) {
    ctx.strokeStyle = stroke;
    ctx.lineWidth = Math.max(1, lw * t);
    ctx.stroke();
  }
}

function diamond(c: Ctx, x: number, y: number, r: number, fill?: string, stroke?: string) {
  const { ctx, X, Y, t } = c;
  const cx = X + (x + 0.5) * t;
  const cy = Y + (y + 0.5) * t;
  ctx.beginPath();
  ctx.moveTo(cx, cy - r * t);
  ctx.lineTo(cx + r * t, cy);
  ctx.lineTo(cx, cy + r * t);
  ctx.lineTo(cx - r * t, cy);
  ctx.closePath();
  if (fill) {
    ctx.fillStyle = fill;
    ctx.fill();
  }
  if (stroke) {
    ctx.strokeStyle = stroke;
    ctx.lineWidth = Math.max(1, 0.08 * t);
    ctx.stroke();
  }
}

/** Roads as the client draws them: a dot per tile and a band to each neighbouring road. */
function roads(c: Ctx, list: Obj[]) {
  const { ctx, X, Y, t } = c;
  const at = new Set(list.map((o) => o.y * 50 + o.x));
  ctx.strokeStyle = ctx.fillStyle = '#5d636c';
  ctx.lineWidth = Math.max(1, 0.3 * t);
  ctx.lineCap = 'round';
  ctx.beginPath();
  for (const o of list) {
    const px = X + (o.x + 0.5) * t;
    const py = Y + (o.y + 0.5) * t;
    ctx.moveTo(px, py);
    ctx.lineTo(px, py);
    // Each pair once: to the east, the south and both southern diagonals.
    for (const [dx, dy] of [[1, 0], [0, 1], [1, 1], [-1, 1]]) {
      if (!at.has((o.y + dy) * 50 + o.x + dx)) continue;
      ctx.moveTo(px, py);
      ctx.lineTo(px + dx * t, py + dy * t);
    }
  }
  ctx.stroke();
  ctx.lineCap = 'butt';
}

/** A creep: a dark disc with its owner's rim and its body as a ring of parts (unknown body: the rim alone). */
export function creep(c: Ctx, x: number, y: number, user: string | undefined, body?: string[]) {
  const { ctx, X, Y, t } = c;
  const cx = X + (x + 0.5) * t;
  const cy = Y + (y + 0.5) * t;
  circle(c, x, y, 0.42, DARK, c.color(user), 0.1);
  if (!body?.length || t < 8) return;
  // The parts around the creep, a slice each, from the top clockwise; dead parts faint.
  const step = (Math.PI * 2) / body.length;
  ctx.lineWidth = 0.12 * t;
  body.forEach((p, i) => {
    const dead = p.startsWith('-');
    ctx.strokeStyle = PART[dead ? p.slice(1) : p] ?? '#888';
    ctx.globalAlpha = dead ? 0.25 : 1;
    ctx.beginPath();
    ctx.arc(cx, cy, 0.28 * t, -Math.PI / 2 + i * step, -Math.PI / 2 + (i + 1) * step);
    ctx.stroke();
  });
  ctx.globalAlpha = 1;
}

function one(c: Ctx, o: Obj) {
  const { ctx, X, Y, t } = c;
  const own = c.color(o.user);
  switch (o.type) {
    case 'constructedWall':
      box(c, o.x, o.y, 0.96, 0.96, 0.12, '#2b2f35', '#6b717a', 0.06);
      break;
    case 'rampart':
      ctx.globalAlpha = 0.28;
      box(c, o.x, o.y, 1, 1, 0.2, own);
      ctx.globalAlpha = 0.75;
      box(c, o.x, o.y, 0.92, 0.92, 0.2, undefined, own, 0.08);
      ctx.globalAlpha = 1;
      break;
    case 'spawn':
      circle(c, o.x, o.y, 0.7, DARK, LINE, 0.1);
      circle(c, o.x, o.y, 0.5 * Math.sqrt(frac(o.stored, o.capacity ?? 300)), ENERGY);
      circle(c, o.x, o.y, 0.58, undefined, own, 0.07);
      break;
    case 'extension':
      circle(c, o.x, o.y, 0.34, DARK, LINE, 0.07);
      circle(c, o.x, o.y, 0.24 * Math.sqrt(frac(o.stored, o.capacity)), ENERGY);
      break;
    case 'tower':
      circle(c, o.x, o.y, 0.48, DARK, LINE, 0.08);
      box(c, o.x, o.y + 0.22, 0.44, 0.12 * Math.max(0.15, frac(o.stored, o.capacity ?? 1000)) + 0.02, 0.02, ENERGY);
      box(c, o.x, o.y - 0.2, 0.16, 0.5, 0.05, '#8d939b');
      circle(c, o.x, o.y, 0.2, '#41464d', own, 0.06);
      break;
    case 'storage': {
      box(c, o.x, o.y, 0.85, 1.05, 0.12, DARK, LINE, 0.08);
      const f = frac(o.stored, o.capacity ?? 1e6);
      if (f > 0) {
        const h = 0.85 * f;
        ctx.fillStyle = ENERGY;
        ctx.fillRect(X + (o.x + 0.5 - 0.32) * t, Y + (o.y + 0.5 + 0.42 - h) * t, 0.64 * t, h * t);
      }
      break;
    }
    case 'terminal':
      diamond(c, o.x, o.y, 0.62, DARK, LINE);
      box(c, o.x, o.y, 0.36, 0.36, 0.04, '#5d636c');
      box(c, o.x, o.y, 0.36 * Math.sqrt(frac(o.stored, o.capacity ?? 3e5)), 0.36 * Math.sqrt(frac(o.stored, o.capacity ?? 3e5)), 0.04, ENERGY);
      break;
    case 'link':
      diamond(c, o.x, o.y, 0.38, DARK, LINE);
      diamond(c, o.x, o.y, 0.24 * Math.sqrt(frac(o.stored, o.capacity ?? 800)), ENERGY);
      break;
    case 'lab':
      circle(c, o.x, o.y - 0.08, 0.4, DARK, LINE, 0.07);
      box(c, o.x, o.y + 0.3, 0.7, 0.22, 0.05, '#5d636c');
      circle(c, o.x, o.y - 0.08, 0.26 * Math.sqrt(frac(o.stored, 5000)), o.mineralType ? MINERAL[o.mineralType[0]] ?? '#ccc' : '#ccc');
      break;
    case 'container':
      box(c, o.x, o.y, 0.5, 0.62, 0.05, DARK, LINE, 0.06);
      if (o.stored) box(c, o.x, o.y + 0.25 - 0.25 * frac(o.stored, o.capacity ?? 2000), 0.38, 0.5 * frac(o.stored, o.capacity ?? 2000), 0.02, ENERGY);
      break;
    case 'factory':
      box(c, o.x, o.y, 0.9, 0.9, 0.3, DARK, LINE, 0.08);
      circle(c, o.x, o.y, 0.18, '#5d636c');
      break;
    case 'powerSpawn':
      circle(c, o.x, o.y, 0.7, DARK, '#f41f33', 0.1);
      circle(c, o.x, o.y, 0.35 * Math.sqrt(frac(o.stored, o.capacity ?? 5100)), ENERGY);
      break;
    case 'nuker':
      ctx.beginPath();
      ctx.moveTo(X + (o.x + 0.5) * t, Y + (o.y - 0.25) * t);
      ctx.lineTo(X + (o.x + 1.3) * t, Y + (o.y + 1.2) * t);
      ctx.lineTo(X + (o.x - 0.3) * t, Y + (o.y + 1.2) * t);
      ctx.closePath();
      ctx.fillStyle = DARK;
      ctx.fill();
      ctx.strokeStyle = LINE;
      ctx.lineWidth = Math.max(1, 0.08 * t);
      ctx.stroke();
      break;
    case 'observer':
      circle(c, o.x, o.y, 0.42, DARK, LINE, 0.07);
      circle(c, o.x + 0.1, o.y, 0.16, '#8fd3ff');
      break;
    case 'extractor':
      circle(c, o.x, o.y, 0.66, undefined, own, 0.12);
      break;
    case 'controller': {
      circle(c, o.x, o.y, 0.75, DARK, LINE, 0.08);
      // Eight slices, as many lit as the level.
      const cx = X + (o.x + 0.5) * t;
      const cy = Y + (o.y + 0.5) * t;
      for (let i = 0; i < 8; i++) {
        ctx.beginPath();
        ctx.moveTo(cx, cy);
        ctx.arc(cx, cy, 0.6 * t, -Math.PI / 2 + (i * Math.PI) / 4 + 0.06, -Math.PI / 2 + ((i + 1) * Math.PI) / 4 - 0.06);
        ctx.closePath();
        ctx.fillStyle = i < (o.level ?? 0) ? own : '#2b2f35';
        ctx.fill();
      }
      circle(c, o.x, o.y, 0.3, DARK);
      break;
    }
    case 'source': {
      const f = frac(o.energy, o.energyCapacity ?? 3000);
      box(c, o.x, o.y, 0.8, 0.8, 0.18, '#3a3a22', ENERGY, 0.07);
      box(c, o.x, o.y, 0.62 * Math.sqrt(f), 0.62 * Math.sqrt(f), 0.12, ENERGY);
      break;
    }
    case 'mineral': {
      const col = MINERAL[o.mineralType ?? ''] ?? '#cccccc';
      circle(c, o.x, o.y, 0.5, DARK, col, 0.1);
      if (t >= 14 && o.mineralType) {
        ctx.fillStyle = col;
        ctx.font = `700 ${Math.round(0.55 * t)}px system-ui, sans-serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(o.mineralType, X + (o.x + 0.5) * t, Y + (o.y + 0.55) * t);
      }
      break;
    }
    case 'deposit':
      diamond(c, o.x, o.y, 0.55, '#33373d', '#9aa0a8');
      break;
    case 'keeperLair':
      box(c, o.x, o.y, 0.9, 0.9, 0.15, '#2a1212', '#b02020', 0.1);
      break;
    case 'invaderCore':
      diamond(c, o.x, o.y, 0.8, '#2a1212', '#e53935');
      break;
    case 'portal':
      circle(c, o.x, o.y, 0.48, '#123447', '#7be0ff', 0.1);
      circle(c, o.x, o.y, 0.22, undefined, '#7be0ff', 0.08);
      break;
    case 'powerBank':
      box(c, o.x, o.y, 0.85, 0.85, 0.1, '#3a1010', '#f41f33', 0.1);
      break;
    case 'constructionSite':
      ctx.setLineDash([Math.max(1, 0.12 * t), Math.max(1, 0.1 * t)]);
      circle(c, o.x, o.y, 0.36, undefined, own, 0.08);
      ctx.setLineDash([]);
      circle(c, o.x, o.y, 0.36 * frac(o.progress, o.progressTotal), own);
      break;
    case 'tombstone':
    case 'ruin':
      box(c, o.x, o.y, 0.42, 0.5, 0.12, '#30333a', '#7a8089', 0.05);
      break;
    case 'energy':
    case 'resource':
      circle(c, o.x, o.y, 0.12 + 0.18 * Math.min(1, (o.energy ?? 100) / 1000), ENERGY);
      break;
    case 'creep':
      creep(c, o.x, o.y, o.user, o.body);
      break;
    case 'powerCreep':
      circle(c, o.x, o.y, 0.45, DARK, own, 0.12);
      diamond(c, o.x, o.y, 0.22, '#f41f33');
      break;
    default:
      circle(c, o.x, o.y, 0.3, DARK, LINE, 0.06);
  }
}

/**
 * Draws a room's objects. `creepsAt`: the map channel's newer tiles of each user, when there are any; the creeps are
 * then drawn there (with the body of the creep the full channel last saw on that tile), not where the full channel,
 * which a busy server sends less often, last saw them. `shown`: which kinds are drawn at all; the hidden ones still
 * tell that a tile holds no creep.
 */
export function drawRoom(c: Ctx, objects: Obj[], creepsAt?: Record<string, [number, number][]>, shown: (type: string) => boolean = () => true) {
  const draw = (o: Obj) => { if (shown(o.type)) one(c, o); };
  const roadList = objects.filter((o) => o.type === 'road');
  if (roadList.length && shown('road')) roads(c, roadList);
  for (const o of objects) if (o.type === 'constructedWall') draw(o);
  const rest = objects.filter((o) => !GROUND.has(o.type) && !MOBILE.has(o.type));
  // Ground things first, then structures, ramparts over them, creeps on top.
  for (const o of rest) if (o.type !== 'rampart') draw(o);
  for (const o of rest) if (o.type === 'rampart') draw(o);
  if (!creepsAt) {
    for (const o of objects) if (MOBILE.has(o.type)) draw(o);
    return;
  }
  for (const o of objects) if (o.type === 'powerCreep') draw(o);
  if (!shown('creep')) return;
  // A user's tiles minus where their structures stand are their creeps.
  const built = new Set([...rest, ...objects.filter((o) => o.type === 'powerCreep')].filter((o) => o.user).map((o) => `${o.user}|${o.x},${o.y}`));
  const bodies = new Map(objects.filter((o) => o.type === 'creep').map((o) => [`${o.user}|${o.x},${o.y}`, o.body]));
  for (const [user, cells] of Object.entries(creepsAt))
    for (const [x, y] of cells) {
      const k = `${user}|${x},${y}`;
      if (!built.has(k)) creep(c, x, y, user, bodies.get(k));
    }
}
