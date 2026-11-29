// Fishbowl window: shows the room the Rust chooser picks, with @screeps/renderer.
// Order matters: the renderer bundle sets window.PIXI, which the metadata bundle needs.
import '@screeps/renderer';
import '@screeps/renderer-metadata';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import './fishbowl.css';

type Obj = { _id: string; type: string; x: number; y: number; room: string; [k: string]: unknown };
type Users = Record<string, { _id?: string; username?: string; color?: string; [k: string]: unknown }>;
type RoomUpdate = { room: string; objects: Obj[]; users: Users; game_time: number | null };
type RoomChange = { profile: string; room: string; reason: string };
type Status = {
  profile: string | null;
  kind: 'local' | 'private' | 'mmo' | null;
  url: string | null;
  current: string | null;
  locked: boolean;
  autopilot: boolean;
  preset: string;
  own_rooms: string[];
  bookmarks: string[];
  declared: string[];
  ranking: { room: string; score: number; reasons: string[] }[];
};
type MapCell = {
  room: string; exists: boolean | null; owner: string | null; level: number | null; own: boolean;
  current: boolean; pinned: boolean; excluded: boolean; bookmarked: boolean; score: number;
};

const w = window as any;
const GameRenderer = w.GameRenderer;
const metadata = w.RENDERER_METADATA;

// Every texture the metadata names ships in @screeps/renderer-metadata/images.
const images = import.meta.glob('../../../node_modules/@screeps/renderer-metadata/images/*.{svg,png}', {
  eager: true,
  query: '?url',
  import: 'default',
}) as Record<string, string>;
const resourceMap: Record<string, string> = {};
for (const [path, url] of Object.entries(images)) resourceMap[path.split('/').pop()!.replace(/\.(svg|png)$/, '')] = url;

const VIEW_BOX = 5000; // 50 cells * CELL_SIZE
const FIRST_STATE_TIMEOUT = 3000;
// PixiJS picks its loader by file extension, so the badge URL ends in .svg (served by the app's srv:// scheme).
const BADGE_URL = navigator.userAgent.includes('Windows') ? 'http://srv.localhost/badge/%1.svg' : 'srv://localhost/badge/%1.svg';

const $ = (id: string) => document.getElementById(id)!;
const showError = (e: unknown) => ($('error').textContent = String(e instanceof Error ? e.message : e));
window.addEventListener('unhandledrejection', (e) => showError(e.reason));

// ---- frame timing ----
const frames: number[] = [];
let lastFrame = performance.now();
let worstSince: { since: number; worst: number } | null = null;
function onFrame(now: number) {
  const dt = now - lastFrame;
  lastFrame = now;
  frames.push(dt);
  if (frames.length > 240) frames.shift();
  if (worstSince) worstSince.worst = Math.max(worstSince.worst, dt);
  requestAnimationFrame(onFrame);
}
requestAnimationFrame(onFrame);
const fps = () => {
  const s = [...frames].sort((a, b) => a - b);
  const mean = s.reduce((a, b) => a + b, 0) / (s.length || 1);
  return { fps: +(1000 / mean).toFixed(1), p95: +(s[Math.floor(s.length * 0.95)] ?? 0).toFixed(1) };
};

// ---- helpers ----
function terrainObjects(room: string, encoded: string) {
  const out: { type: string; room: string; x: number; y: number }[] = [];
  for (let i = 0; i < 2500; i++) {
    const v = encoded.charCodeAt(i) - 48;
    const x = i % 50;
    const y = (i / 50) | 0;
    if (v & 1) out.push({ type: 'wall', room, x, y });
    else if (v & 2) out.push({ type: 'swamp', room, x, y });
  }
  return out;
}

// The server sends no player colours; the renderer needs one per user for ramparts.
function colourUsers(users: Users): Users {
  for (const u of Object.values(users)) {
    if (u.color || !u.username) continue;
    let h = 0;
    for (const c of u.username) h = (h * 31 + c.charCodeAt(0)) >>> 0;
    u.color = hsl(h % 360, 0.7, 0.55);
  }
  return users;
}
function hsl(h: number, s: number, l: number) {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const c = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(c * 255).toString(16).padStart(2, '0');
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

// ---- renderer ----
let renderer: any;
let size = 0;

async function createRenderer() {
  size = Math.floor(Math.min(window.innerWidth, window.innerHeight));
  // WebKitGTK uploads images decoded with createImageBitmap (PixiJS's default, in a worker) into the wrong GPU
  // textures: the tiled floor then showed pieces of other textures. Plain image elements upload correctly.
  w.PIXI.Assets.setPreferences({ preferWorkers: false, preferCreateImageBitmap: false });
  GameRenderer.compileMetadata(metadata);
  renderer = new GameRenderer({
    size: { width: size, height: size },
    resourceMap,
    countMetrics: true,
    autoStart: true,
    backgroundColor: 0x0d0e10,
    worldConfigs: {
      metadata,
      CELL_SIZE: 100,
      ROOM_SIZE: 50,
      VIEW_BOX,
      RENDER_SIZE: { width: 2048, height: 2048 },
      BADGE_URL,
      lighting: 'normal',
      gameData: {
        player: null,
        showCreepSpeech: true,
        showFlagsNames: true,
        showMyNames: { creeps: false, spawns: true },
        showEnemyNames: { creeps: false, spawns: true },
        swampTexture: 'animated',
      },
    },
  });
  await renderer.init($('stage'));
  renderer.zoomLevel = size / VIEW_BOX;
}

let resizeTimer: ReturnType<typeof setTimeout> | undefined;
window.addEventListener('resize', () => {
  clearTimeout(resizeTimer);
  resizeTimer = setTimeout(() => {
    if (!renderer) return;
    size = Math.floor(Math.min(window.innerWidth, window.innerHeight));
    renderer.resize({ width: size, height: size });
    renderer.zoomLevel = size / VIEW_BOX;
  }, 150);
});

// ---- room switching ----
let shown = '';
let waitingFirst = false;
let lastStateAt = 0;
let switchStarted = 0;
let onVisible: ((ms: number) => void) | null = null;
let firstStateTimer: ReturnType<typeof setTimeout> | undefined;

function reveal() {
  if (!waitingFirst) return;
  waitingFirst = false;
  clearTimeout(firstStateTimer);
  $('veil').classList.add('open');
  const ms = Math.round(performance.now() - switchStarted);
  onVisible?.(ms);
  onVisible = null;
}

async function switchTo(room: string, reason: string) {
  switchStarted = performance.now();
  if (document.activeElement !== $('room')) ($('room') as HTMLInputElement).value = room;
  $('reason').textContent = reason;
  // A short fade hides the 0.2–0.3 s hitch of building the new scene.
  $('veil').classList.remove('open');
  shown = room;
  waitingFirst = true;
  const [terrain] = await Promise.all([invoke<string>('fishbowl_terrain', { room }), new Promise((r) => setTimeout(r, 220))]);
  if (shown !== room) return;
  renderer.erase();
  renderer.setTerrain(terrainObjects(room, terrain));
  firstStateTimer = setTimeout(reveal, FIRST_STATE_TIMEOUT);
  refreshPicker();
}

function onState(s: RoomUpdate) {
  if (!renderer || s.room !== shown) return;
  const now = performance.now();
  const tick = waitingFirst ? 0 : Math.min(1500, now - lastStateAt);
  lastStateAt = now;
  renderer.applyState({ objects: s.objects, users: colourUsers(s.users), gameTime: s.game_time ?? undefined }, tick);
  if (waitingFirst) requestAnimationFrame(() => requestAnimationFrame(reveal));
}

// ---- HUD ----
let st: Status | null = null;
let mapOpen = false;
const MAP_RADIUS = 3;

function option(value: string, text: string, selected: boolean) {
  const o = document.createElement('option');
  o.value = value;
  o.textContent = text;
  o.selected = selected;
  return o;
}

function group(label: string, items: HTMLOptionElement[]) {
  const g = document.createElement('optgroup');
  g.label = label;
  g.append(...items);
  return g;
}

async function refreshPicker() {
  st = await invoke<Status>('fishbowl_status');
  $('lock').setAttribute('aria-pressed', String(st.locked));
  $('lockmark').hidden = !st.locked;
  const auto = $('autopilot');
  auto.setAttribute('aria-pressed', String(st.autopilot));
  auto.textContent = st.autopilot ? `Autopilot · ${st.preset}` : 'Autopilot paused — resume';
  auto.classList.toggle('paused', !st.autopilot);
  const marked = !!shown && st.bookmarks.includes(shown);
  $('bookmark').textContent = marked ? '★' : '☆';
  $('bookmark').setAttribute('aria-pressed', String(marked));
  const picker = $('picker') as HTMLSelectElement;
  const groups: HTMLElement[] = [option('', 'Jump to…', false)];
  if (st.own_rooms.length) groups.push(group('Own rooms', st.own_rooms.map((r) => option(r, r, false))));
  if (st.bookmarks.length) groups.push(group('Bookmarks', st.bookmarks.map((r) => option(r, r, false))));
  if (st.declared.length) groups.push(group('Declared by the bot', st.declared.map((r) => option(r, r, false))));
  if (st.ranking.length)
    groups.push(group('Most going on', st.ranking.map((r) => option(r.room, `${r.room} · ${r.score} · ${r.reasons.slice(0, 2).join(', ')}`, false))));
  picker.replaceChildren(...groups);
  picker.value = '';
  document.title = `STILLSUIT room view · ${st.profile ?? ''}`;
  if (mapOpen) drawMap();
  return st;
}

async function drawMap() {
  const cells = await invoke<MapCell[]>('fishbowl_map', { radius: MAP_RADIUS }).catch((e) => (showError(e), [] as MapCell[]));
  const map = $('map');
  map.style.gridTemplateColumns = `repeat(${MAP_RADIUS * 2 + 1}, 40px)`;
  map.replaceChildren(
    ...cells.map((c) => {
      const b = document.createElement('button');
      b.textContent = c.room;
      const state = c.exists === false ? 'none' : c.own ? 'own' : c.owner ? 'taken' : '';
      b.className = [state, c.current && 'current', c.pinned && 'pinned', c.excluded && 'excluded'].filter(Boolean).join(' ');
      b.title = [c.room, c.owner ? `${c.owner}${c.level ? ` RCL ${c.level}` : ''}` : c.exists === false ? 'no room' : 'free',
        c.score ? `score ${c.score}` : '', c.pinned ? 'pinned' : '', c.excluded ? 'excluded' : ''].filter(Boolean).join(' · ');
      b.disabled = c.exists === false;
      b.onclick = () => goTo(c.room);
      return b;
    }),
  );
}

const goTo = (room: string) => invoke('fishbowl_pick', { room: room.trim().toUpperCase() }).catch(showError);
const step = (dir: string) => invoke('fishbowl_step', { dir }).catch(showError);

$('goto').addEventListener('submit', (e) => {
  e.preventDefault();
  goTo(($('room') as HTMLInputElement).value);
  ($('room') as HTMLInputElement).blur();
});
$('room').addEventListener('blur', () => ($('room') as HTMLInputElement).value = shown);
$('picker').addEventListener('change', (e) => {
  const v = (e.target as HTMLSelectElement).value;
  if (v) goTo(v);
});
for (const d of ['north', 'east', 'south', 'west']) $(`edge-${d}`).addEventListener('click', () => step(d));

const toggleAutopilot = async () => {
  await invoke('fishbowl_autopilot', { on: !st?.autopilot });
  refreshPicker();
};
const toggleLock = async () => {
  await invoke('fishbowl_lock', { locked: !st?.locked });
  refreshPicker();
};
const toggleMap = () => {
  mapOpen = !mapOpen;
  $('map').hidden = !mapOpen;
  $('mapbtn').setAttribute('aria-pressed', String(mapOpen));
  if (mapOpen) drawMap();
};
const toggleBookmark = async () => {
  if (!st?.profile || !shown) return;
  const cfg = await invoke<{ bookmarks: string[] }>('fishbowl_config_get', { profile: st.profile });
  cfg.bookmarks = cfg.bookmarks.includes(shown) ? cfg.bookmarks.filter((r) => r !== shown) : [...cfg.bookmarks, shown];
  await invoke('fishbowl_config_save', { profile: st.profile, config: cfg }).catch(showError);
  refreshPicker();
};
const toggleFull = async () => {
  const win = getCurrentWindow();
  await win.setFullscreen(!(await win.isFullscreen()));
};
$('autopilot').addEventListener('click', toggleAutopilot);
$('lock').addEventListener('click', toggleLock);
$('mapbtn').addEventListener('click', toggleMap);
$('bookmark').addEventListener('click', toggleBookmark);
$('full').addEventListener('click', () => toggleFull().catch(showError));
const ARROWS: Record<string, string> = { ArrowUp: 'north', ArrowRight: 'east', ArrowDown: 'south', ArrowLeft: 'west' };
window.addEventListener('keydown', (e) => {
  if (e.target instanceof HTMLSelectElement || e.target instanceof HTMLInputElement) return;
  const k = e.key.toLowerCase();
  if (ARROWS[e.key]) {
    step(ARROWS[e.key]);
    e.preventDefault();
  } else if (k === 'a') toggleAutopilot();
  else if (k === 'l') toggleLock();
  else if (k === 'm') toggleMap();
  else if (k === 'b') toggleBookmark();
  else if (k === 'f') toggleFull().catch(showError);
  else if (k === 'd') $('debug').hidden = !$('debug').hidden;
  else if (k === 'g') ($('room') as HTMLInputElement).focus();
});

// The HUD fades out when the mouse rests, so the room fills a second screen undisturbed.
let idleTimer: ReturnType<typeof setTimeout> | undefined;
const wake = () => {
  document.body.classList.remove('idle');
  clearTimeout(idleTimer);
  idleTimer = setTimeout(() => document.body.classList.add('idle'), 4000);
};
window.addEventListener('mousemove', wake);
wake();

setInterval(() => {
  if (!$('debug').hidden && renderer) {
    const f = fps();
    $('debug').textContent = `${f.fps} fps · p95 ${f.p95} ms · renderer ${renderer.metrics?.fps ?? '?'} fps`;
  }
}, 500);

// ---- start ----
async function main() {
  // Dev only: `?mock` runs the view in a plain browser with a demo room (for checking the drawing).
  if (import.meta.env.DEV && location.search.includes('mock')) {
    const { mockIPC } = await import('@tauri-apps/api/mocks');
    let terrain = '';
    for (let i = 0; i < 2500; i++) {
      const x = i % 50;
      const y = (i / 50) | 0;
      terrain += x === 0 || y === 0 || x === 49 || y === 49 ? (x % 10 === 5 || y % 10 === 5 ? '0' : '1') : x > 30 && y > 30 && x < 38 ? '2' : '0';
    }
    mockIPC((cmd) => {
      if (cmd === 'fishbowl_status') return { profile: 'demo', kind: 'local', url: null, current: 'W1N1', locked: false, autopilot: true, preset: 'balanced', own_rooms: [], bookmarks: [], declared: [], ranking: [] };
      if (cmd === 'fishbowl_terrain') return terrain;
      if (cmd === 'fishbowl_map') return [];
      return null;
    }, { shouldMockEvents: true });
  }
  await createRenderer();
  if (import.meta.env.DEV) (window as any).__renderer = renderer;
  await listen<RoomChange>('fishbowl-room', (e) => switchTo(e.payload.room, e.payload.reason).catch(showError));
  await listen<RoomUpdate>('fishbowl-state', (e) => onState(e.payload));
  await listen('fishbowl-ranking', () => refreshPicker());
  await listen('fishbowl-status', () => refreshPicker());
  await listen<string>('fishbowl-error', (e) => showError(e.payload));
  let first = await invoke<Status>('fishbowl_status');
  if (!first.profile) {
    await invoke('fishbowl_start', { name: null });
    first = await refreshPicker();
  }
  if (first.current && !shown) await switchTo(first.current, 'current');
  else refreshPicker();
  if (import.meta.env.DEV && (await invoke<boolean>('dev_fishbowl_bench').catch(() => false))) bench();
}

// Debug builds with STILLSUIT_FISHBOWL_BENCH=1: measure idle fps and switches, print, quit.
async function bench() {
  const report = (o: unknown) => invoke('dev_report', { line: JSON.stringify(o) });
  const until = async (cond: () => boolean, ms: number) => {
    const t = performance.now();
    while (!cond() && performance.now() - t < ms) await new Promise((r) => setTimeout(r, 100));
  };
  await until(() => !!shown && !waitingFirst, 60_000);
  await new Promise((r) => setTimeout(r, 4000));
  const st = await invoke<Status>('fishbowl_status');
  // Debug: every tiled or large sprite with its texture source, layer and blend mode, plus a snapshot.
  const PIXI = (window as any).PIXI;
  const seen: unknown[] = [];
  const walk = (o: any, depth: number) => {
    if (!o) return;
    const tex = o.texture;
    const src = tex?.baseTexture?.resource?.src ?? tex?.baseTexture?.resource?.url ?? tex?.baseTexture?.cacheId ?? '';
    const tiled = o instanceof PIXI.TilingSprite;
    if (tiled || (o instanceof PIXI.Sprite && o.width * o.scale.x >= 1000)) {
      seen.push({ tiled, src: String(src).split('/').pop()?.slice(0, 60), w: Math.round(o.width), h: Math.round(o.height),
        tex: tex ? `${tex.width}x${tex.height}` : null, tileScale: tiled ? `${o.tileScale.x.toFixed(2)}` : undefined,
        layer: o.parentLayer?.__id, blend: o.blendMode, alpha: +o.alpha.toFixed(2), visible: o.visible, depth });
    }
    for (const c of o.children ?? []) walk(c, depth + 1);
  };
  walk(renderer.app.stage, 0);
  await report({ event: 'sprites', list: seen });
  try {
    const dataUrl: string = await renderer.app.renderer.extract.base64(renderer.app.stage, 'image/png');
    await report({ event: 'snapshot', bytes: dataUrl.length });
    await invoke('dev_snapshot', { name: `room-${shown}`, dataUrl });
  } catch (e) {
    await report({ event: 'snapshot-failed', error: String(e) });
  }
  await report({ event: 'idle', room: shown, ...fps(), renderer: renderer.metrics?.fps, objects: renderer.metrics?.gameObjectCounter, ranking: st.ranking.slice(0, 6) });
  const results: unknown[] = [];
  for (const r of st.ranking.slice(0, 5)) {
    if (r.room === shown) continue;
    const visible = new Promise<number>((res) => (onVisible = res));
    worstSince = { since: performance.now(), worst: 0 };
    const t0 = performance.now();
    await invoke('fishbowl_pick', { room: r.room });
    const ms = await Promise.race([visible, new Promise<number>((res) => setTimeout(() => res(-1), 8000))]);
    await new Promise((res) => setTimeout(res, 1500));
    results.push({ room: r.room, pickToVisibleMs: ms === -1 ? 'timeout' : Math.round(performance.now() - t0 - 1500), revealMs: ms, worstFrameMs: Math.round(worstSince.worst), ...fps() });
    worstSince = null;
  }
  await report({ event: 'switches', results });
  // Navigation: picks paused the autopilot; step east and back west, read the map.
  const before = await invoke<Status>('fishbowl_status');
  const east = await invoke<string>('fishbowl_step', { dir: 'east' }).catch((e) => `error: ${e}`);
  await until(() => shown === east && !waitingFirst, 8000);
  const west = await invoke<string>('fishbowl_step', { dir: 'west' }).catch((e) => `error: ${e}`);
  await until(() => shown === west && !waitingFirst, 8000);
  const map = await invoke<MapCell[]>('fishbowl_map', { radius: 1 }).catch(() => [] as MapCell[]);
  await report({
    event: 'navigation', autopilotAfterPicks: before.autopilot, from: before.current, east, west, shown,
    map: map.map((c) => `${c.room}${c.current ? '*' : ''}:${c.exists === false ? 'none' : c.own ? 'own' : c.owner ?? 'free'}${c.level ? c.level : ''}`),
  });
  await invoke('fishbowl_autopilot', { on: true });
  // Let the chooser work on its own for a while and record what it does.
  const auto: { atS: number; room: string; reason: string }[] = [];
  const t0 = performance.now();
  const un = await listen<RoomChange>('fishbowl-room', (e) => auto.push({ atS: Math.round((performance.now() - t0) / 1000), room: e.payload.room, reason: e.payload.reason }));
  await new Promise((r) => setTimeout(r, 70_000));
  un();
  await report({ event: 'auto', changes: auto });
  await report({ event: 'hud', text: $('hud').innerText.replace(/\s+/g, ' ').slice(0, 300), error: $('error').textContent });
  await invoke('dev_quit');
}

main().catch(showError);
