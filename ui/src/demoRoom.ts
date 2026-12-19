// A lively own room for the demo data (?mock) and the pictures in the README and guide: natural terrain, a level 7
// base with spawns, extensions in a checker of roads, storage, terminal, towers, labs, links, and creeps at work.
// Generated, not copied from any real room. The ids the mock's other answers use (harvester-1, Spawn1, Flag1, the
// source c0ffee05, …) are kept.

export const DEMO_ROOM = 'W7N7';
const ME = 'u1';
const CENTER = { x: 25, y: 25 };
const SOURCES = [
  { _id: 'c0ffee05', x: 9, y: 13 },
  { _id: 'c0ffee06', x: 41, y: 37 },
];
const CONTROLLER = { x: 13, y: 39 };
const MINERAL = { x: 40, y: 10 };

// Deterministic noise, so the room looks the same every time.
const hash = (x: number, y: number, seed: number) => {
  let n = x * 374761393 + y * 668265263 + seed * 2147483647;
  n = Math.imul(n ^ (n >>> 13), 1274126177);
  return ((n ^ (n >>> 16)) >>> 0) / 4294967296;
};
function noise(x: number, y: number, scale: number, seed: number) {
  const gx = Math.floor(x / scale), gy = Math.floor(y / scale);
  const fx = x / scale - gx, fy = y / scale - gy;
  const s = (t: number) => t * t * (3 - 2 * t);
  const a = hash(gx, gy, seed), b = hash(gx + 1, gy, seed), c = hash(gx, gy + 1, seed), d = hash(gx + 1, gy + 1, seed);
  return a + (b - a) * s(fx) + (c - a) * s(fy) + (a - b - c + d) * s(fx) * s(fy);
}

type Obj = Record<string, unknown> & { _id: string; type: string; x: number; y: number };

// What the server logs per tick for objects that act; the renderer reads these keys (null: did nothing).
const CREEP_LOG = { attacked: null, healed: null, attack: null, rangedAttack: null, rangedMassAttack: null, rangedHeal: null, harvest: null, heal: null, repair: null, build: null, say: null, upgradeController: null, reserveController: null };
const LOGS: Record<string, Record<string, null>> = { tower: { attack: null, heal: null, repair: null }, link: { transferEnergy: null }, lab: { runReaction: null, reverseReaction: null }, creep: CREEP_LOG };

/** Steps from `a` to `b`: first diagonal, then straight (a plausible road). */
function path(a: { x: number; y: number }, b: { x: number; y: number }) {
  const out: { x: number; y: number }[] = [];
  let { x, y } = a;
  while (x !== b.x || y !== b.y) {
    x += Math.sign(b.x - x);
    y += Math.sign(b.y - y);
    out.push({ x, y });
  }
  return out;
}

function build() {
  const objects: Obj[] = [];
  const taken = new Set<string>();
  const key = (x: number, y: number) => `${x},${y}`;
  let n = 0;
  const add = (type: string, x: number, y: number, more: Record<string, unknown> = {}, overlap = false) => {
    if (!overlap && taken.has(key(x, y))) return;
    if (!overlap) taken.add(key(x, y));
    objects.push({ _id: (more._id as string) ?? `demo${(n++).toString(16).padStart(4, '0')}`, type, x, y, room: DEMO_ROOM, ...(LOGS[type] ? { actionLog: LOGS[type] } : {}), ...more });
  };
  const mine = (hits: number, more: Record<string, unknown> = {}) => ({ user: ME, hits, hitsMax: hits, ...more });
  const energy = (amount: number, cap: number) => ({ store: { energy: amount }, storeCapacityResource: { energy: cap } });

  // The core: storage in the middle, spawns, towers, terminal, link and factory around it.
  add('storage', 25, 25, mine(10000, { _id: 'c0ffee10', store: { energy: 412_350, H: 15_200, O: 9_400, U: 4_100, XGH2O: 3_000, battery: 2_500, power: 820 }, storeCapacity: 1_000_000 }));
  add('spawn', 24, 24, mine(5000, { _id: 'c0ffee02', name: 'Spawn1', ...energy(300, 300) }));
  add('spawn', 26, 24, mine(5000, { name: 'Spawn2', ...energy(220, 300), spawning: { name: 'hauler-3', needTime: 150, spawnTime: 58312160 } }));
  add('terminal', 25, 27, mine(3000, { store: { energy: 48_000, H: 6_000, K: 2_000 }, storeCapacity: 300_000 }));
  add('tower', 24, 26, mine(3000, energy(840, 1000)));
  add('tower', 26, 26, mine(3000, energy(1000, 1000)));
  add('tower', 25, 23, mine(3000, energy(960, 1000)));
  add('link', 23, 25, mine(1000, energy(400, 800)));
  add('factory', 27, 25, mine(1000, { store: { energy: 5_000, battery: 600 }, storeCapacity: 50_000 }));
  for (const [x, y] of [[24, 24], [26, 24], [25, 27], [24, 26], [26, 26], [25, 23]]) {
    add('rampart', x, y, mine(3_000_000, { hitsMax: 10_000_000, isPublic: false }), true);
  }

  // Extensions and roads in a checker around the core (manhattan distance 3 to 7), roads on the cross.
  let extensions = 0;
  for (let d = 2; d <= 8; d++) {
    for (let dx = -d; dx <= d; dx++) {
      for (const dy of new Set([d - Math.abs(dx), -(d - Math.abs(dx))])) {
        const x = CENTER.x + dx, y = CENTER.y + dy;
        if (taken.has(key(x, y))) continue;
        const onCross = dx === 0 || dy === 0;
        if (!onCross && d >= 3 && (x + y) % 2 === 0 && extensions < 50) {
          add('extension', x, y, mine(1000, energy(extensions % 7 === 3 ? 60 : 200, 200)));
          extensions++;
        } else add('road', x, y, { hits: 5000, hitsMax: 5000 });
      }
    }
  }

  // Labs north-east of the core, with a road through them.
  for (const [x, y] of [[34, 17], [35, 17], [34, 19], [35, 19], [36, 18], [33, 18]]) {
    add('lab', x, y, mine(500, { store: { energy: 2000, ...(x === 34 && y === 17 ? { OH: 900 } : {}) }, storeCapacityResource: { energy: 2000 } }));
  }
  for (const [x, y] of [[34, 18], [35, 18]]) add('road', x, y, { hits: 5000, hitsMax: 5000 });

  // Sources with a container and a link, the controller with a link, the mineral with an extractor.
  SOURCES.forEach((s, i) => {
    add('source', s.x, s.y, { _id: s._id, energy: i ? 1_850 : 2_400, energyCapacity: 3000, ticksToRegeneration: 120 });
    const c = { x: s.x + (i ? -1 : 1), y: s.y + (i ? -1 : 1) };
    add('container', c.x, c.y, { hits: 250000, hitsMax: 250000, store: { energy: 1_200 }, storeCapacity: 2000 });
    add('link', s.x + (i ? -1 : 2), s.y + (i ? 0 : 1), mine(1000, energy(i ? 600 : 300, 800)));
  });
  add('controller', CONTROLLER.x, CONTROLLER.y, { _id: 'c0ffee01', user: ME, level: 7, progress: 3_120_000, progressTotal: 10_935_000, safeModeAvailable: 3, downgradeTime: 58_460_000, sign: { user: ME, text: 'A STILLSUIT demo room', time: 58_000_000, datetime: 0 } });
  add('link', CONTROLLER.x + 2, CONTROLLER.y - 2, mine(1000, energy(780, 800)));
  add('mineral', MINERAL.x, MINERAL.y, { mineralType: 'H', mineralAmount: 61_000, density: 3 });
  add('extractor', MINERAL.x, MINERAL.y, mine(500), true);
  // Seasonal servers: a terminal node in a wall tile (the room's edge is wall away from the exits).
  add('terminalNode', 49, 10, { hits: 2_000_000, hitsMax: 2_000_000, active: true });

  // Roads from the core to the sources, the controller and the mineral.
  const roadTo = (t: { x: number; y: number }) => {
    for (const p of path(CENTER, t).slice(0, -1)) if (!taken.has(key(p.x, p.y))) add('road', p.x, p.y, { hits: 5000, hitsMax: 5000 });
  };
  SOURCES.forEach(roadTo);
  roadTo({ x: CONTROLLER.x + 1, y: CONTROLLER.y - 1 });
  roadTo({ x: MINERAL.x - 1, y: MINERAL.y + 1 });

  // A construction site and a flag.
  add('constructionSite', 31, 21, { _id: 'c0ffee04', user: ME, structureType: 'road', progress: 120, progressTotal: 300 });
  add('flag', 30, 31, { _id: 'flag:Flag1', name: 'Flag1', color: 1, secondaryColor: 6 }, true);
  return { objects, taken };
}

const body = (parts: string[]) => parts.map((type) => ({ type, hits: 100 }));
const WORKER = ['work', 'work', 'work', 'work', 'work', 'carry', 'move', 'move', 'move'];
const HAULER = ['carry', 'carry', 'carry', 'carry', 'carry', 'carry', 'move', 'move', 'move'];

/** The room's objects at game time `t`: haulers walk their roads, workers work. */
export function demoState(t: number) {
  const { objects } = base();
  const creep = (name: string, _id: string, x: number, y: number, parts: string[], more: Record<string, unknown> = {}) =>
    objects.push({ _id, type: 'creep', x, y, room: DEMO_ROOM, user: ME, name, hits: parts.length * 100, hitsMax: parts.length * 100, body: body(parts), ageTime: t + 900 + _id.length * 37, store: {}, storeCapacity: 300, ...more, actionLog: { ...CREEP_LOG, ...(more.actionLog as object | undefined) } });
  const [s1, s2] = SOURCES;
  creep('harvester-1', 'c0ffee03', s1.x + 1, s1.y + 1, WORKER, { store: { energy: 40 }, actionLog: { harvest: { x: s1.x, y: s1.y } } });
  creep('harvester-2', 'demo-h2', s2.x - 1, s2.y - 1, WORKER, { actionLog: { harvest: { x: s2.x, y: s2.y } } });
  const c = CONTROLLER;
  for (const [i, [x, y]] of [[c.x + 1, c.y - 2], [c.x + 2, c.y - 1], [c.x + 1, c.y - 1]].entries()) {
    creep(`upgrader-${i + 1}`, `demo-u${i}`, x, y, WORKER, { store: { energy: 30 + i * 10 }, actionLog: { upgradeController: { x: c.x, y: c.y } } });
  }
  // Haulers go back and forth on the roads to the sources.
  [s1, s2].forEach((s, i) => {
    const way = path(CENTER, s).slice(2, -2);
    const k = (t + i * 5) % (2 * way.length);
    const at = way[k < way.length ? k : 2 * way.length - 1 - k];
    creep(`hauler-${i + 1}`, `demo-c${i}`, at.x, at.y, HAULER, { store: k < way.length ? {} : { energy: 300 } });
  });
  creep('builder-1', 'demo-b1', 30, 22, ['work', 'work', 'carry', 'carry', 'move', 'move'], { store: { energy: 80 }, actionLog: { build: { x: 31, y: 21 } } });
  // A boosted defender with one tough part shot away: shows boosts and lost parts in the body.
  creep('defender-1', 'demo-d1', 28, 24, ['tough', 'tough', 'ranged_attack', 'ranged_attack', 'heal', 'move', 'move', 'move'], {
    body: [{ type: 'tough', hits: 0, boost: 'XGHO2' }, { type: 'tough', hits: 60, boost: 'XGHO2' }, { type: 'ranged_attack', hits: 100, boost: 'KO' },
      { type: 'ranged_attack', hits: 100 }, { type: 'heal', hits: 100, boost: 'LO' }, { type: 'move', hits: 100 }, { type: 'move', hits: 100 }, { type: 'move', hits: 100 }],
    hits: 660,
  });
  // A fallen hauler, for the tombstone card and its eulogy.
  objects.push({ _id: 'demo-t1', type: 'tombstone', x: 29, y: 23, room: DEMO_ROOM, user: ME, creepId: 'demo-old', creepName: 'hauler-0',
    creepBody: HAULER, creepTicksToLive: 0, deathTime: t - 40, decayTime: t + 210, store: { energy: 150 } });
  return objects;
}

let cached: ReturnType<typeof build> | null = null;
const base = () => {
  cached ??= build();
  return { objects: [...cached.objects], taken: cached.taken };
};

/** The room's terrain, 2500 characters (0 plain, 1 wall, 2 swamp): walls and swamps by noise, plain where built. */
export function demoTerrain() {
  const { objects } = base();
  const free = new Set(objects.map((o) => `${o.x},${o.y}`));
  const nearFree = (x: number, y: number) => {
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) if (free.has(`${x + dx},${y + dy}`)) return true;
    return false;
  };
  const exits = (i: number) => (i >= 18 && i <= 24) || (i >= 31 && i <= 34);
  let out = '';
  for (let y = 0; y < 50; y++) {
    for (let x = 0; x < 50; x++) {
      const edge = x === 0 || y === 0 || x === 49 || y === 49;
      const fromCenter = Math.hypot(x - CENTER.x, y - CENTER.y);
      const wall = noise(x, y, 7, 1) * 0.75 + noise(x, y, 3, 2) * 0.25 + (edge ? 0.5 : 0) + Math.max(0, (Math.abs(x - 24.5) + Math.abs(y - 24.5) - 30) * 0.03);
      const swamp = noise(x, y, 5, 3);
      let t = '0';
      if (edge) t = exits(edge && (x === 0 || x === 49) ? y : x) ? '0' : '1';
      else if (wall > 0.63 && fromCenter > 9.5 && !nearFree(x, y)) t = '1';
      else if (swamp > 0.68 && !free.has(`${x},${y}`)) t = '2';
      out += t;
    }
  }
  return out;
}
