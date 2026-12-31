// What the room view shows about a clicked tile, like the Screeps client's side panel: one card per object with its
// owner, hits, store, timers and, for creeps, the body. Values come from the room state the server sends; times
// are counted in ticks from the room's game time.

import { bio, eulogy, type Texts } from './personality';

/** Energy a controller needs at each level to reach the next one (servers do not send it with the controller). */
const LEVEL_POINTS = [0, 200, 45_000, 135_000, 405_000, 1_215_000, 3_645_000, 10_935_000];

/** Creep personalities: off (null), or on with the bot's own texts if it has any. */
export type Persona = { texts: Texts | null } | null;

const PWR_OPERATE_FACTORY = 19;

export type Obj = { _id: string; type: string; x: number; y: number; [k: string]: any };
export type Users = Record<string, { username?: string; [k: string]: unknown }>;
export type Row = [label: string, value: string];
export type Held = { res: string; amount: number };
export type Card = {
  title: string; kind: string; rows: Row[]; more: Row[];
  body?: { part: string; count: number; boosted: number }[];
  /** The body part by part, in its order (as the official client draws it): type, boost (compound) and hits. */
  parts?: { part: string; boost: string | null; hits: number }[];
  /** Resources held (store, mineral, dropped resource), biggest first; shown with the game's icons. */
  store?: Held[];
  /** A made-up character (creeps) or last words (tombstones): see personality.ts. */
  bio?: { line: string; says?: string };
  /** A power creep: its name (one per player) and its player, for the link to its powers. */
  powerCreep?: { name: string; user: string };
};

// Full names for the icons' tooltips. Compounds follow the game's naming; commodities are their id in words.
const BASE: Record<string, string> = { H: 'Hydrogen', O: 'Oxygen', U: 'Utrium', L: 'Lemergium', K: 'Keanium', Z: 'Zynthium',
  X: 'Catalyst', G: 'Ghodium', OH: 'Hydroxide', ZK: 'Zynthium keanite', UL: 'Utrium lemergite' };
const METAL: Record<string, string> = { U: 'Utrium', K: 'Keanium', L: 'Lemergium', Z: 'Zynthium', G: 'Ghodium' };
const BARS: Record<string, string> = { reductant: 'Reductant (hydrogen bar)', oxidant: 'Oxidant (oxygen bar)',
  purifier: 'Purifier (catalyst bar)', ghodium_melt: 'Ghodium melt', ops: 'Ops' };

// Groups and their order, as the game lists resources: energy first, then minerals by tier, then commodities.
const METALS = ['U', 'K', 'L', 'Z', 'G'];
const T1 = ['OH', 'ZK', 'UL', ...METALS.flatMap((m) => [`${m}H`, `${m}O`])];
const T2 = METALS.flatMap((m) => [`${m}H2O`, `${m}HO2`]);
const GROUPS: { label: string; order: string[] }[] = [
  { label: 'Energy', order: ['energy', 'power', 'ops'] },
  { label: 'Minerals', order: ['H', 'O', 'U', 'L', 'K', 'Z', 'X', 'G'] },
  { label: 'Compounds', order: T1 },
  { label: 'Acids and alkalides', order: T2 },
  { label: 'Catalyzed', order: T2.map((c) => `X${c}`) },
  { label: 'Bars', order: ['utrium_bar', 'lemergium_bar', 'zynthium_bar', 'keanium_bar', 'ghodium_melt', 'oxidant', 'reductant', 'purifier', 'battery'] },
  { label: 'Commodities', order: ['silicon', 'metal', 'biomass', 'mist',
    'wire', 'switch', 'transistor', 'microchip', 'circuit', 'device',
    'cell', 'phlegm', 'tissue', 'muscle', 'organoid', 'organism',
    'alloy', 'tube', 'fixtures', 'frame', 'hydraulics', 'machine',
    'condensate', 'concentrate', 'extract', 'spirit', 'emanation', 'essence',
    'composite', 'crystal', 'liquid'] },
];

/** Resources in the game's order, in groups; anything unknown goes last ("Other"), by name. */
export function groupStore(held: Held[]): { label: string; items: Held[] }[] {
  const out: { label: string; items: Held[] }[] = [];
  const placed = new Set<string>();
  for (const g of GROUPS) {
    const items = g.order.map((res) => held.find((h) => h.res === res)).filter((h): h is Held => !!h);
    items.forEach((h) => placed.add(h.res));
    if (items.length) out.push({ label: g.label, items });
  }
  const rest = held.filter((h) => !placed.has(h.res)).sort((a, b) => a.res.localeCompare(b.res));
  if (rest.length) out.push({ label: 'Other', items: rest });
  return out;
}

export function resourceName(code: string): string {
  if (BASE[code]) return BASE[code];
  if (BARS[code]) return BARS[code];
  const m = code.match(/^(X?)([UKLZG])(H|O|H2O|HO2)$/);
  if (m) {
    const kind = { H: 'hydride', O: 'oxide', H2O: 'acid', HO2: 'alkalide' }[m[3]]!;
    return `${m[1] ? 'Catalyzed ' + METAL[m[2]].toLowerCase() : METAL[m[2]]} ${kind}`;
  }
  return code.charAt(0).toUpperCase() + code.slice(1).replace(/_/g, ' ');
}

const NAMES: Record<string, string> = {
  constructedWall: 'Wall', constructionSite: 'Construction site', powerSpawn: 'Power spawn', powerBank: 'Power bank',
  powerCreep: 'Power creep', invaderCore: 'Invader core', keeperLair: 'Keeper lair', resource: 'Dropped resource',
  terminalNode: 'Terminal node',
};
const NPC: Record<string, string> = { '2': 'Invader', '3': 'Source Keeper' };
// Fields shown in their own rows (or not at all); everything else simple goes into "more". `$loki` and `meta` are the
// private server's database (LokiJS) bookkeeping, not game data.
const HANDLED = new Set(['_id', '$loki', 'type', 'x', 'y', 'room', 'user', 'name', 'hits', 'hitsMax', 'store', 'storeCapacity',
  'storeCapacityResource', 'body', 'ageTime', 'fatigue', 'spawning', 'level', 'progress', 'progressTotal', 'downgradeTime',
  'reservation', 'safeMode', 'safeModeAvailable', 'safeModeCooldown', 'sign', 'energy', 'energyCapacity',
  'nextRegenerationTime', 'mineralType', 'mineralAmount', 'density', 'decayTime', 'nextDecayTime', 'cooldownTime',
  'cooldown', 'isPublic', 'active', 'structureType', 'resourceType', 'amount', 'actionLog', 'meta', 'notifyWhenAttacked',
  'invaderHarvested', 'deathTime', 'destroyTime', 'creepName', 'creepBody', 'creepTicksToLive', 'creepSaying',
  'memory_move', 'memory_sourceId', 'spawnTime', 'depositType', 'harvested', 'lastCooldown', 'upgradeBlocked',
  'isPowerEnabled', 'effects', 'ticksToLive', 'saying', 'interRoom', 'powers', 'className', 'shard', 'ops',
  'ticksToRegeneration', 'off', 'creepId', 'strongholdId', 'strongholdBehavior', 'templateName', 'deployTime',
  'nextExpandTime', 'nextSpawnTime', 'destination', 'unstableDate', 'observeRoom', 'launchRoomName', 'landTime',
  'structure', 'power', 'isPowerEnabled', 'spawnCooldownTime', 'deleteTime', 'send', 'datetime']);
// Other objects' ids (`…Id`) are noise next to the card's own ID; other fields get words for names, and absolute
// game times (`…Time`) become ticks from now.
const words = (k: string) => {
  const w = k.replace(/^memory_/, '').replace(/([a-z])([A-Z])/g, '$1 $2').replace(/_/g, ' ').toLowerCase();
  return w.charAt(0).toUpperCase() + w.slice(1);
};

const title = (s: string) => NAMES[s] ?? s.charAt(0).toUpperCase() + s.slice(1);
const short = (v: number, unit: number, suffix: string) => `${+(v / unit).toFixed(Math.abs(v) >= unit * 100 ? 0 : 1)}${suffix}`;
export const n = (v: number) => (Math.abs(v) >= 1e6 ? short(v, 1e6, 'M') : Math.abs(v) >= 1e4 ? short(v, 1e3, 'k') : String(Math.round(v)));
const ticks = (t: number) => (t > 1 ? `${n(t)} ticks` : t === 1 ? '1 tick' : 'now');

function storeOf(o: Obj): { rows: Row[]; held: Held[] } {
  const store: Record<string, number> = o.store ?? {};
  const held = Object.entries(store).filter(([, v]) => v > 0).sort((a, b) => b[1] - a[1]).map(([res, amount]) => ({ res, amount }));
  const cap = o.storeCapacity ?? (o.storeCapacityResource ? Object.values(o.storeCapacityResource as Record<string, number>).reduce((a, b) => a + b, 0) : null);
  if (!held.length && !cap) return { rows: [], held };
  const total = held.reduce((a, h) => a + h.amount, 0);
  return { rows: [['Store', cap ? `${n(total)} / ${n(cap)}` : n(total)]], held };
}

/** The game's flag colours, 1 to 10. */
export const FLAG_COLORS: [string, string][] = [
  ['red', '#f44336'], ['purple', '#9c27b0'], ['blue', '#2196f3'], ['cyan', '#00bcd4'], ['green', '#4caf50'],
  ['yellow', '#ffeb3b'], ['orange', '#ff9800'], ['brown', '#795548'], ['grey', '#9e9e9e'], ['white', '#ffffff'],
];

export function describe(o: Obj, users: Users, gameTime: number | null, persona: Persona = { texts: null }): Card {
  if (o.type === 'flag') {
    const c = (i: unknown) => FLAG_COLORS[Number(i) - 1]?.[0] ?? String(i);
    return { title: String(o.name ?? 'Flag'), kind: 'Flag', rows: [['Colours', `${c(o.color)} / ${c(o.secondaryColor)}`]], more: [] };
  }
  const t = gameTime ?? 0;
  const rows: Row[] = [];
  const owner = o.user ? NPC[o.user] ?? users[o.user]?.username ?? o.user : null;
  if (owner) rows.push(['Owner', owner]);
  if (o.hitsMax) rows.push(['Hits', `${n(o.hits ?? 0)} / ${n(o.hitsMax)} (${Math.round((100 * (o.hits ?? 0)) / o.hitsMax)}%)`]);
  else if (o.hits) rows.push(['Hits', n(o.hits)]); // controllers send hits 0 of 0
  const until = (time: unknown) => (typeof time === 'number' && gameTime ? time - t : null);

  let body: Card['body'];
  let parts: Card['parts'];
  let store: Held[] | undefined;
  let character: Card['bio'];
  switch (o.type) {
    case 'creep':
    case 'powerCreep': {
      if (o.ageTime && gameTime) rows.push(['Time to live', ticks(o.ageTime - t)]);
      // Always there, also at 0: a row that comes and goes makes the panel jump. Power creeps have none.
      if (o.type === 'creep') rows.push(['Fatigue', String(o.fatigue ?? 0)]);
      if (o.spawning) rows.push(['State', 'spawning']);
      if (o.saying ?? o.actionLog?.say?.message) rows.push(['Says', String(o.saying ?? o.actionLog.say.message)]);
      if (o.level) rows.push(['Level', String(o.level)]);
      if (o.className) rows.push(['Class', title(String(o.className))]);
      const counts = new Map<string, { part: string; count: number; boosted: number }>();
      for (const p of (o.body ?? []) as { type: string; hits: number; boost?: string }[]) {
        const c = counts.get(p.type) ?? { part: p.type, count: 0, boosted: 0 };
        c.count++;
        if (p.boost) c.boosted++;
        counts.set(p.type, c);
      }
      if (counts.size) body = [...counts.values()];
      const list = (o.body ?? []) as { type: string; hits: number; boost?: string | null }[];
      if (list.length) parts = list.map((p) => ({ part: p.type, boost: p.boost || null, hits: p.hits ?? 100 }));
      if (o.type === 'creep' && list.length && persona) character = bio(o._id, list, persona.texts);
      break;
    }
    case 'controller':
      if (o.level) rows.push(['Level', String(o.level)]);
      if (o.progress != null && o.level && o.level < 8) {
        const goal = o.progressTotal || LEVEL_POINTS[o.level];
        rows.push(['Progress', goal ? `${n(o.progress)} / ${n(goal)}` : n(o.progress)]);
      }
      if (o.downgradeTime && gameTime) rows.push(['Downgrade in', ticks(o.downgradeTime - t)]);
      if (o.safeMode && gameTime && o.safeMode > t) rows.push(['Safe mode', `${ticks(o.safeMode - t)} left`]);
      if (o.safeModeAvailable != null) rows.push(['Safe modes available', String(o.safeModeAvailable)]);
      if ((until(o.safeModeCooldown) ?? 0) > 0) rows.push(['Safe mode cooldown', ticks(until(o.safeModeCooldown)!)]);
      if (o.isPowerEnabled) rows.push(['Power', 'enabled']);
      if (o.reservation) rows.push(['Reserved by', `${users[o.reservation.user]?.username ?? o.reservation.user}${gameTime ? ` · ${ticks(o.reservation.endTime - t)}` : ''}`]);
      if (o.sign?.text) rows.push(['Sign', String(o.sign.text)]);
      if (o.upgradeBlocked && gameTime && o.upgradeBlocked > t) rows.push(['Upgrade blocked', ticks(o.upgradeBlocked - t)]);
      break;
    case 'source':
      rows.push(['Energy', `${n(o.energy ?? 0)} / ${n(o.energyCapacity ?? 0)}`]);
      if (o.nextRegenerationTime && gameTime) rows.push(['Regenerates in', ticks(o.nextRegenerationTime - t)]);
      break;
    case 'mineral':
      store = [{ res: o.mineralType, amount: o.mineralAmount ?? 0 }];
      if (o.density) rows.push(['Density', String(o.density)]);
      if (o.nextRegenerationTime && gameTime) rows.push(['Regenerates in', ticks(o.nextRegenerationTime - t)]);
      break;
    case 'constructionSite':
      rows.push(['Builds', title(o.structureType ?? '?')]);
      if (o.progressTotal) rows.push(['Progress', `${n(o.progress ?? 0)} / ${n(o.progressTotal)}`]);
      break;
    // A dropped resource. The server sends it as type `energy` (whatever it is) with the amount under the
    // resource's own name (`energy: 500`, `H: 300`); `resource` with `amount` is the API's name for it.
    case 'energy':
    case 'resource': {
      const res = String(o.resourceType ?? 'energy');
      store = [{ res, amount: Number(o[res] ?? o.amount ?? 0) }];
      break;
    }
    case 'rampart':
      rows.push(['Public', o.isPublic ? 'yes' : 'no']);
      break;
    case 'deposit':
      if (o.depositType) rows.push(['Deposit', resourceName(String(o.depositType))]);
      if (o.harvested) rows.push(['Harvested', n(o.harvested)]);
      break;
    case 'terminalNode': {
      // Seasonal: relays terminal transfers while active; a new one regrows by TERMINAL_NODE_REPAIR_PER_TICK (400).
      const missing = Number(o.hitsMax ?? 0) - Number(o.hits ?? 0);
      if (o.active === false) rows.push(['Relays', missing > 0 ? `not yet: active in ${ticks(Math.ceil(missing / 400) + 1)}` : 'not yet']);
      else rows.push(['Relays', 'yes']);
      break;
    }
    case 'keeperLair': {
      const s = until(o.nextSpawnTime);
      rows.push(['Keeper', s != null && s > 0 ? `spawns in ${ticks(s)}` : 'out']);
      break;
    }
    case 'invaderCore': {
      if (o.level != null) rows.push(['Level', String(o.level)]);
      if (o.templateName) rows.push(['Stronghold', String(o.templateName)]);
      if (o.depositType) rows.push(['Deposit', resourceName(String(o.depositType))]);
      const d = until(o.deployTime);
      if (d != null && d > 0) rows.push(['Deploys in', ticks(d)]);
      const e = until(o.nextExpandTime);
      if (e != null && e > 0) rows.push(['Expands in', ticks(e)]);
      break;
    }
    case 'portal': {
      const d = o.destination ?? {};
      const to = d.shard ? `${d.shard}${d.room ? ' · ' + d.room : ''}` : d.room ? `${d.room}${d.x != null ? ` (${d.x}, ${d.y})` : ''}` : null;
      if (to) rows.push(['Leads to', to]);
      if (typeof o.unstableDate === 'number') rows.push(['Closes', new Date(o.unstableDate).toLocaleString()]);
      break;
    }
    case 'ruin':
      if (o.structure?.type) rows.push(['Was', title(String(o.structure.type))]);
      break;
    case 'nuke': {
      if (o.launchRoomName) rows.push(['From', String(o.launchRoomName)]);
      const l = until(o.landTime);
      if (l != null) rows.push(['Lands in', ticks(l)]);
      break;
    }
    case 'factory': {
      // The level comes from the first Operate factory and stays for good; goods of that level need the power at work.
      rows.push(['Level', o.level ? String(o.level) : 'none']);
      if (o.level) {
        const ends = Object.values((o.effects ?? {}) as Record<string, { power?: number; endTime?: number }>).find((e) => e?.power === PWR_OPERATE_FACTORY)?.endTime;
        const left = until(ends) ?? 0;
        rows.push(['Operated', left > 0 ? `${ticks(left)} left` : 'no']);
      }
      break;
    }
    case 'observer':
      if (o.observeRoom) rows.push(['Observing', String(o.observeRoom)]);
      break;
    case 'powerBank':
      if (o.power && !o.store) store = [{ res: 'power', amount: o.power }];
      break;
  }
  if (o.type === 'spawn' && o.spawning) {
    rows.push(['Spawning', `${o.spawning.name ?? '?'}${o.spawning.spawnTime && gameTime ? ` · ${ticks(o.spawning.spawnTime - t)}` : ''}`]);
  }
  if (o.energyCapacity != null && o.type !== 'source' && o.store == null) rows.push(['Energy', `${n(o.energy ?? 0)} / ${n(o.energyCapacity)}`]);
  const held = storeOf(o);
  rows.push(...held.rows);
  if (held.held.length) store = held.held;
  if (o.cooldownTime && gameTime && o.cooldownTime > t) rows.push(['Cooldown', ticks(o.cooldownTime - t)]);
  else if (o.cooldown) rows.push(['Cooldown', ticks(o.cooldown)]);
  const decay = o.decayTime ?? o.nextDecayTime;
  if (decay && gameTime) rows.push([o.type === 'tombstone' || o.type === 'ruin' ? 'Disappears in' : 'Decays in', ticks(decay - t)]);
  if (o.off) rows.push(['Disabled', 'yes (not enough room level)']);
  if (o.type === 'tombstone' && o.creepName) rows.push(['Creep', String(o.creepName)]);
  if (o.type === 'tombstone' && o.creepName && persona) {
    // The body comes as part types (the server) or as parts; what it still carried is its store.
    const parts = ((o.creepBody ?? []) as (string | { type: string })[]).map((p) => (typeof p === 'string' ? { type: p } : p));
    character = { line: eulogy(String(o.creepName), o._id, parts, held.held.reduce((a, h) => a + h.amount, 0), persona.texts) };
  }

  const dropped = o.type === 'energy' || o.type === 'resource';
  const more: Row[] = Object.entries(o)
    .filter(([k, v]) => !HANDLED.has(k) && !(dropped && k === o.resourceType) && !/Id$/.test(k) && v != null && v !== '' && (typeof v !== 'object' || Array.isArray(v)) && String(v).length < 80)
    .map(([k, v]): Row => {
      const left = /Time$/.test(k) ? until(v) : null;
      if (left != null) return [words(k.replace(/Time$/, '')), left >= 0 ? `in ${ticks(left)}` : `${ticks(-left)} ago`];
      return [words(k), Array.isArray(v) ? v.join(', ') : typeof v === 'boolean' ? (v ? 'yes' : 'no') : String(v)];
    });
  rows.push(['ID', o._id]);

  const label = dropped
    ? `Dropped ${resourceName(String(o.resourceType ?? 'energy')).toLowerCase()}`
    : o.type === 'creep' || o.type === 'powerCreep' || o.type === 'spawn' ? o.name ?? title(o.type) : title(o.type);
  return { title: label, kind: o.type === 'creep' || o.type === 'spawn' || o.type === 'powerCreep' ? title(o.type) : '', rows, body, parts, store, more, bio: character,
    ...(o.type === 'powerCreep' && o.name && o.user ? { powerCreep: { name: String(o.name), user: String(o.user) } } : {}) };
}

/** Topmost first, as the client lists them: creeps, then structures, then the rest. */
export function cardsAt(objects: Obj[], users: Users, gameTime: number | null, x: number, y: number, persona: Persona = { texts: null }): Card[] {
  const rank = (o: Obj) => (o.type === 'creep' || o.type === 'powerCreep' ? 0 : o.type === 'rampart' ? 1 : o.type === 'resource' || o.type === 'energy' || o.type === 'tombstone' ? 2 : o.type === 'road' ? 4 : 3);
  return objects.filter((o) => o.x === x && o.y === y).sort((a, b) => rank(a) - rank(b)).map((o) => describe(o, users, gameTime, persona));
}
