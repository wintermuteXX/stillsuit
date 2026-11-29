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
  url: string | null;
  current: string | null;
  locked: boolean;
  ranking: { room: string; score: number; reasons: string[] }[];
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
  $('room').textContent = room;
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
let locked = false;
async function refreshPicker() {
  const st = await invoke<Status>('fishbowl_status');
  locked = st.locked;
  $('lock').setAttribute('aria-pressed', String(locked));
  $('lockmark').hidden = !locked;
  const picker = $('picker') as HTMLSelectElement;
  const rooms = st.ranking.some((r) => r.room === shown) || !shown ? st.ranking : [{ room: shown, score: 0, reasons: [] }, ...st.ranking];
  picker.replaceChildren(
    ...rooms.map((r) => {
      const o = document.createElement('option');
      o.value = r.room;
      o.textContent = `${r.room} · ${r.score} · ${r.reasons.slice(0, 2).join(', ')}`;
      o.selected = r.room === shown;
      return o;
    }),
  );
  document.title = `STILLSUIT fishbowl · ${st.profile ?? ''}`;
  return st;
}

$('picker').addEventListener('change', (e) => invoke('fishbowl_pick', { room: (e.target as HTMLSelectElement).value }).catch(showError));
const toggleLock = async () => {
  locked = !locked;
  await invoke('fishbowl_lock', { locked });
  refreshPicker();
};
const toggleFull = async () => {
  const win = getCurrentWindow();
  await win.setFullscreen(!(await win.isFullscreen()));
};
$('lock').addEventListener('click', toggleLock);
$('full').addEventListener('click', () => toggleFull().catch(showError));
window.addEventListener('keydown', (e) => {
  if (e.target instanceof HTMLSelectElement) return;
  if (e.key === 'l' || e.key === 'L') toggleLock();
  if (e.key === 'f' || e.key === 'F') toggleFull().catch(showError);
  if (e.key === 'd' || e.key === 'D') $('debug').hidden = !$('debug').hidden;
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
  await createRenderer();
  await listen<RoomChange>('fishbowl-room', (e) => switchTo(e.payload.room, e.payload.reason).catch(showError));
  await listen<RoomUpdate>('fishbowl-state', (e) => onState(e.payload));
  await listen('fishbowl-ranking', () => refreshPicker());
  await listen<string>('fishbowl-error', (e) => showError(e.payload));
  let st = await invoke<Status>('fishbowl_status');
  if (!st.profile) {
    await invoke('fishbowl_start', { name: null });
    st = await refreshPicker();
  }
  if (st.current && !shown) await switchTo(st.current, 'current');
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
