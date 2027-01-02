// Dev-only: canned answers so the UI can be looked at in a plain browser (`?mock`), without Tauri.
import { mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { DEMO_ROOM, demoState, demoTerrain } from './demoRoom';

const now = Math.floor(Date.now() / 1000);
// Demo shards of the made-up MMO account; colours set in Settings are kept while the page is open.
const shardColors: Record<string, string> = {};
// The local server's package version (the update raises it).
const mockServer = { version: '4.3.2' };
const PALETTE = ['#f0b43c', '#5aa9e6', '#b18cf0'];
// Made-up credit history: sales, purchases and fees on two shards, newest first.
let demoRead = 40;
function demoMoney(count: number) {
  const res = ['U', 'O', 'reductant', 'energy', 'XGHO2'];
  let balance = 1234567.891;
  return Array.from({ length: count }, (_, k) => {
    const r = res[k % res.length];
    const type = k % 7 === 3 ? 'market.fee' : k % 5 === 2 ? 'market.buy' : 'market.sell';
    const amount = 500 + ((k * 137) % 4000);
    const price = r === 'XGHO2' ? 950 : r === 'energy' ? 1.1 : 20 + (k % 6);
    const change = type === 'market.fee' ? -amount * price * 0.05 : type === 'market.buy' ? -amount * price : amount * price;
    const m = { _id: `money${k}`, date: new Date(Date.now() - k * 2.6 * 3600e3).toISOString(), tick: 58312100 - k * 900, shard: k % 4 === 1 ? 'shard1' : 'shard3', type, change: +change.toFixed(3), balance: +balance.toFixed(3),
      market: { resourceType: r, amount, price, roomName: k % 4 === 1 ? 'E5S5' : 'W1N4', ...(type === 'market.fee' ? (k % 2 ? { changeOrderPrice: { orderId: 'm1', oldPrice: price, newPrice: price + 1 } } : { createOrder: { type: 'sell', resourceType: r, price, totalAmount: amount, roomName: 'W1N4' } }) : { targetRoomName: `W${k % 9}N${k % 5}`, npc: k % 9 === 0 }) } };
    balance -= change;
    return m;
  });
}
const demoShards = () => [
  { name: 'shard0', rooms: 0, reserved: 0, cpu: 0, in_use: false },
  { name: 'shard1', rooms: 2, reserved: 1, cpu: 0, in_use: true },
  { name: 'shard3', rooms: 3, reserved: 0, cpu: 20, in_use: true },
].map((s, i) => ({ ...s, color: shardColors[s.name] ?? (s.in_use ? PALETTE[i - 1] : '#8b929c') }));

// Piper voices: Piper and the voices are "downloaded" while the page is open.
const piperMockState = { installed: false };
// The fishbowl's switch, mode and lock, kept while the page is open.
const fbMock = { autopilot: true, preset: 'combat', locked: false };
// The demo room's state, sent like the app sends a room's ticks (every 3 s here), from the first time a room view asks.
let demoTick = 58_312_100;
let demoRunning = false;
/** The tick the mock's test counts from, while one plays. */
let mockRunStart: number | null = null;
function startDemoRoom() {
  if (demoRunning) return;
  demoRunning = true;
  const send = () => emit('fishbowl-state', { room: DEMO_ROOM, objects: demoState(demoTick++), users: { u1: { _id: 'u1', username: 'stillsuit-test' }, u2: { _id: 'u2', username: 'Neighbour' } }, game_time: demoTick, run_start: mockRunStart, visual: '' });
  setTimeout(send, 300);
  setInterval(send, 3000);
}
/** The map blocks the mock's app has kept: when read. */
const mapBlocks = new Map<string, number>();
// The world map's live rooms in the mock.
const liveMock: { rooms: string[]; detail: string[]; profile: string; tick: number; timer?: ReturnType<typeof setInterval> } = { rooms: [], detail: [], profile: '', tick: 0 };
/** A demo object as the app's livemap::slim gives it. */
function demoSlim(o: Record<string, unknown>): Record<string, unknown> | null {
  if (typeof o.x !== 'number' || typeof o.y !== 'number') return null;
  const out: Record<string, unknown> = {};
  for (const k of ['type', 'x', 'y', 'user', 'hits', 'hitsMax', 'level', 'energy', 'energyCapacity', 'mineralType', 'structureType', 'progress', 'progressTotal', 'name'])
    if (o[k] != null) out[k] = o[k];
  if (Array.isArray(o.body)) out.body = (o.body as { type: string; hits: number }[]).map((p) => (p.hits === 0 ? '-' : '') + p.type);
  if (o.store && typeof o.store === 'object') {
    out.stored = Object.values(o.store as Record<string, number>).reduce((a, b) => a + (b || 0), 0);
    const cap = o.storeCapacity ?? (o.storeCapacityResource ? Object.values(o.storeCapacityResource as Record<string, number>).reduce((a, b) => a + b, 0) : undefined);
    if (cap != null) out.capacity = cap;
  }
  return out;
}
/** The map channel's tiles for those objects. */
function demoLayers(objects: Record<string, unknown>[]): Record<string, [number, number][]> {
  const key: Record<string, string> = { road: 'r', constructedWall: 'w', source: 's', mineral: 'm', controller: 'c', keeperLair: 'k', portal: 'p', powerBank: 'pb' };
  const out: Record<string, [number, number][]> = {};
  for (const o of objects) {
    const k = key[o.type as string] ?? (o.user as string | undefined);
    if (k) (out[k] ??= []).push([o.x as number, o.y as number]);
  }
  return out;
}
function demoLiveMap(room: string, tick: number): Record<string, [number, number][]> {
  let seed = [...room].reduce((n, c) => n * 31 + c.charCodeAt(0), 7) >>> 0;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) >>> 0) / 2 ** 32);
  const pos = (): [number, number] => [2 + Math.floor(rnd() * 46), 2 + Math.floor(rnd() * 46)];
  const own = room === 'W1N4' || room === 'W7N7';
  const one = seed % 3 === 0;
  const out: Record<string, [number, number][]> = { s: one ? [pos()] : [pos(), pos()], m: [pos()], c: [pos()], w: [], r: [] };
  const [hx, hy] = out.c[0];
  for (let i = -6; i <= 6; i++) out.r.push([Math.max(1, Math.min(48, hx + i)), hy], [hx, Math.max(1, Math.min(48, hy + i))]);
  for (let i = 0; i < 12; i++) out.w.push([10 + i, 40]);
  const user = own ? 'u1' : rnd() < 0.4 ? 'u' + Math.floor(rnd() * 5) : null;
  if (user) {
    const cells: [number, number][] = [];
    for (let i = 0; i < 14; i++) cells.push([Math.max(1, Math.min(48, hx - 3 + (i % 5) * 2)), Math.max(1, Math.min(48, hy + 2 + Math.floor(i / 5) * 2))]);
    for (let i = 0; i < 8; i++) {
      const a = (tick / 6 + i) * 0.9;
      cells.push([Math.round(25 + Math.cos(a + i) * (8 + i * 2)) % 50, Math.round(25 + Math.sin(a * 1.3 + i) * (8 + i)) % 50].map((v) => Math.max(0, v)) as [number, number]);
    }
    out[user] = cells;
  }
  if (rnd() < 0.15) out['2'] = [pos(), pos()];
  return out;
}
// Whether the CPU bucket is recorded, by profile.
const bucketMock: Record<string, boolean> = { local: false, mmo: true };
const voiceMock: { profile: string | null; muted: boolean } = { profile: 'local', muted: false };
// Own console commands, kept while the page is open.
const ownCmdsMock: { name: string; code: string; about?: string }[] = [{ name: 'Bucket', code: 'Game.cpu.bucket' }];
const piperVoicesMock = [
  ['en_US-joe-medium', 'English (US)', 'Joe', 'medium', 63201294, 'CC0', 'https://github.com/OHF-Voice/voice-datasets'],
  ['en_GB-alba-medium', 'English (UK)', 'Alba', 'medium', 63201294, 'CC BY 4.0', 'https://creativecommons.org/licenses/by/4.0/'],
  ['en_GB-cori-medium', 'English (UK)', 'Cori', 'medium', 63531379, 'CC BY 4.0', 'https://www.openslr.org/109/'],
  ['en_GB-cori-high', 'English (UK)', 'Cori', 'high', 114219352, 'CC BY 4.0', 'https://www.openslr.org/109/'],
  ['de_DE-thorsten-medium', 'German', 'Thorsten', 'medium', 63201294, 'CC0', 'https://github.com/thorstenMueller/Thorsten-Voice'],
  ['de_DE-thorsten-high', 'German', 'Thorsten', 'high', 113895201, 'CC0', 'https://github.com/thorstenMueller/Thorsten-Voice'],
  ['de_DE-kerstin-low', 'German', 'Kerstin', 'low', 63104526, 'CC0', 'https://github.com/rhasspy/dataset-voice-kerstin'],
].map(([id, language, name, quality, size, licence, licence_url]) => ({ id, language, name, quality, size: size as number, licence, licence_url, installed: false }));
const piperMock = () => ({
  supported: true, installed: piperMockState.installed, program_size: 26460462, player: 'pw-play', folder: '/home/demo/.local/share/stillsuit/voices/piper',
  used: (piperMockState.installed ? 70e6 : 0) + piperVoicesMock.filter((v) => v.installed).reduce((a, v) => a + v.size, 0),
  voices: piperVoicesMock.map((v) => ({ ...v })),
});

// Made-up leaderboards: names put together from syllables (no real players), scores falling like the real boards.
const SYL = ['ka', 'zor', 'mi', 'lun', 'tek', 'ra', 'vex', 'no', 'qua', 'dri', 'sel', 'ox', 'bru', 'fen', 'ix', 'tor'];
function demoName(i: number) {
  if (i === 0) return 'stillsuit-test';
  let n = '', x = i * 2654435761 >>> 0;
  for (let k = 0; k < 2 + (x % 2); k++) { n += SYL[x % SYL.length]; x = Math.floor(x / SYL.length) + 7 * k; }
  return n[0].toUpperCase() + n.slice(1) + (i % 5 === 0 ? String(i % 97) : '');
}
const BOARDS: Record<string, { count: number; top: number; me: number }> = { world: { count: 1593, top: 544616011, me: 412 }, power: { count: 217, top: 5281378, me: 88 } };
const COLORS = ['#0062d0', '#c0392b', '#16a085', '#8e44ad', '#f39c12', '#2c3e50', '#d35400', '#7f8c8d'];
function demoEntry(mode: string, rank: number) {
  const b = BOARDS[mode];
  // The player sits at rank `me`; the others are numbered around it.
  const id = rank === b.me ? 0 : rank + (mode === 'power' ? 3000 : 0);
  return { rank, username: demoName(id), score: Math.round(b.top * Math.pow(rank, -1.25) * (1 - rank / (b.count * 1.05))), gcl: mode === 'world' ? Math.max(1, Math.round(40 - Math.log2(rank) * 3.6)) : 20 + (rank % 15), color: COLORS[rank % COLORS.length] };
}
function demoBoardPage(mode: string, offset: number) {
  const b = BOARDS[mode];
  const entries = [];
  for (let r = offset + 1; r <= Math.min(b.count, offset + 20); r++) entries.push(demoEntry(mode, r));
  return { count: b.count, entries };
}
function demoRankings(mode: string, season: string | null) {
  const seasons = Array.from({ length: 18 }, (_, i) => {
    const d = new Date(2026, 11 - i, 1);
    return { id: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`, name: d.toLocaleString('en', { month: 'long', year: 'numeric' }) };
  });
  const b = BOARDS[mode];
  const s = season ?? seasons[0].id;
  const history = seasons.slice(0, 14).reverse().map((x, i) => ({ season: x.id, rank: Math.round(b.me * (2.6 - i * 0.12) + 25 * Math.sin(i)), score: Math.round(demoEntry(mode, b.me).score * (0.4 + i * 0.05)) }));
  history[history.length - 1].rank = b.me;
  const offset = Math.max(0, b.me - 11);
  return { seasons, season: s, username: 'stillsuit-test', me: { season: s, rank: b.me, score: demoEntry(mode, b.me).score }, history, offset, page: demoBoardPage(mode, offset), top: demoBoardPage(mode, 0).entries.slice(0, 10) };
}

let mockBots: { name: string; dir: string; build?: string | null; found: boolean; git: { commit: string; subject: string; dirty: boolean } | null; profiles: string[] }[] = [
  { name: 'mybot', dir: '/home/me/bot/dist', build: 'npm run build', found: true, git: { commit: 'c09a182', subject: 'v3', dirty: true }, profiles: ['local'] },
];
let mockServers: { mods?: string[]; name: string; port: number; imported_from: string | null; state: string | null; profiles: string[] }[] = [
  { name: 'default', port: 21025, imported_from: null, state: 'running', profiles: ['local'] },
  { name: 'bench', port: 21035, imported_from: null, state: null, profiles: ['bench'] },
];

const mockSnapshots = new Map<string, { name: string; created: number; bytes: number }[]>([
  ['default', [{ name: 'before-tower-target', created: Math.floor(Date.now() / 1000) - 3600, bytes: 405_112 }]],
]);

let mockStop = false;
const mockBack: unknown[] = [];
/** The active code branch per profile, once switched. */
const mockBranch: Record<string, string> = { mmo: 'main' };
function mockScenarioList() {
  return [
            { name: 'smoke', kind: 'scenario', runs: 1, rooms: [], rooms_chosen: true, about: 'Deploy and run 60 ticks without code errors', path: '/x/smoke.toml', ticks: 60, needs_bot: true, deploy: true, restore: false, editable: true, shipped: false, mods: null, speedrun: false, ranked: false, goal: null, asks: [], error: null, last: { scenario: 'smoke', profile: 'local', started: now - 120, git: { commit: 'c09a182', subject: 'fix', dirty: false }, played: { key: `mine:${mockBots[0]?.name ?? 'mybot'}`, label: mockBots[0]?.name ?? 'mybot', version: 'c09a182' }, ticks_run: 64, seconds: 52, ended_by: 'ticks', ok: true, checks: [], events: [], error: null, runs: [], value: null, better: 'lower', duel: null, opponent: null } },
            { name: 'speedrun', kind: 'benchmark', runs: 1, rooms: ['W7N3'], rooms_chosen: true, about: 'Fresh respawn in W7N3 to a room level; RCL 5 is ranked worldwide on speedrun.com', path: '/x/speedrun.toml', ticks: 80000, needs_bot: true, deploy: false, restore: false, editable: false, shipped: true, mods: ['@admon-dev/screepsmod-speedrun'], speedrun: true, ranked: true, goal: 5, asks: [], error: null,
              last: { scenario: 'speedrun', profile: 'bench', started: now - 1500, git: null, played: { key: `mine:${mockBots[0]?.name ?? 'mybot'}`, label: mockBots[0]?.name ?? 'mybot', version: 'c09a182' }, ticks_run: 11740, seconds: 900, ended_by: 'stop: RCL', ok: true,
                checks: [{ name: 'RCL', expect: '>= 5', value: 5, ok: true }], events: [], error: null, place: 'bench', better: 'lower', value: 11740, duel: null, opponent: null, mods: ['screepsmod-auth', 'screepsmod-admin-utils', '@admon-dev/screepsmod-speedrun'],
                runs: [{ rooms: ['W7N3'], ok: true, ticks: 11740, ended_by: 'stop: RCL', value: 11740, winner: null, seconds: 900, error: null, splits: [{ rcl: 2, tick: 612 }, { rcl: 3, tick: 2790 }, { rcl: 4, tick: 5900 }, { rcl: 5, tick: 11740 }] }] } },
            { name: 'duel-near', kind: 'duel', runs: 2, rooms: ['@room1', '@room2'], rooms_chosen: false, about: 'One room between them: the last with a spawn wins, else the higher GCL', path: '/x/duel-near.toml', ticks: 20000, needs_bot: true, deploy: false, restore: false, editable: false, shipped: true, mods: ['@admon-dev/screepsmod-speedrun'], speedrun: false, ranked: false, goal: null, asks: [], error: null,
              last: { scenario: 'duel-near', profile: 'bench', started: now - 3600, git: null, played: { key: `mine:${mockBots[0]?.name ?? 'mybot'}`, label: mockBots[0]?.name ?? 'mybot', version: 'c09a182' }, ticks_run: 20000, seconds: 2000, ended_by: 'A 1, B 1', ok: false,
                checks: [], events: [], error: null, place: 'bench', better: 'lower', value: null, duel: { a: 1, b: 1, draws: 0 }, opponent: { key: 'bot:tooangel', label: 'TooAngel', version: '1.4.0' },
                runs: [
                  { rooms: ['W1N1', 'W3N1'], ok: false, ticks: 8420, ended_by: 'duel: no spawn left', value: null, winner: 'b', seconds: 600, error: null },
                  { rooms: ['W3N1', 'W1N1'], ok: true, ticks: 20000, ended_by: 'duel: GCL', value: null, winner: 'a', seconds: 1400, error: null },
                ] } },
            { name: 'tower-target', kind: 'scenario', runs: 1, rooms: ['$free_room_near_me'], rooms_chosen: true, about: 'A target with RCL 5 and two towers', path: '/x/tower-target.toml', ticks: 200, needs_bot: false, deploy: false, restore: true, editable: false, shipped: true, mods: null, speedrun: false, ranked: false, goal: null, asks: [{ name: 'attack', question: 'Console command that tells your bot to attack', value: 'Memory.attack = "$free_room_near_me"', optional: true }], error: null, last: null },
            { name: 'broken', kind: 'scenario', runs: 1, rooms: [], rooms_chosen: false, about: '', path: '/x/broken.toml', ticks: 0, needs_bot: false, deploy: false, editable: true, shipped: false, asks: [], error: 'check "x": needs a room', last: null },
  ];
}

export function installMock() {
  mockIPC(
    async (cmd, args) => {
      switch (cmd) {
        case 'profiles':
          return [
            { name: 'local', kind: 'local', url: 'http://127.0.0.1:21025', shard: null, branch: 'default', login: true, local: true, managed: true, is_default: true, record_bucket: bucketMock.local },
            { name: 'mmo', kind: 'mmo', url: 'https://screeps.com', shard: 'shard3', branch: 'main', login: true, local: false, managed: false, is_default: false, record_bucket: bucketMock.mmo },
          ];
        case 'status':
          return {
            reachable: true, error: null, protocol: 14, users: 3, package_version: (args as { name: string }).name === 'mmo' ? null : mockServer.version, mods: ['screepsmod-auth', 'screepsmod-admin-utils'], tick_ms: 723.5,
            user: { id: 'abc', username: 'stillsuit-test', cpu: 100, cpu_shards: (args as { name: string }).name === 'mmo' ? { shard0: 20, shard3: 80 } : {}, gcl_level: 3, gcl_progress: 0.42, gcl_points: 8_970_000, gcl_missing: 5_090_000, gpl_level: 2, gpl_progress: 0.3, credits: 1_234_567, resources: (args as { name: string }).name === 'mmo' ? { pixel: 1530, cpuUnlock: 2, accessKey: 4 } : {} }, login_error: null,
          };
        case 'request_usage': {
          // The status every 10 seconds, and now and then the world map.
          const ages: number[] = [];
          const now = Date.now();
          for (let t = Math.floor(now / 10_000) * 10_000; t > now - 600_000; t -= 10_000) {
            ages.push(now - t, now - t, now - t);
            if ((t / 10_000) % 7 === 0) ages.push(...Array(9).fill(now - t));
          }
          const mmo = (args as { name: string }).name === 'mmo';
          const reset = Math.floor(now / 1000) + 1500;
          return {
            ages: ages.reverse(), refused: mmo ? 1 : 0, endpoints: [['/api/version', 6], ['/api/game/shards/info', 6], ['/api/auth/me', 6], ['/api/game/map-stats', 4]], pace: mmo ? 100 : null,
            limits: mmo ? [{ host: 'screeps.com', endpoint: '/api/game/map-stats', limit: 60, remaining: 9, reset, others: 12 }, { host: 'screeps.com', endpoint: '/api/game/room-terrain', limit: 360, remaining: 341, reset, others: 0 }] : [],
          };
        }
        case 'server_latest':
          return { server: '4.3.4', server_engine: '4.3.4', engine: '4.4.3' };
        case 'server_update': {
          // A short version of what the real update prints; the server then reports the new version.
          const name = (args as { name: string }).name;
          const lines = ['Stopping the server…', '$ docker compose down', 'Container stillsuit-screeps-1 Stopped', 'Fetching the newest launcher image…', '$ docker compose pull',
            'screeps Pulled', 'Upgrading the server package and mods (this can take a few minutes)…', '$ docker compose run --rm --no-deps screeps apply', 'Running yarn', 'success Already up-to-date.',
            '$ docker compose run --rm --no-deps --entrypoint sh screeps -c …', 'yarn upgrade v1.22.21', 'success Saved lockfile.', '└─ screeps@4.3.4', 'Starting the server…', '$ docker compose up -d', 'Container stillsuit-screeps-1 Started'];
          return new Promise((resolve) => {
            lines.forEach((line, i) => setTimeout(() => emit('server-update', { profile: name, line }), 150 * i));
            setTimeout(() => { mockServer.version = '4.3.4'; resolve(`Server of ${name} updated and starting.`); }, 150 * lines.length + 100);
          });
        }
        case 'confirm_dialog':
          // The browser's own (synchronous) confirm stands in for the native dialog.
          return window.confirm((args as { message: string }).message);
        case 'pick_file':
          return '/home/me/mybot/docker-compose.yml';
        case 'servers_taken_over':
          return [{ profile: 'mybot', compose_file: '/home/me/projects/mybot/docker-compose.yml', url: 'http://127.0.0.1:21025', state: null, activity: null, exists: true, mods: ['screepsmod-auth', 'screepsmod-mongo'] }];
        case 'server_snapshots': {
          const list = mockSnapshots.get((args as { name: string }).name) ?? [];
          return { list, bytes: list.reduce((a, s) => a + s.bytes, 0), folder: `~/.local/share/stillsuit/servers/${(args as { name: string }).name}/snapshots` };
        }
        case 'server_snapshot': {
          const { name, snapshot } = args as { name: string; snapshot: string | null };
          const snap = { name: snapshot ?? new Date().toISOString().slice(0, 19).replace('T', '_').replaceAll(':', '-'), created: Math.floor(Date.now() / 1000), bytes: 412_345 };
          mockSnapshots.set(name, [snap, ...(mockSnapshots.get(name) ?? []).filter((s) => s.name !== snap.name)]);
          return snap;
        }
        case 'server_snapshot_restore':
          await new Promise((r) => setTimeout(r, 600));
          return `Snapshot ${(args as { snapshot: string }).snapshot} is back on server ${(args as { name: string }).name}.`;
        case 'server_snapshot_delete': {
          const { name, snapshot } = args as { name: string; snapshot: string };
          mockSnapshots.set(name, (mockSnapshots.get(name) ?? []).filter((s) => s.name !== snapshot));
          return null;
        }
        case 'servers_list':
          return mockServers.map((s) => ({ mods: ['screepsmod-auth', 'screepsmod-admin-utils'], ...s, activity: s.state === 'starting' ? '[4/4] Building fresh packages...' : null, dir: `~/.local/share/stillsuit/servers/${s.name}`, project: s.name === 'default' ? 'stillsuit' : `stillsuit-${s.name}`, volume: `${s.name === 'default' ? 'stillsuit' : `stillsuit-${s.name}`}_screeps-data`, url: `http://127.0.0.1:${s.port}` }));
        case 'server_mod_choices':
          return [
            { name: 'screepsmod-auth', about: 'Password login, needed for code upload.', url: 'https://www.npmjs.com/package/screepsmod-auth', active: true, base: true, needs: null },
            { name: 'screepsmod-admin-utils', about: 'Tick rate, world management, server console.', url: 'https://www.npmjs.com/package/screepsmod-admin-utils', active: true, base: true, needs: null },
            { name: 'screepsmod-history', about: 'Records room history so you can replay past ticks; needs plenty of disk space.', url: 'https://www.npmjs.com/package/screepsmod-history', active: true, base: false, needs: 'needs plenty of disk space' },
            { name: '@admon-dev/screepsmod-speedrun', about: "No invaders, strongholds or NPC bots: the usual setup for speedruns, used by STILLSUIT's benchmarks.", url: 'https://www.npmjs.com/package/@admon-dev/screepsmod-speedrun', active: true, base: false, needs: null },
            { name: 'screepsmod-server-speedrun', about: 'Older speedrun setup.', url: 'https://www.npmjs.com/package/screepsmod-server-speedrun', active: false, base: false, needs: null },
            { name: '@open-screeps/screepsmod-speedrun', about: 'Speedrun setup that also restarts the world on every code upload.', url: 'https://www.npmjs.com/package/@open-screeps/screepsmod-speedrun', active: true, base: false, needs: 'a code upload restarts the world once you have a room; not tried with STILLSUIT yet' },
            { name: 'screepsmod-market', about: 'Alternative NPC market with fixed or random prices from market.yml.', url: 'https://www.npmjs.com/package/screepsmod-market', active: false, base: false, needs: null },
          ];
        case 'speedrun_board':
          return [['_TXR', 8918, '2026-12-23'], ['FlagScreeps', 8952, '2026-04-29'], ['caffeineaddiction', 10324, '2026-11-09'], ['QuickStrike', 11897, '2024-08-24'], ['Tigga', 12944, '2025-03-28']]
            .map(([player, ticks, date], i) => ({ place: i + 1, player, ticks, date, url: 'https://www.speedrun.com/Screeps_World' }));
        case 'server_create': {
          const name = (args as { name: string }).name;
          if (mockServers.some((s) => s.name === name)) throw `a server ${name} exists already`;
          const s = { name, port: 21045 + 10 * (mockServers.length - 1), imported_from: null, state: null, profiles: [name], mods: ['screepsmod-auth', 'screepsmod-admin-utils', ...(args as { mods: string[] }).mods] };
          mockServers.push(s);
          return { server: { ...s, dir: '', project: `stillsuit-${name}`, url: `http://127.0.0.1:${s.port}` }, profile: name };
        }
        case 'server_start':
        case 'server_stop': {
          const s = mockServers.find((x) => x.name === (args as { name: string }).name)!;
          s.state = cmd === 'server_start' ? 'starting' : null;
          if (cmd === 'server_start') setTimeout(() => (s.state = 'running'), 9000);
          return cmd === 'server_start' ? `Server ${s.name} is starting (port ${s.port}).` : `Server ${s.name} stopped; its world is kept.`;
        }
        case 'server_remove': {
          const name = (args as { name: string }).name;
          mockServers = mockServers.filter((s) => s.name !== name);
          return `Server ${name} removed.`;
        }
        case 'server_update_named':
          return new Promise((resolve) => {
            ['Stopping the server…', 'Fetching the newest launcher image…', 'Upgrading the server package and mods…', 'Starting the server…'].forEach((line, i) =>
              setTimeout(() => emit('server-update', { server: (args as { name: string }).name, line }), 200 * i));
            setTimeout(() => resolve(`Server ${(args as { name: string }).name} updated and starting.`), 900);
          });
        case 'server_inspect':
          return { compose_file: (args as { file: string }).file, project: 'mybot', service: 'screeps', volume: 'mybot_screeps-data', config: '/home/me/mybot/config.yml', port: 21025, running: false, problem: null };
        case 'server_take_over':
          return `Profile ${(args as { profile: string }).profile} uses ${(args as { file: string }).file}.`;
        case 'server_move_in': {
          const name = (args as { name: string }).name;
          return new Promise((resolve) => {
            const lines = [`Creating server ${name}…`, `Creating its volume stillsuit-${name}_screeps-data…`, 'Copying the world from mybot_screeps-data (read only)…', 'Copied: 19.4M\t/to', `Done: server ${name} on port 21055.`];
            lines.forEach((line, i) => setTimeout(() => emit('server-import', line), 250 * i));
            setTimeout(() => {
              const s = { name, port: 21055, imported_from: 'mybot_screeps-data', state: null, profiles: [name], mods: ['screepsmod-auth', 'screepsmod-admin-utils', ...(args as { mods: string[] }).mods] };
              mockServers.push(s);
              resolve({ server: { ...s, dir: '', project: `stillsuit-${name}`, url: 'http://127.0.0.1:21055' }, profile: name });
            }, 250 * lines.length);
          });
        }
        case 'run_doctor':
          return [
            { id: 'docker', name: 'Docker', level: 'ok', detail: 'Docker version 29.1.3' },
            { id: 'steam-key', name: 'Steam key', level: 'fail', detail: 'not set', fix: 'stillsuit setup' },
            { id: 'tick', name: 'Tick rate', level: 'ok', detail: '724 ms per tick' },
          ];
        case 'console_start':
          setTimeout(() => emit('update-available', { current: '0.1.0', version: '0.2.0', notes: 'Fishbowl boosts, scenario compare', date: null }), 300);
          setTimeout(() => emit('console', { profile: (args as { name: string }).name, event: { kind: 'connected' } }), 50);
          if ((args as { name: string }).name === 'mmo') {
            // The MMO's console: lines of two shards, and CPU per shard.
            let n = 0;
            setInterval(() => {
              n++;
              const shard = n % 3 ? 'shard3' : 'shard1';
              emit('console', { profile: 'mmo', event: { kind: 'log', shard, lines: [`[${shard}] tick ${58312100 + n} · <a href="#!/room/${shard}/W1N1">W1N1</a> cpu ${(n % 7) + 9}`] } });
              emit('console', { profile: 'mmo', event: { kind: 'cpu', shard, cpu: shard === 'shard3' ? 14.2 + 4 * Math.sin(Date.now() / 7000) + 2 * Math.random() : 0.4, memory: 30720 + (Math.floor(Date.now() / 1000) % 90) * 20 } });
            }, 900);
            return 'stillsuit-test';
          }
          let t = 624500;
          setInterval(() => {
            t += 2;
            const profile = 'local';
            emit('console', { profile, event: { kind: 'log', shard: null, lines: [`tick ${t} <span style="color:#f88">harvest</span> <a href="#!/room/W1N4" style="color:inherit;text-decoration:underline">W1N4</a> cpu=0.3`] } });
            if (t % 10 === 0) emit('console', { profile, event: { kind: 'log', shard: null, lines: [
              // Demo output in the style bots use: a table, an icon, links that run or fill in a command, and two
              // lines that try to run code (they must show as harmless text).
              '<table style="border-collapse:collapse"><tr><th style="padding:0 8px;color:#aaa">Room</th><th style="padding:0 8px;color:#aaa">RCL</th><th style="padding:0 8px;color:#aaa">Energy</th></tr>' +
                '<tr><td style="padding:0 8px"><a href="#!/room/W1N4">W1N4</a></td><td style="padding:0 8px;color:#8f8">5</td><td style="padding:0 8px"><img src="https://s3.amazonaws.com/static.screeps.com/upload/mineral-icons/energy.png" alt="energy" style="height:16px;vertical-align:middle"> 120k</td></tr></table>',
              `<b>Commands:</b> <a onclick="try{var i=angular.element(document.body).injector();i.get('Console').sendCommand('Game.time',i.get('Auth').Me._id)}catch(x){}return false" style="text-decoration:underline;cursor:pointer">show tick</a> · ` +
                `<a onclick="var e=document.querySelector('.console-input .ace_editor'),d=e&&e.env&&e.env.editor;if(d){d.setValue('Game.rooms[\\'W1N4\\']',1)}" style="text-decoration:underline;cursor:pointer">inspect W1N4</a>`,
              '<img src="x" onerror="alert(1)" alt="[blocked image]"> <script>alert(2)</script><span style="position:fixed;top:0;background:url(https://evil.example/x)">styled text stays, the tricks go</span>',
              'Error: demo\n    at loop (<runtime>:15:7) — a < b stays text',
              // A creep link as bots write it (the official client's RoomViewPendingSelector): opens W7N7, selects the creep.
              `creep <a href="#!/room/W7N7" onclick="angular.element($('body')).injector().get('RoomViewPendingSelector').set('c0ffee03')">harvester-1</a> is full`,
            ] } });
            emit('console', { profile, event: { kind: 'cpu', cpu: 12.4, memory: 20480 } });
            emit('bot-event', { profile, event: { source: 'bot', kind: 'stats', room: null, text: '', fields: { type: 'stats', bucket: String(9200 + (t % 7) * 100) } } });
            if (t % 20 === 0) emit('console', { profile, event: { kind: 'error', shard: null, message: 'TypeError: Cannot read properties of undefined (reading "pos")\n    at main:12:7' } });
          }, 1000);
          return 'stillsuit-test';
        case 'console_exec':
          return null;
        case 'voice_mute':
          voiceMock.muted = (args as { muted: boolean }).muted;
          setTimeout(() => emit('voice-muted', voiceMock.muted), 50);
          return null;
        case 'voice_stop':
          voiceMock.profile = null;
          return null;
        case 'voice_watch':
          voiceMock.profile = (args as { name: string }).name;
        // falls through: the answer is the view
        case 'voice_view':
          return {
            profile: voiceMock.profile, rules_from: voiceMock.profile && '~/.config/stillsuit/rules.toml', backend: 'SpeechDispatcher', muted: voiceMock.muted,
            recent: [
              { profile: 'local', notice: { notice: 'utterance', utterance: { rule: 'attack', text: '3 attack waves in W7N7', priority: 9, suppressed: null } } },
              { profile: 'local', notice: { notice: 'utterance', utterance: { rule: 'code-error', text: 'Error in the code', priority: 7, suppressed: 'cooldown, 240 s left' } } },
              { profile: 'local', notice: { notice: 'utterance', utterance: { rule: 'rcl', text: 'W1N4 reached level 3', priority: 6, suppressed: null } } },
            ],
          };
        case 'rules_get':
        case 'rules_defaults': {
          // A few of the built-in rules, as the app reads them.
          const r = (name: string, event: string, say: string, priority: number, more: Record<string, unknown> = {}) =>
            ({ name, event, pattern: null, say, say_many: null, priority, merge: 5, cooldown: 0, urgent: false, ...more });
          const file = { quiet_hours: '23:00-07:00', voice: { backend: 'auto', voice: null, rate: null }, rule: [
            r('nuke', 'nuke', 'Nuke launched at {room}!', 10, { merge: 0, urgent: true }),
            r('attack', 'attack', 'Attack in {room} by {owner}', 9, { say_many: '{count} attack waves in {room}', merge: 10, cooldown: 120 }),
            r('rcl', 'rcl', '{room} reached level {level}', 6),
            r('code-error', 'error', 'Error in the code', 4, { merge: 30, cooldown: 300 }),
            r('claimed', 'log', 'Claimed {room}', 5, { pattern: 'Claimed (?P<room>[WE]\\d+[NS]\\d+)' }),
          ] };
          return cmd === 'rules_defaults' ? file : { file, scope: 'all', path: '/home/demo/.config/stillsuit/rules.toml' };
        }
        case 'rules_save':
          return (args as { all: boolean }).all ? '/home/demo/.config/stillsuit/rules.toml' : `/home/demo/.config/stillsuit/rules/${(args as { name: string }).name}.toml`;
        case 'rules_try': {
          const a = args as { rule: { say: string } };
          const sample: Record<string, string> = { room: 'W7N7', owner: 'Invader', count: '3', level: '5', text: 'a console line' };
          return a.rule.say.replace(/\{(\w+)\}/g, (m, k: string) => sample[k] ?? m);
        }
        case 'rules_pattern': {
          const a = args as { pattern: string; extra: string[] };
          const recent = ['[12:01] spawning harvester-7', 'Claimed W8N7 with claimer-2', 'tower in W7N7 shot at Invader', 'Claimed E2S3'];
          let re: RegExp;
          try { re = new RegExp(a.pattern.replace(/\(\?P</g, '(?<')); } catch (e) { throw new Error(`pattern: ${e}`); }
          const hits = [...recent, ...a.extra].flatMap((line) => {
            const m = re.exec(line);
            return m ? [{ line, groups: Object.entries(m.groups ?? {}) }] : [];
          });
          return { recent: recent.length, hits };
        }
        case 'voice_test':
          return true;
        case 'commands_get':
          return { shipped: [
            { name: 'CPU and bucket', code: 'JSON.stringify({ used: Game.cpu.getUsed().toFixed(2), limit: Game.cpu.limit, bucket: Game.cpu.bucket })' },
            { name: 'Room: energy', code: "Game.rooms['<room>'].energyAvailable" },
            { name: 'Selected: creep memory', about: 'Select a creep in the room view first.', code: "JSON.stringify(Memory.creeps['<creep>'])" },
          ], own: ownCmdsMock };
        case 'commands_save':
          ownCmdsMock.splice(0, ownCmdsMock.length, ...(args as { own: typeof ownCmdsMock }).own);
          return null;
        case 'commands_export':
          return '/home/demo/stillsuit-commands.json';
        case 'commands_import':
          ownCmdsMock.push({ name: 'Imported: towers', code: "Game.rooms['<room>'].find(FIND_MY_STRUCTURES, { filter: { structureType: STRUCTURE_TOWER } }).length" });
          return { added: 1, replaced: 0, own: ownCmdsMock };
        case 'piper_status':
          return piperMock();
        case 'piper_install':
        case 'piper_voice_install': {
          const id = (args as { id?: string }).id;
          const what = id ?? 'piper';
          const total = id ? piperVoicesMock.find((v) => v.id === id)!.size : 26460462;
          return (async () => {
            for (let i = 1; i <= 10; i++) { await new Promise((r) => setTimeout(r, 150)); emit('piper-progress', { what, done: (total * i) / 10, total }); }
            if (id) piperVoicesMock.find((v) => v.id === id)!.installed = true; else piperMockState.installed = true;
            return piperMock();
          })();
        }
        case 'piper_voice_remove':
          piperVoicesMock.find((v) => v.id === (args as { id: string }).id)!.installed = false;
          return piperMock();
        case 'piper_remove_all':
          piperMockState.installed = false;
          for (const v of piperVoicesMock) v.installed = false;
          return piperMock();
        case 'piper_try':
          return new Promise((r) => setTimeout(() => r(null), 1200));
        case 'scenario_list': {
          // Results belong to a bot: another bot sees no last run of the scenarios a bot plays in.
          const bot = (args as { bot: string | null }).bot;
          const list = mockScenarioList();
          return list.map((x) => (bot && x.needs_bot && x.last?.played?.key !== bot ? { ...x, last: null } : x));
        }
        case 'results_tests':
          return [
            { kind: 'scenario', name: 'smoke', about: 'Deploy and run 60 ticks without code errors', with_bot: true, results: 3 },
            { kind: 'scenario', name: 'tower-target', about: 'A target with RCL 5 and two towers', with_bot: false, results: 1 },
            { kind: 'duel', name: 'duel-near', about: 'One room between them: the last with a spawn wins, else the higher GCL', with_bot: true, results: 1 },
          ];
        case 'results_bots':
          return [
            { bot: 'mine:mybot', label: 'mybot', results: 4, last: now - 120 },
            { bot: 'bot:tooangel', label: 'TooAngel', results: 2, last: now - 86400 },
          ];
        case 'results_elo':
          return [
            { bot: 'bot:tooangel', label: 'TooAngel', version: '1.4.0', rating: 1541.6, change: 12.4, won: 5, lost: 2, drawn: 1, last: now - 3600 },
            { bot: 'mine:mybot', label: 'mybot', version: 'c09a182', rating: 1502.1, change: -12.4, won: 3, lost: 3, drawn: 1, last: now - 3600 },
            { bot: 'bot:overmind', label: 'Overmind', version: '0.5.2', rating: 1456.3, change: -15.1, won: 0, lost: 3, drawn: 0, last: now - 5 * 86400 },
          ];
        case 'results_matrix':
          return (args as { bot: string; kind: string }).kind === 'scenario'
            ? { bot: 'mine:mybot', label: 'mybot', versions: ['c09a182', 'b3bccba'], rows: [
                { kind: 'scenario', test: 'smoke', cells: [{ runs: 1, passed: 1, best: null, last_ok: true }, { runs: 2, passed: 1, best: null, last_ok: false }] },
              ] }
            : { bot: 'bot:tooangel', label: 'TooAngel', versions: ['1.4.0'], rows: [
                { kind: 'duel', test: 'duel-near', cells: [{ runs: 2, passed: 1, best: null, last_ok: true }] },
              ] };
        case 'results_levels': {
          const l = (...ticks: number[]) => ticks.map((tick, i) => ({ rcl: i + 2, tick, stats: { extensions: [0, 5, 10, 20, 27][i], spawn_use: [0.94, 0.81, 0.66, 0.58, 0.41][i], cpu: 2.1 + i * 1.7, errors: i === 2 ? 3 : 0 } }));
          const m = '@admon-dev/screepsmod-speedrun';
          return [
            { bot: 'bot:tooangel', label: 'TooAngel', version: '1.4.0', levels: l(540, 3120, 6400, 14210, 39800), runs: 2, last: now - 86400, speedrun_mod: m },
            { bot: 'mine:mybot', label: 'mybot', version: 'c09a182', levels: l(612, 2790, 5900, 11740), runs: 3, last: now - 1500, speedrun_mod: m },
            { bot: 'mine:mybot', label: 'mybot', version: 'b3bccba', levels: l(640, 3300).map((x) => ({ ...x, stats: null })), runs: 1, last: now - 90000, speedrun_mod: 'screepsmod-server-speedrun' },
          ];
        }
        case 'scenario_stop':
          mockStop = true;
          return null;
        case 'results_board': {
          const e = (label: string, bot: string | null, version: string, date: number, ok: boolean, value: number | null, note: string) =>
            ({ kind: 'scenario', test: 'smoke', bot, label, version, date, ok, value, better: 'lower', note });
          const hist = [e('mybot', 'mine:mybot', 'c09a182', now - 120, true, null, 'ticks'), e('mybot', 'mine:mybot', 'b3bccba', now - 900, false, null, 'failed: code errors'),
            e('mybot', 'mine:mybot', 'b3bccba', now - 4000, true, null, 'ticks')];
          return { rows: [
            { bot: 'mine:mybot', label: 'mybot', version: 'c09a182', runs: 1, passed: 1, best: null, last: hist[0] },
            { bot: 'mine:mybot', label: 'mybot', version: 'b3bccba', runs: 2, passed: 1, best: null, last: hist[1] },
          ], history: hist };
        }
        case 'scenario_read': {
          const path = (args as { path: string }).path;
          const file = path.split('/').pop()!;
          if (file.endsWith('.js')) return { path, file, text: 'module.exports.loop = function () {\n  // towers shoot at anything hostile\n};\n', editable: !path.startsWith('/x/'), code: [] };
          const tower = file.startsWith('tower');
          return { path, file, editable: !path.startsWith('/x/tower'),
            text: tower ? '# A target with towers next door\nname = "tower-target"\nabout = "A target with RCL 5 and two towers"\nticks = 200\n\n[[player]]\nname = "Target"\nroom = "W1N3"\ncode = "towers.js"\nrcl = 5\ntowers = 2\n'
              : `name = "${file.replace('.toml', '')}"\nabout = "Deploy and run 60 ticks without code errors"\nticks = 60\nsample_every = 5\n\n[[check]]\nname = "code errors"\nerrors = true\nexpect = "== 0"\n`,
            code: tower ? [['towers.js', true]] : [] };
        }
        case 'scenario_check': {
          const t = (args as { text: string }).text;
          if (!/^name\s*=/m.test(t)) return 'missing field `name`';
          if (/ticks\s*=\s*0\b/.test(t)) return 'ticks and sample_every must be above 0';
          const bad = [...t.matchAll(/expect\s*=\s*"([^"]*)"/g)].find((m) => !/^(==|!=|>=|<=|>|<)/.test(m[1]));
          return bad ? `expect "${bad[1]}": start with ==, !=, >=, <=, > or <` : null;
        }
        case 'scenario_templates':
          return { names: ['empty', 'smoke', 'tower-target', 'fresh-start'], reference: 'name = "tower-target"       # letters, digits, - and _\nticks = 300                  # how long to watch\n\n[[check]]\nexpect = "== 0"\n' };
        case 'scenario_create':
          return `/home/me/.config/stillsuit/scenarios/${(args as { name: string }).name}.toml`;
        case 'scenario_save':
          return null;
        case 'scenario_delete':
        case 'scenario_open_folder':
          return null;
        case 'fishbowl_presets':
          return [['balanced', { combat: 1, hostiles: 1, creeps: 1, own: 1, structures: 1, events: 1 }], ['combat', { combat: 2, hostiles: 2, creeps: 0.5, own: 0.3, structures: 0.3, events: 1.5 }],
            ['empire', { combat: 1, hostiles: 1.5, creeps: 0.3, own: 3, structures: 1, events: 1 }], ['growth', { combat: 0.5, hostiles: 1, creeps: 0.3, own: 1, structures: 3, events: 1 }],
            ['tour', { combat: 0, hostiles: 0, creeps: 0, own: 0, structures: 0, events: 1 }], ['custom', null]];
        case 'fishbowl_config_get':
          return { preset: 'combat', custom: { combat: 1, hostiles: 1, creeps: 1, own: 1, structures: 1, events: 1 }, pinned: ['W1N4'], excluded: ['W5N5'], bookmarks: ['W7N7', 'W6N4'],
            min_dwell: 12, max_dwell: 45, boost_for: 120, boosts: { nuke: 300, focus: 250, attack: 200, 'room-lost': 150, 'room-gained': 80, rcl: 60 },
            rule: [{ name: 'raid', pattern: 'Launching attack on (?P<room>[WE]\\d+[NS]\\d+)', boost: 150 }] };
        case 'fishbowl_status':
          startDemoRoom();
          return { profile: 'local', kind: 'local', url: 'http://127.0.0.1:21025', current: 'W7N7', locked: fbMock.locked, autopilot: fbMock.autopilot, preset: fbMock.preset, own_rooms: ['W1N4'], bookmarks: ['W7N7'], declared: [], player: 'u1',
            ranking: [{ room: 'W7N7', score: 46.5, reasons: ['combat (2 players)', '20 creeps'] }, { room: 'W1N4', score: 10, reasons: ['pinned', 'own room'] }, { room: 'W6N4', score: 6.5, reasons: ['13 creeps'] }] };
        case 'fishbowl_terrain':
          return demoTerrain();
        case 'fishbowl_map':
          return [];
        case 'fishbowl_start':
          startDemoRoom();
          return DEMO_ROOM;
        case 'memory_kinds':
          return ['creep', 'powerCreep', 'spawn', 'flag', 'room'];
        case 'object_memory': {
          // The game's places; harvester-1 and the room have memory, the spawn has none.
          const { kind, vars } = args as { kind: string; vars: Record<string, string> };
          const tpl = ({ creep: 'creeps.{name}', powerCreep: 'powerCreeps.{name}', spawn: 'spawns.{name}', flag: 'flags.{name}', room: 'rooms.{room}' } as Record<string, string>)[kind];
          const path = tpl?.replace(/\{(\w+)\}/g, (_, k: string) => vars[k] ?? '');
          const mem: Record<string, unknown> = {
            'creeps.harvester-1': { role: 'harvester', home: 'W7N7', working: true, source: 'c0ffee05', trips: 412 },
            'rooms.W7N7': { plan: { rcl: 4, extensions: [[22, 26], [23, 26]] }, lastAttack: 58300000 },
            'flags.Flag1': { purpose: 'claim', target: 'W8N7' },
          };
          return { source: 'game', templates: tpl ? [tpl] : [], entries: path ? [{ path, value: mem[path] ?? null }] : [] };
        }
        case 'open_memory': {
          const a = args as { name: string; shard: string | null; path: string };
          setTimeout(() => emit('open-memory', { profile: a.name, shard: a.shard, path: a.path }), 50);
          return null;
        }
        case 'open_power_creep': {
          const a = args as { name: string; creep: string };
          setTimeout(() => emit('open-power-creep', { profile: a.name, creep: a.creep }), 50);
          return null;
        }
        case 'world_status':
          return 'normal';
        case 'flag_name':
          return 'Flag2';
        case 'room_action':
          return null;
        case 'fishbowl_pick': {
          // Going to a room by hand: the room view hears of it as from the app (the demo room's objects stay).
          const room = (args as { room: string }).room;
          setTimeout(() => emit('fishbowl-room', { profile: 'local', room, reason: 'picked' }), 50);
          return null;
        }
        case 'fishbowl_step': {
          // The arrows: the neighbouring room of the demo room (W7N7; W counts up to the west, N to the north).
          const d = (args as { dir: string }).dir;
          const [x, y] = [7 + (d === 'west' ? 1 : d === 'east' ? -1 : 0), 7 + (d === 'north' ? 1 : d === 'south' ? -1 : 0)];
          setTimeout(() => emit('fishbowl-room', { profile: 'local', room: `W${x}N${y}`, reason: 'step' }), 50);
          return null;
        }
        case 'fishbowl_autopilot':
          fbMock.autopilot = (args as { on: boolean }).on;
          return null;
        case 'fishbowl_lock':
          fbMock.locked = (args as { locked: boolean }).locked;
          return null;
        case 'fishbowl_config_save':
          fbMock.preset = (args as { config: { preset: string } }).config.preset ?? fbMock.preset;
          return null;
        case 'api_examples':
          // Demo examples written for the mock, not taken from the documentation.
          return { fetched: now - 86400, examples: {
            Game: ["for (const name in Game.creeps) {\n  const creep = Game.creeps[name];\n  console.log(`${name} at ${creep.pos}`); // demo\n}"],
            'Creep.moveTo': ["const target = creep.pos.findClosestByRange(FIND_SOURCES_ACTIVE);\nif (target && creep.harvest(target) === ERR_NOT_IN_RANGE) {\n  creep.moveTo(target, { reusePath: 10 });\n}", "creep.moveTo(25, 25);"],
          } };
        case 'settings_export':
          return '/home/demo/stillsuit-settings-2026-12-07.json';
        case 'settings_open':
          // A file from another computer: profiles differ, one voice rule file is new, the tabs are the same.
          return { path: '/home/demo/stillsuit-settings-2026-12-07.json', app_version: '0.4.0', created: '2026-12-07T10:15:00Z',
            changes: [{ path: 'profiles.toml', state: 'changed' }, { path: 'rules/mmo.toml', state: 'new' }, { path: 'ui.toml', state: 'same' },
              { path: 'fishbowl/mmo.toml', state: 'changed' }, { path: 'scenarios/towers.js', state: 'new' }],
            ui: { 'stillsuit.worldmap.layer': 'minerals', 'stillsuit.rankings.scale': 'linear' } };
        case 'settings_import':
          return (args as { only: string[] }).only.some((p) => p !== 'rules/mmo.toml' && p !== 'scenarios/towers.js') ? '/home/demo/.config/stillsuit/backup-20261207-101800' : null;
        case 'open_url':
          // The browser would open this; the demo only notes it.
          console.info('open_url', (args as { url: string }).url);
          return null;
        case 'diag_get': {
          const info = { version: '0.2.0', os: 'Demo Linux 26.04', arch: 'x86_64', config_dir: '/home/me/.config/stillsuit', data_dir: '/home/me/.local/share/stillsuit',
            log_file: '/home/me/.local/share/stillsuit/logs/stillsuit.log',
            profiles: [{ name: 'local', kind: 'local', url: 'http://127.0.0.1:21025', shard: null, auth: 'password', has_login: true }, { name: 'mmo', kind: 'mmo', url: 'https://screeps.com', shard: 'shard3', auth: 'token', has_login: true }],
            log: ['2026-12-02 19:00:01 UTC info  STILLSUIT 0.2.0 started on Demo Linux 26.04 (x86_64)', '2026-12-02 19:05:12 UTC error not a folder: /tmp/x'],
            memory_mb: [142, 611], requests_last_minute: [['screeps.com', 12]],
            limits: [{ host: 'screeps.com', endpoint: '/api/game/market/orders-index', limit: 60, remaining: 53, reset: Math.floor(Date.now() / 1000) + 1100 },
              { host: 'screeps.com', endpoint: '/api/user/memory', limit: 1440, remaining: 1433, reset: Math.floor(Date.now() / 1000) + 4300 },
              { host: 'screeps.com', endpoint: '/api/game/market/stats', limit: 60, remaining: 0, reset: Math.floor(Date.now() / 1000) + 900 }] };
          return { info, text: `STILLSUIT 0.2.0\nSystem: Demo Linux 26.04 (x86_64)\n...` };
        }
        case 'diag_log':
          return null;
        case 'market_overview':
          // Made-up market.
          // As the MMO sends it: amounts and average prices (a private server sends buying/selling counts instead).
          return { credits: 1234567.891, index: [
              { resource: 'energy', count: 1065131723, buying: null, selling: null, avg_price: 36.81 }, { resource: 'O', count: 43372904, buying: null, selling: null, avg_price: 39.11 },
              { resource: 'XGHO2', count: 424275, buying: null, selling: null, avg_price: 10924.4 }, { resource: 'utrium_bar', count: 900, buying: 2, selling: 7, avg_price: null },
              { resource: 'pixel', count: 1464060, buying: null, selling: null, avg_price: 42391.1 }, { resource: 'battery', count: 12745218, buying: null, selling: null, avg_price: 374.7 } ],
            my_orders: [{ _id: 'm1', shard: 'shard3', type: 'sell', resourceType: 'O', price: 0.42, remainingAmount: 12000, totalAmount: 20000, roomName: 'W1N4', active: true },
              { _id: 'm2', shard: 'shard3', type: 'buy', resourceType: 'energy', price: 1.05, remainingAmount: 0, totalAmount: 50000, roomName: 'W1N4', active: false },
              { _id: 'm3', shard: 'shard1', type: 'sell', resourceType: 'H', price: 41.2, remainingAmount: 3000, totalAmount: 5000, roomName: 'E5S5', active: true }],
            // Kept from before, with a gap the tab closes by itself.
            money: { list: demoMoney(60).filter((_, k) => k < 20 || k >= 40), gaps: ['money19'], more: true, wait: null }, rooms: ['W1N4', 'W7N7'] };
        case 'market_terminal': {
          // W1N4 holds a little, W7N7 more and is cooling down; other rooms have no terminal.
          const r = (args as { room: string }).room;
          if (r === 'W1N4') return { store: { energy: 2500, O: 1800, XGHO2: 120 }, cooldown: 0 };
          if (r === 'W7N7') return { store: { energy: 60000, O: 25000, utrium_bar: 400 }, cooldown: 7 };
          return null;
        }
        case 'market_trade': {
          // The game's answer, as a console result line a tick later.
          const { name, shard, trade } = args as { name: string; shard: string | null; trade: { kind: string; order?: string; amount?: number } };
          const what = trade.kind === 'deal' ? `deal ${trade.amount} of order ${trade.order}` : trade.kind === 'create' ? 'buy order' : `${trade.kind} ${trade.order}`;
          setTimeout(() => emit('console', { profile: name, event: { kind: 'result', shard, lines: [`[STILLSUIT market] ${what}: OK`] } }), 900);
          return null;
        }
        case 'personalities_get':
          return null;
        case 'rivals_get': {
          const now = Date.now() / 1000;
          return [
            { name: 'Vexoxra', sightings: 214, rooms: ['W1N4', 'W2N4'], most: 6, fights: 5, theirs_lost: 17, ours_lost: 6, first_seen: now - 9 * 86_400, last_seen: now - 2 * 3600 },
            { name: 'Invader', sightings: 160, rooms: ['W1N4', 'W7N7'], most: 3, fights: 9, theirs_lost: 21, ours_lost: 2, first_seen: now - 12 * 86_400, last_seen: now - 40 * 60 },
            { name: 'Lunzor', sightings: 38, rooms: ['W7N7'], most: 1, fights: 0, theirs_lost: 0, ours_lost: 0, first_seen: now - 5 * 86_400, last_seen: now - 3 * 86_400 },
            { name: 'Quaqua', sightings: 12, rooms: ['W1N4'], most: 4, fights: 1, theirs_lost: 1, ours_lost: 3, first_seen: now - 2 * 86_400, last_seen: now - 30 * 3600 },
          ];
        }
        case 'diary_get': {
          const now = Math.floor(Date.now() / 1000);
          const h = 3600;
          const e = (ago: number, kind: string, room: string, more: Record<string, unknown> = {}) => ({ at: now - ago, kind, room, text: '', owner: null, level: null, theirs: null, ours: null, ...more });
          const series = (base: number, step: number) => Array.from({ length: 14 * 24 }, (_, i) => [now - (14 * 24 - i) * h, base + i * step]);
          return {
            entries: [
              e(2 * h, 'attack', 'W1N4', { owner: 'Vexoxra' }),
              e(1.5 * h, 'battle-end', 'W1N4', { owner: 'Vexoxra', theirs: 4, ours: 1 }),
              e(26 * h, 'rcl', 'W7N7', { level: 5 }),
              e(28 * h, 'attack', 'W7N7', { owner: 'Invader' }),
              e(29 * h, 'attack', 'W7N7', { owner: 'Invader' }),
              e(75 * h, 'room-gained', 'W2N4'),
              e(76 * h, 'server-down', null as unknown as string),
            ],
            values: { gcl: series(11.2, 0.003), storage_energy: series(180_000, 450), creeps: series(38, 0.02), cpu: series(31, 0.01) },
          };
        }
        case 'world_live': {
          // Made-up room maps, a tick every 1.5 s: walls, roads, sources, a controller and wandering creeps.
          // Rooms followed in full get the demo room's objects (the map channel then tells the same tiles).
          const { name: prof, rooms: list, detail } = args as { name: string; rooms: string[]; detail: string[] };
          liveMock.rooms = list;
          liveMock.detail = detail;
          liveMock.profile = prof;
          if (!liveMock.timer && list.length) {
            liveMock.timer = setInterval(() => {
              liveMock.tick++;
              const objects = (demoState(58_312_100 + liveMock.tick) as Record<string, unknown>[]).map(demoSlim).filter((o) => !!o);
              for (const room of liveMock.rooms) {
                const full = liveMock.detail.includes(room);
                emit('world-live', { profile: liveMock.profile, room, map: { layers: full ? demoLayers(objects) : demoLiveMap(room, liveMock.tick) }, error: null });
                if (full) emit('world-room', { profile: liveMock.profile, room, objects, users: { u1: 'stillsuit-test', u2: 'Neighbour' } });
              }
            }, 1500);
          }
          if (!list.length && liveMock.timer) {
            clearInterval(liveMock.timer);
            liveMock.timer = undefined;
          }
          return null;
        }
        case 'world_info':
          // A local server: one sector, W0–W10 and N0–N10 (its world-size says 12 × 12).
          if ((args as { name: string }).name !== 'mmo') return { shard: null, width: 12, height: 12, username: 'me', user_id: 'u1', own: ['W1N4'] };
          return { shard: (args as { shard: string | null }).shard ?? 'shard3', width: 122, height: 122, username: 'stillsuit-test', user_id: 'u1', own: ['W1N4', 'W7N7'] };
        case 'world_block': {
          // Made-up owners: a few players in clusters, some reservations, a novice zone, signs.
          const { bx, by, name: prof } = args as { bx: number; by: number; name: string };
          const local = prof !== 'mmo';
          const names = ['Tekra', 'Vexoxra', 'Lunzor', 'Quaqua', 'Mivex'];
          const out = [];
          for (let y = by * 20; y < by * 20 + 20; y++) {
            for (let x = bx * 20; x < bx * 20 + 20; x++) {
              const room = `${x < 0 ? `W${-x - 1}` : `E${x}`}${y < 0 ? `N${-y - 1}` : `S${y}`}`;
              const hw = (x < 0 ? -x - 1 : x) % 10 === 0 || (y < 0 ? -y - 1 : y) % 10 === 0;
              const v = Math.abs(Math.sin(x * 12.9898 + y * 78.233) * 43758.5453) % 1;
              const own = room === 'W1N4' || room === 'W7N7';
              const owner = own ? 'stillsuit-test' : !hw && v > 0.985 ? 'Invader' : !hw && v < 0.22 ? names[Math.floor(Math.abs(x * 3 + y * 7) / 9) % names.length] : null;
              const level = own ? (room === 'W1N4' ? 6 : 4) : owner ? (v < 0.07 ? 0 : 1 + Math.floor(v * 36) % 8) : null;
              const novice = !owner && x < -30 && y < -30;
              out.push({ room, exists: !local || (x >= -11 && x <= -1 && y >= -11 && y <= -1), owner, level, novice, respawn: false, zone_until: novice ? Date.now() + 9 * 86_400_000 : null,
                sign: owner && v < 0.12 ? 'Territory of the swarm' : null, sign_by: owner && v < 0.12 ? owner : null, power_enabled: v > 0.97,
                mineral: hw ? null : 'HOUKLZX'[Math.floor(v * 977) % 7], density: hw ? null : 1 + (Math.floor(v * 331) % 4) });
            }
          }
          // The first time slowly, as when the cache is empty; ?mock&limit: the server's limit is used up.
          if (new URLSearchParams(location.search).has('limit')) throw "/api/game/map-stats: the server's limit is used up; allowed again at 14:05:09";
          const kept = `${prof}|${bx}|${by}`;
          const at = mapBlocks.get(kept) ?? Date.now();
          if (!mapBlocks.has(kept)) await new Promise((r) => setTimeout(r, 1500));
          mapBlocks.set(kept, at);
          return { at, rooms: out, problem: null };
        }
        case 'world_reset':
          mapBlocks.clear();
          return null;
        case 'world_room': {
          const { room } = args as { room: string };
          const m = /^[WE](\d+)[NS](\d+)$/.exec(room);
          const a = m ? Number(m[1]) % 10 : 0;
          const b = m ? Number(m[2]) % 10 : 0;
          const keeper = a >= 4 && a <= 6 && b >= 4 && b <= 6 && !(a === 5 && b === 5);
          return { sources: keeper ? 3 : (a + b) % 3 === 0 ? 1 : 2, controller: !keeper, keeper_lairs: keeper ? 4 : 0, portals: a === 5 && b === 5 ? 3 : 0 };
        }
        case 'world_sources':
          return {};
        case 'world_sources_keep':
          return null;
        case 'world_players':
          return ['Tekra', 'Vexoxra', 'Lunzor', 'Quaqua', 'Mivex', 'Invader'].map((name, i) => ({ name, owned: Array.from({ length: 9 - i }, (_, n) => `W${n + 1}N${i + 1}`), reserved: i ? [`E${i}N3`] : [] }));
        case 'world_player': {
          // Anybody known has rooms; "nobody" is not there; the other names have rooms on another shard only.
          const { name: prof, username } = args as { name: string; username: string };
          await new Promise((r) => setTimeout(r, 400));
          const low = username.toLowerCase();
          if (low === 'nobody') return null;
          if (low === 'invader') return { name: 'Invader', gcl: null, places: [] };
          if (low === 'busy') throw '/api/user/find: the server\'s limit is used up; allowed again at 14:05:09';
          if (prof !== 'mmo') return { name: username, gcl: 4, places: [{ shard: null, owned: ['W3N7', 'W4N7'], reserved: ['W5N8'] }] };
          const elsewhere = [{ shard: 'shard1', owned: ['E5S5', 'E6S5'], reserved: [] }, { shard: 'shard2', owned: ['W40N12'], reserved: [] }];
          return { name: username, gcl: 27, places: low.startsWith('x') ? elsewhere : [...elsewhere.slice(0, 1), { shard: 'shard3', owned: ['W3N2', 'W4N2', 'W8N14', 'E3N6'], reserved: ['W5N2'] }] };
        }
        case 'world_ranks': {
          const { username } = args as { username: string };
          const h = [...username].reduce((n, c) => n * 31 + c.charCodeAt(0), 7) % 1500;
          return { season: new Date().toISOString().slice(0, 7), world: h + 1, power: h % 3 ? h * 2 + 5 : null };
        }
        case 'power_get': {
          const h = 3600_000;
          return {
            power: 436_738, level: 20, progress: (436_738 - 400_000) / 41_000, used: 3 + 6 + 1,
            game_times: { shard3: 58_312_100 },
            creeps: [
              { id: 'pc2', name: 'Basalt', class: 'operator', level: 5, shard: 'shard3', room: 'W7N7', age_time: 58_315_480, hits: 5200, hits_max: 6000,
                spawn_cooldown: null, delete_time: null,
                powers: [{ id: 1, name: 'Generate ops', level: 3 }, { id: 6, name: 'Operate extension', level: 2 }] },
              { id: 'pc1', name: 'Opal', class: 'operator', level: 2, shard: null, room: null, age_time: null, hits: null, hits_max: 3000,
                spawn_cooldown: Date.now() + 3 * h + 20 * 60_000, delete_time: null,
                powers: [{ id: 1, name: 'Generate ops', level: 1 }, { id: 19, name: 'Operate factory', level: 1 }] },
              { id: 'pc3', name: 'Flint', class: 'operator', level: 0, shard: null, room: null, age_time: null, hits: null, hits_max: 1000,
                spawn_cooldown: null, delete_time: Date.now() + 20 * h, powers: [] },
            ],
          };
        }
        case 'overview_get': {
          const { interval, stat } = args as { interval: number; stat: string };
          const n = interval === 1440 ? 7 : 8;
          const end = Math.floor(Date.now() / 60_000 / interval);
          const scale = { energyHarvested: 1, energyControl: 0.55, energyCreeps: 0.3, energyConstruction: 0.08, creepsProduced: 0.002, creepsLost: 0.0001, powerProcessed: 0 }[stat] ?? 1;
          const rooms: [string, string, number][] = [['shard3', 'W1N4', 2400], ['shard3', 'W7N7', 1700], ['shard1', 'E5S5', 600]];
          const series = rooms.map(([shard, room, base], ri) => {
            const points: [number, number][] = Array.from({ length: n }, (_, i) =>
              [(end - n + 1 + i) * interval * 60, Math.round(base * (interval / 8) * scale * (0.8 + 0.4 * Math.abs(Math.sin(i * 1.3 + ri))))]);
            return { shard, room, points, total: points.reduce((a, p) => a + p[1], 0) };
          }).sort((a, b) => b.total - a.total);
          const f = interval / 8;
          // ?emptystats: a server that answers without numbers (as a new season can).
          if (location.search.includes('emptystats')) return { interval, stat, series: [], totals: {}, shards: [] };
          return { interval, stat, series, shards: ['shard1', 'shard3'], totals: {
            energyHarvested: Math.round(37_000 * f), energyControl: Math.round(20_000 * f), energyCreeps: Math.round(11_000 * f),
            energyConstruction: Math.round(3_000 * f), creepsProduced: Math.round(70 * f), creepsLost: Math.round(3 * f) } };
        }
        case 'rankings_get': {
          const { mode, season } = args as { mode: string; season: string | null };
          return demoRankings(mode, season);
        }
        case 'rankings_page': {
          const { mode, offset } = args as { mode: string; offset: number };
          return demoBoardPage(mode, offset);
        }
        case 'market_money': {
          await new Promise((r) => setTimeout(r, 1500));
          demoRead += 20;
          return { list: demoMoney(demoRead), gaps: [], more: demoRead < 200, wait: demoRead === 120 ? Math.floor(Date.now() / 1000) + 5 : null };
        }
        case 'market_resource': {
          const r = (args as { resource: string }).resource;
          const base = r === 'energy' ? 36.8 : r === 'battery' ? 374.7 : r === 'XGHO2' ? 10924 : r === 'pixel' ? 4500 : 0.5;
          // As the official server: a resource's order book has no resourceType per order.
          const orders = Array.from({ length: 30 }, (_, i) => ({ _id: `o${i}`, type: i % 2 ? 'buy' : 'sell', price: +(base * (i % 2 ? 0.9 - i / 200 : 1.05 + i / 150)).toFixed(3), remainingAmount: 1000 * (i + 3), roomName: `W${i}N${i % 7}` }));
          if (r === 'O') orders[0]._id = 'm1';
          const stats = Array.from({ length: 14 }, (_, i) => ({ date: new Date(Date.now() - (13 - i) * 86400e3).toISOString().slice(0, 10), transactions: 50 + i * 3, volume: 200000 + 20000 * Math.sin(i), avgPrice: +(base * (1 + 0.1 * Math.sin(i / 2))).toFixed(3) }));
          return { orders, stats };
        }
        case 'bucket_record': {
          const a = args as { name: string; on: boolean };
          bucketMock[a.name] = a.on;
          return null;
        }
        case 'history_events': {
          const now = Math.floor(Date.now() / 1000);
          const e = (ago: number, kind: string, room: string, text: string) => ({ at: now - ago * 3600, kind, room, text, owner: null, level: null, theirs: null, ours: null });
          return [e(75, 'room-gained', 'W2N4', 'room W2N4 gained'), e(29, 'attack', 'W7N7', '2 hostile creeps in W7N7 (Invader)'), e(9, 'attack', 'W1N4', '4 hostile creeps in W1N4 (Vexoxra)'), e(8.95, 'attack', 'W7N7', '1 hostile creeps in W7N7 (Vexoxra)')]
            .filter((x) => x.at >= (args as { since: number }).since);
        }
        case 'history_rooms': {
          // Made-up rooms, one of which reached a level 5 hours ago; harvest only on the official server.
          const a = args as { name: string; since: number };
          const end = Math.floor(Date.now() / 1000);
          const mmo = a.name === 'mmo';
          const out: Record<string, [number, number][]> = {};
          const list: [string, string, number][] = mmo ? [['W1N4', 'shard3', 8], ['W7N7', 'shard3', 6], ['W2N4', 'shard3', 4], ['E11S8', 'shard3', 7], ['E3N2', 'shard1', 5]] : [['W1N4', '', 6], ['W2N4', '', 3]];
          list.forEach(([room, shard, level], i) => {
            const put = (name: string, f: (t: number, day: number) => number) => {
              const pts: [number, number][] = [];
              for (let t = Math.max(a.since, end - 30 * 86400); t <= end; t += end - t > 48 * 3600 ? 3600 : 300) {
                if (t > end - 20 * 3600 && t < end - 14 * 3600) continue;
                pts.push([t, Math.max(0, f(t, Math.sin((t / 86400) * 2 * Math.PI + i)))]);
              }
              out[`${room}/${name}${shard ? `@${shard}` : ''}`] = pts;
            };
            const up = end - 5 * 3600;
            put('level', (t) => (i === 1 && t < up ? level - 1 : level));
            put('creeps', (_, d) => Math.round(12 + level + 4 * d));
            if (level > 3) put('storage', (_, d) => level * 60_000 + 40_000 * d);
            put('spawning', (t, d) => (t < end - 48 * 3600 ? 40 + 8 * i + 12 * d : Math.random() < 0.4 + 0.08 * i ? 100 : 0));
            if (mmo) put('harvest', (_, d) => 9000 + 900 * i + 1100 * d + 600 * Math.random());
            if (level < 8) {
              put('progress', (t) => (i === 1 ? (t < up ? 100 - (up - t) / 30000 : (t - up) / 3600) : 20 + 10 * i + (t - end) / 90000));
              put('upgrade', (_, d) => 14 + 3 * i + 3 * d + 2 * Math.random());
            }
          });
          return out;
        }
        case 'history_get': {
          // Made-up curves over 30 days with a gap (the app was closed for a while).
          const a = args as { name: string; metrics: string[]; since: number };
          const end = Math.floor(Date.now() / 1000);
          const out: Record<string, [number, number][]> = {};
          for (const m of a.metrics) {
            const pts: [number, number][] = [];
            // The bucket: none for all shards together, and none where it is not asked for.
            if (m === 'bucket' || (m === 'tick' && a.name === 'mmo') || (m.startsWith('bucket') && !bucketMock.mmo)) continue;
            for (let t = Math.max(a.since, end - 30 * 86400); t <= end; t += end - t > 48 * 3600 ? 3600 : 300) {
              if (t > end - 20 * 3600 && t < end - 14 * 3600) continue;
              const day = Math.sin(t / 86400 * 2 * Math.PI);
              const [base, shard] = m.split('@');
              const f = shard === 'shard1' ? 0.25 : shard === 'shard3' ? 0.75 : 1;
              const raw = base === 'cpu' ? 14 + 3 * day + Math.random() : base === 'memory' ? 820 + 40 * day : base === 'gcl' ? 12 + (t - (end - 30 * 86400)) / (30 * 86400) * 0.9
                : base === 'storage_energy' ? 600000 + 150000 * day : base === 'storage_used' ? 1700000 + 100000 * day : base === 'creeps' ? 120 + Math.round(10 * day)
                : base === 'gpl' ? 3 + (t - (end - 30 * 86400)) / (30 * 86400) * 0.6 : base === 'credits' ? 4.2e6 + (t - (end - 30 * 86400)) * 1.4 + 2e5 * day : base === 'harvest' ? 52000 + 6000 * day + 3000 * Math.random()
                : base === 'upgrade' ? 61 + 9 * day + 5 * Math.random() : base === 'tick' ? (3.4 + 0.4 * day + 0.2 * Math.random()) / f : 8;
              const v = base === 'bucket' ? (shard === 'shard3' ? Math.min(10000, 8300 + 2600 * day) : 10000) : base === 'gcl' ? raw : raw * f;
              pts.push([t, v]);
            }
            out[m] = pts;
          }
          return out;
        }
        case 'empire_get': {
          // Made-up rooms: a ring of walls with exits, a swamp, and a few buildings.
          let terrain = '';
          for (let i = 0; i < 2500; i++) {
            const x = i % 50, y = (i / 50) | 0;
            const edge = x < 2 || y < 2 || x > 47 || y > 47;
            terrain += edge && !(x > 20 && x < 30) ? '1' : x > 30 && y > 30 && x < 40 ? '2' : '0';
          }
          const features = [['controller', 25, 10], ['source', 12, 30], ['source', 38, 15], ['mineral', 40, 40], ['spawn', 25, 25], ['storage', 26, 27], ['tower', 24, 27],
            ...Array.from({ length: 10 }, (_, i) => ['extension', 22 + (i % 5), 21 + Math.floor(i / 5)]), ...Array.from({ length: 12 }, (_, i) => ['road', 25, 26 + i])];
          const sketch = { terrain, features };
          const rooms = [
            { room: 'W7N7', level: 4, progress: 0.62, downgrade_in: 3200, safe_mode_for: null, energy: 900, energy_capacity: 1300, storage_energy: 42000, storage_used: 51000, storage_capacity: 1000000, terminal_used: null, spawns: 1, spawning: [], towers: 1, own_creeps: 9, hostile_creeps: 3, invaders: 0, construction_sites: 2, warnings: ['3 hostile creeps', 'downgrade in 3200 ticks'], ...sketch },
            { room: 'W1N4', level: 6, progress: 0.31, downgrade_in: 140000, safe_mode_for: null, energy: 2300, energy_capacity: 2300, storage_energy: 180000, storage_used: 260000, storage_capacity: 1000000, terminal_used: 48000, spawns: 2, spawning: ['Hauler12'], towers: 3, own_creeps: 21, hostile_creeps: 0, invaders: 0, construction_sites: 0, warnings: [], ...sketch },
            { room: 'W2N4', level: 2, progress: 0.8, downgrade_in: 9000, safe_mode_for: 4200, energy: 300, energy_capacity: 550, storage_energy: null, storage_used: null, storage_capacity: null, terminal_used: null, spawns: 1, spawning: [], towers: 0, own_creeps: 4, hostile_creeps: 0, invaders: 0, construction_sites: 5, warnings: [], terrain: '', features: [] },
          ];
          if ((args as { name: string }).name === 'mmo') {
            return [
              { shard: 'shard1', game_time: 41220007, problems: [], rooms: rooms.slice(2).map((r) => ({ ...r, room: 'E5S5' })) },
              { shard: 'shard3', game_time: 58312100, problems: [], rooms: rooms.slice(0, 2) },
            ];
          }
          return [{ shard: null, game_time: 624510, problems: [], rooms }];
        }
        case 'shards_get':
          return (args as { name: string }).name === 'mmo' ? { start: 'shard3', shards: demoShards() } : { start: null, shards: [] };
        case 'shard_color_set': {
          const a = args as { shard: string; color: string | null };
          if (a.color) shardColors[a.shard] = a.color;
          else delete shardColors[a.shard];
          return null;
        }
        case 'memory_get':
          // Demo memory, made up for the mock. A read of creeps.Harvester1.working answers as if the bot changed it.
          if ((args as { path?: string })?.path === 'creeps.Harvester1.working') return false;
          if ((args as { path?: string })?.path === 'creeps.Harvester1.role') return 'harvester';
          {
            const mem: unknown = { creeps: { Harvester1: { role: 'harvester', home: 'W1N4', working: true }, Upgrader1: { role: 'upgrader', home: 'W1N4' },
                'harvester-1': { role: 'harvester', home: 'W7N7', working: true, source: 'c0ffee05', trips: 412 } },
              rooms: { W1N4: { plan: { rcl: 5, spawns: [[25, 25]] }, 'dotted.key': 1 } }, stats: { cpu: [12.1, 11.8, 13.0], tick: 624500 } };
            // A path is looked up in the demo memory; a missing one answers null, as the server does.
            const path = String((args as { path?: string })?.path ?? '');
            return path ? path.split('.').reduce<unknown>((v, k) => (v && typeof v === 'object' ? ((v as Record<string, unknown>)[k] ?? null) : null), mem) : mem;
          }
        case 'memory_set':
        case 'segment_set':
          return null;
        case 'segment_get':
          return '{"version":3,"rooms":["W1N4","W2N4"]}';
        case 'ui_prefs_get':
          return { file: '/home/me/.config/stillsuit/ui.toml', problem: null, prefs: { hidden: [], tabs: [{ name: 'Wiki', url: 'https://wiki.screepspl.us/' }] } };
        case 'ui_prefs_save':
        case 'open_web_window':
          return null;
        case 'links_list':
          return { user_file: '/home/me/.config/stillsuit/links.toml', problem: null, groups: [
            { name: 'Official', links: [{ title: 'Screeps', url: 'https://screeps.com/', about: 'Start page for World and Arena.', tags: ['tip'] }, { title: 'API reference', url: 'https://docs.screeps.com/api/', about: 'Every game object, method and constant.' }] },
            { name: 'Community', links: [{ title: 'Screeps Discord', url: 'https://discord.gg/screeps', about: 'The community chat.', tags: ['tip', 'active'] }, { title: 'Overmind', url: 'https://github.com/bencbartlett/Overmind', about: 'A well-documented bot.', tags: ['TS'] }, { title: 'Forum', url: 'https://screeps.com/forum/', about: 'Read-only archive.', tags: ['archive'] }, { title: 'Screeps Wiki', url: 'https://wiki.screepspl.us/', about: 'Community wiki.' }] },
            { name: 'Server mods', links: [{ title: 'screepsmod-market', url: 'https://www.npmjs.com/package/screepsmod-market', about: 'Alternative NPC market with fixed or random prices from market.yml.', tags: ['tip'] }, { title: '@randomencounter/screepsmod-fast-build', url: 'https://www.npmjs.com/package/@randomencounter/screepsmod-fast-build', about: 'Cheaper construction and faster controller progress for testing.', tags: ['active'] }, { title: 'screepsmod-konami', url: 'https://www.npmjs.com/package/screepsmod-konami', about: 'Lowers energy costs of creeps, buildings and upgrades.', tags: ['archive'] }] },
          ] };
        case 'bots_list':
          return [
            { entry: { id: 'overmind', name: 'Overmind', author: 'Ben Bartlett', license: 'MIT', homepage: 'https://github.com/bencbartlett/Overmind', about: 'A large TypeScript bot (last change 2019); built from source in a container.',
              source: { kind: 'git', repo: 'https://github.com/bencbartlett/Overmind.git', commit: '5eca49a0d988a1f810a11b9c73d4d8961efca889', image: 'node:10-buster', build: 'npm install && npx rollup -c', modules: 'dist' } },
              version: '5eca49a0d988', copyleft: false, needs_docker: true, user: false, installed: null },
            { entry: { id: 'tooangel', name: 'TooAngel', author: 'TooAngel', license: 'AGPL-3.0', homepage: 'https://github.com/TooAngel/screeps', about: 'A long-running, actively maintained bot.',
              source: { kind: 'npm', package: 'screeps-bot-tooangel', version: '1.5.2', modules: 'src' } }, version: '1.5.2', copyleft: true, needs_docker: false, user: false,
              installed: { id: 'tooangel', version: '1.5.2', fetched: now - 3600, modules: 89, bytes: 457000 } },
            { entry: { id: 'zeswarm', name: 'ZeSwarm', author: 'ags131', license: 'ISC', homepage: '', about: 'A small swarm bot.',
              source: { kind: 'npm', package: 'screepsbot-zeswarm', version: '1.0.3', modules: 'src' } }, version: '1.0.3', copyleft: false, needs_docker: false, user: false,
              installed: { id: 'zeswarm', version: '1.0.3', fetched: now - 7200, modules: 4, bytes: 33000 } },
          ];
        case 'bot_detect':
          return { id: 'my-bot', name: 'my-bot', author: '', license: 'MIT', homepage: '', about: 'Detected from the demo input.',
            source: { kind: 'local', path: String((args as { input?: string })?.input ?? '/home/me/my-bot'), modules: 'dist' } };
        case 'bot_save':
          return '/home/me/.config/stillsuit/bots/my-bot.toml';
        case 'bench_server_status':
          return { url: 'http://127.0.0.1:21035', up: true };
        case 'first_run':
          return location.search.includes('wizard');
        case 'profile_details':
          return [
            { name: 'local', is_default: true, has_login: true, managed: false, compose_in_use: '/home/me/screeps/docker-compose.yml',
              profile: { kind: 'local', url: 'http://127.0.0.1:21025', branch: 'default', auth: 'password', username: 'me', compose_file: '/home/me/screeps/docker-compose.yml', bot: 'mybot' } },
            { name: 'mmo', is_default: false, has_login: true, managed: false, compose_in_use: null,
              profile: { kind: 'mmo', url: 'https://screeps.com', shard: 'shard3', branch: 'main', auth: 'token' } },
            ...mockServers.filter((m) => m.imported_from).map((m) => ({ name: m.name, is_default: false, has_login: false, managed: true, compose_in_use: null,
              profile: { kind: 'local', url: `http://127.0.0.1:${m.port}`, branch: 'default', auth: 'none', server: m.name } })),
          ];
        case 'profile_login_as':
          return (args as { username: string }).username;
        case 'local_players':
          return ['mybot', 'Neighbour'];
        case 'local_auto_login':
          return 'me';
        case 'local_set_password':
          return (args as { username: string }).username;
        case 'profile_delete':
          return null;
        case 'local_status':
          return { dir: '/home/me/.local/share/stillsuit/server', written: [], steam_key: false };
        case 'docker_checks':
          return [
            { id: 'docker', name: 'Docker', level: 'ok', detail: 'Docker version 29.1.3' },
            { id: 'daemon', name: 'Docker daemon', level: 'ok', detail: 'running, version 29.1.3' },
            { id: 'compose', name: 'Docker Compose', level: 'ok', detail: '2.40.3' },
          ];
        case 'plugin:app|version':
          return '0.1.0';
        case 'update_check':
          return null;
        case 'scenario_running':
          return null;
        case 'mybots_list':
          return mockBots;
        case 'mybot_save': {
          const a = args as { original: string | null; input: { name: string; dir: string; build: string | null } };
          const i = mockBots.findIndex((b) => b.name === (a.original ?? a.input.name));
          const b = { ...a.input, found: true, git: null, profiles: [] as string[] };
          if (i >= 0) mockBots[i] = { ...mockBots[i], ...b, profiles: mockBots[i].profiles };
          else mockBots.push(b);
          return null;
        }
        case 'mybot_remove':
          mockBots = mockBots.filter((b) => b.name !== (args as { name: string }).name);
          return null;
        case 'mybot_build':
          return { modules: ['main', 'utils'], bytes: 48213, git: { commit: 'c09a182', subject: 'v3', dirty: false } };
        case 'bot_deploy':
          await new Promise((r) => setTimeout(r, 600));
          return { branch: 'default', at: now, bytes: 48213, modules: ['main', 'utils'], bot: 'mybot c09a182' };
        case 'branches_list':
          return ['default', 'dev', 'main'].map((b) => ({ name: b, active: b === (mockBranch[(args as { name: string }).name] ?? 'default') }));
        case 'branch_activate': {
          const a = args as { name: string; branch: string };
          mockBranch[a.name] = a.branch;
          return null;
        }
        case 'deploy_history': {
          const rec = (ago: number, bot: string, subject: string | null, kept: boolean, more = {}) => ({ kept, record: { branch: 'default', at: now - ago, bytes: 48213, modules: ['main', 'utils'], bot, git: subject ? { commit: 'c09a182', subject, dirty: false } : null, ...more } });
          return (args as { profile: string }).profile === 'local' ? [...mockBack,
            rec(1800, 'mybot 0.2.0 (c09a182)', 'Haulers take the shorter way', true), rec(86400, 'mybot 0.2.0 (b3bccba)', 'Towers save energy', true),
            rec(2 * 86400, 'mybot 0.1.9 (9f00aa1)', 'New spawn order', true), rec(3 * 86400, 'TooAngel 1.5.2', null, true),
            rec(9 * 86400, 'mybot 0.1.8 (1234abc)', 'First remote room', false), rec(20 * 86400, 'mybot 0.1.7 (77aa001)', 'Walls', false)] : [];
        }
        case 'deploy_back': {
          const r = { branch: 'default', at: now, bytes: 48213, modules: ['main', 'utils'], bot: 'mybot 0.2.0 (b3bccba)', git: null, back_to: (args as { at: number }).at };
          mockBack.unshift({ kept: true, record: r });
          return r;
        }
        case 'scenario_run': {
          const a = args as { path: string; bot: string | null; opponent: string | null; restore: boolean | null; speedrunMod: string | null; goal: number | null };
          mockStop = false;
          mockRunStart = demoTick;
          const say = (line: string) => emit('scenario-log', { scenario: 'mock', line });
          say(`mock: ${a.bot ?? 'no bot'}, goal ${a.goal ?? 'as named'}, mod ${a.speedrunMod ?? 'as named'}, against ${a.opponent ?? 'nobody'}, restore ${a.restore ?? 'as the scenario says'}`);
          const splits: { rcl: number; tick: number; stats: null }[] = [];
          for (let rcl = 2; rcl <= (a.goal ?? 2) && !mockStop; rcl++) {
            for (let i = 0; i < 8 && !mockStop; i++) await new Promise((r) => setTimeout(r, 100));
            if (mockStop) break;
            splits.push({ rcl, tick: 300 * rcl ** 2, stats: null });
            say(`RCL ${rcl} at tick ${300 * rcl ** 2}`);
          }
          mockRunStart = null;
          const last = mockScenarioList().find((x) => x.path === a.path)?.last;
          if (!last) throw 'mock: no report';
          return { ...last, ok: !mockStop, ended_by: mockStop ? 'stopped by you' : last.ended_by, runs: [{ rooms: [], ok: !mockStop, ticks: 0, ended_by: '', value: null, winner: null, seconds: 1, error: null, splits }] };
        }
        case 'scenario_reports': {
          if ((args as { bot: string | null }).bot && (args as { bot: string }).bot !== `mine:${mockBots[0]?.name ?? 'mybot'}`) return [];
          const name = (args as { name: string }).name;
          if (name !== 'smoke') {
            const item = mockScenarioList().find((x) => x.name === name);
            return item?.last ? [item.last] : [];
          }
          const more = { runs: [], value: null, better: 'lower', duel: null, opponent: null, place: 'world' };
          return [
            { ...more, scenario: 'smoke', profile: 'local', started: now - 900, git: { commit: 'b3bccba', subject: 'v2', dirty: false }, played: { key: `mine:${mockBots[0]?.name ?? 'mybot'}`, label: mockBots[0]?.name ?? 'mybot', version: 'b3bccba' }, ticks_run: 65, seconds: 53, ended_by: 'ticks', ok: false, checks: [{ name: 'code errors', expect: '== 0', value: 2, ok: false }], events: [{ tick: 7, kind: 'error', text: 'Error: x' }, { tick: 52, kind: 'error', text: 'Error: x' }], error: null },
            { ...more, scenario: 'smoke', profile: 'local', started: now - 120, git: { commit: 'c09a182', subject: 'v3', dirty: false }, played: { key: `mine:${mockBots[0]?.name ?? 'mybot'}`, label: mockBots[0]?.name ?? 'mybot', version: 'c09a182' }, ticks_run: 64, seconds: 52, ended_by: 'ticks', ok: true, checks: [{ name: 'code errors', expect: '== 0', value: 0, ok: true }], events: [], error: null },
          ];
        }
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}
