// STILLSUIT prototype: @screeps/renderer in a Tauri window, room data via Rust commands.
// Order matters: the renderer bundle sets window.PIXI, which the metadata bundle needs.
import '@screeps/renderer';
import '@screeps/renderer-metadata';
import { invoke } from '@tauri-apps/api/core';

type RoomObject = { _id?: string; type: string; room: string; x: number; y: number; user?: string; [k: string]: unknown };
type Users = Record<string, { _id: string; username: string; color?: string; [k: string]: unknown }>;
type ServerInfo = { host: string; width: number; height: number; bench: boolean };

const w = window as any;
const GameRenderer = w.GameRenderer;
const metadata = w.RENDERER_METADATA;

// Every texture the metadata names ships in @screeps/renderer-metadata/images (SVG + a few PNG).
const images = import.meta.glob('/node_modules/@screeps/renderer-metadata/images/*.{svg,png}', {
  eager: true,
  query: '?url',
  import: 'default',
}) as Record<string, string>;
const resourceMap: Record<string, string> = {};
for (const [path, url] of Object.entries(images)) {
  resourceMap[path.split('/').pop()!.replace(/\.(svg|png)$/, '')] = url;
}

const VIEW_BOX = 5000; // 50 cells * CELL_SIZE
const POLL_MS = 1000;
const DWELL_MS = 8000;
const isWindows = navigator.userAgent.includes('Windows');
// PixiJS picks its loader by file extension, so the URL must end in .svg.
const BADGE_URL = isWindows ? 'http://srv.localhost/badge/%1.svg' : 'srv://localhost/badge/%1.svg';

const $ = (id: string) => document.getElementById(id)!;
const info = $('info');
const err = $('err');
const report = (data: unknown) => invoke('report', { line: JSON.stringify(data) }).catch(() => {});

function showError(e: unknown) {
  err.textContent = String(e instanceof Error ? e.stack || e.message : e);
  report({ error: String(e), stack: e instanceof Error ? e.stack?.split('\n').slice(0, 8) : undefined });
}
window.addEventListener('error', (e) => showError(e.error || e.message));
window.addEventListener('unhandledrejection', (e) => showError(e.reason));

// ---- frame timing (independent of the renderer's own smoothed fps) ----
const frames: number[] = []; // frame intervals in ms, rolling
let lastFrame = performance.now();
let gapWatch: { until: number; maxGap: number; frames: number } | null = null;
function onFrame(now: number) {
  const dt = now - lastFrame;
  lastFrame = now;
  frames.push(dt);
  if (frames.length > 240) frames.shift();
  if (gapWatch) {
    gapWatch.maxGap = Math.max(gapWatch.maxGap, dt);
    gapWatch.frames++;
  }
  requestAnimationFrame(onFrame);
}
requestAnimationFrame(onFrame);
const nextFrame = () => new Promise<number>((r) => requestAnimationFrame(r));
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
function fpsStats() {
  const s = [...frames].sort((a, b) => a - b);
  const mean = s.reduce((a, b) => a + b, 0) / (s.length || 1);
  const p95 = s[Math.floor(s.length * 0.95)] ?? 0;
  return { fps: +(1000 / mean).toFixed(1), p95FrameMs: +p95.toFixed(1), worstMs: +(s[s.length - 1] ?? 0).toFixed(1) };
}

// ---- data ----
function terrainObjects(room: string, encoded: string): RoomObject[] {
  const out: RoomObject[] = [];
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
    if (u.color) continue;
    let h = 0;
    for (const c of u.username) h = (h * 31 + c.charCodeAt(0)) >>> 0;
    const hue = h % 360;
    u.color = hslHex(hue, 0.7, 0.55);
  }
  return users;
}
function hslHex(h: number, s: number, l: number) {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const c = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(c * 255).toString(16).padStart(2, '0');
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

async function fetchRoom(room: string) {
  const res = (await invoke('room_objects', { room })) as { objects: RoomObject[]; users: Users };
  return { objects: res.objects, users: colourUsers(res.users || {}) };
}

// Score rooms the way the fishbowl will later: activity first.
function score(objects: RoomObject[]) {
  let s = 0;
  for (const o of objects) {
    if (o.type === 'creep' || o.type === 'powerCreep') s += 3;
    else if (o.user) s += 1;
  }
  return s;
}

async function scanRooms(width: number, height: number) {
  const names: string[] = [];
  for (let x = 0; x < width; x++) for (let y = 0; y < height; y++) names.push(`W${x}N${y}`);
  const scored: { room: string; score: number; objects: number }[] = [];
  await Promise.all(
    names.map(async (room) => {
      try {
        const { objects } = await fetchRoom(room);
        if (objects.length) scored.push({ room, score: score(objects), objects: objects.length });
      } catch {
        /* room does not exist */
      }
    }),
  );
  return scored.sort((a, b) => b.score - a.score);
}

// ---- main ----
async function main() {
  const server = (await invoke('server_info')) as ServerInfo;
  info.textContent = `scanning ${server.host} …`;
  const rooms = (await scanRooms(server.width || 12, server.height || 12)).filter((r) => r.score > 0);
  if (!rooms.length) throw new Error('no active rooms found');
  report({ event: 'scan', rooms: rooms.slice(0, 10) });

  const size = Math.floor(Math.min(window.innerWidth, window.innerHeight));
  GameRenderer.compileMetadata(metadata);
  const Assets = w.PIXI.Assets;
  const logger = {
    debug() {},
    info() {},
    log() {},
    warn: (...a: unknown[]) => report({ warn: a.map((x) => (typeof x === 'string' ? x : JSON.stringify(x)?.slice(0, 200))) }),
    error: (...a: unknown[]) => report({ rendererError: a.map((x) => String(x)) }),
  };
  const renderer = new GameRenderer({
    logger,
    size: { width: size, height: size },
    resourceMap,
    countMetrics: true,
    autoStart: true,
    backgroundColor: 0x111111,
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
  const tInit = performance.now();
  await renderer.init($('stage'));
  renderer.zoomLevel = size / VIEW_BOX;
  const bad = Object.keys(resourceMap).filter((k) => !Assets.get(k)?.defaultAnchor);
  if (bad.length) report({ event: 'non-texture-assets', count: bad.length, sample: bad.slice(0, 8).map((k) => [k, typeof Assets.get(k), resourceMap[k].slice(0, 80)]) });
  // Debug aid: name the object and processor when one throws.
  const origRun = renderer.world.runProcessor.bind(renderer.world);
  renderer.world.runProcessor = (processor: any, params: any) => {
    try {
      return origRun(processor, params);
    } catch (e) {
      report({ processorFailed: processor.type, id: processor.id, payload: JSON.stringify(processor.payload)?.slice(0, 300), objectType: params?.state?.type });
      throw e;
    }
  };
  const webgl = renderer.world.unmaskedRendererInfo || (GameRenderer.isWebGLSupported() ? 'webgl' : 'canvas');
  report({ event: 'init', ms: Math.round(performance.now() - tInit), size, webgl, textures: Object.keys(resourceMap).length });

  let index = 0;
  let locked = false;
  let current = '';
  let switching = false;
  let switchedAt = 0;
  const switches: Record<string, number>[] = [];

  async function show(room: string) {
    switching = true;
    const t0 = performance.now();
    const [terrain, state] = await Promise.all([invoke('room_terrain', { room }) as Promise<string>, fetchRoom(room)]);
    const tFetch = performance.now();
    renderer.erase();
    renderer.setTerrain(terrainObjects(room, terrain));
    renderer.applyState({ objects: state.objects, users: state.users }, 0);
    const tApply = performance.now();
    gapWatch = { until: tApply + 2000, maxGap: 0, frames: 0 };
    await nextFrame();
    await nextFrame();
    const tVisible = performance.now();
    current = room;
    switchedAt = performance.now();
    switching = false;
    await sleep(2000);
    const m = {
      room: room as unknown as number,
      objects: state.objects.length,
      fetchMs: Math.round(tFetch - t0),
      applyMs: Math.round(tApply - tFetch),
      toVisibleMs: Math.round(tVisible - t0),
      worstFrameAfterMs: Math.round(gapWatch!.maxGap),
      framesIn2s: gapWatch!.frames,
    };
    gapWatch = null;
    switches.push(m);
    report({ event: 'switch', ...m, ...fpsStats() });
    return m;
  }

  // Live updates by polling (websocket comes later); tickDuration animates movement between polls.
  setInterval(async () => {
    if (!current || switching) return;
    try {
      const room = current;
      const state = await fetchRoom(room);
      if (room === current && !switching) renderer.applyState({ objects: state.objects, users: state.users }, POLL_MS);
    } catch (e) {
      showError(e);
    }
  }, POLL_MS);

  setInterval(() => {
    const r = rooms[index];
    info.innerHTML =
      `<div>room <b>${current}</b> (${index + 1}/${rooms.length}, score ${r.score})${locked ? ' 🔒' : ''}</div>` +
      `<div>fps ${renderer.metrics.fps} · ${JSON.stringify(fpsStats())}</div>` +
      `<div>${webgl}</div>`;
  }, 500);

  const go = (d: number) => {
    if (switching) return;
    index = (index + d + rooms.length) % rooms.length;
    show(rooms[index].room).catch(showError);
  };
  $('prev').onclick = () => go(-1);
  $('next').onclick = () => go(1);
  $('lock').onclick = () => (locked = !locked);

  if (server.bench) {
    // Headless benchmark: idle fps in the busiest room, then switch through the top rooms twice.
    await show(rooms[0].room);
    await sleep(3000);
    report({ event: 'idle', room: rooms[0].room, ...fpsStats(), rendererFps: renderer.metrics.fps });
    await snapshot(renderer, rooms[0].room);
    const top = rooms.slice(0, Math.min(6, rooms.length));
    for (let pass = 0; pass < 2; pass++) {
      for (const r of top) {
        await show(r.room);
        if (pass === 0) await snapshot(renderer, r.room);
      }
    }
    const avg = (k: string) => Math.round(switches.reduce((a, s) => a + s[k], 0) / switches.length);
    const max = (k: string) => Math.max(...switches.map((s) => s[k]));
    report({
      event: 'summary',
      switches: switches.length,
      avgToVisibleMs: avg('toVisibleMs'),
      maxToVisibleMs: max('toVisibleMs'),
      avgWorstFrameAfterMs: avg('worstFrameAfterMs'),
      maxWorstFrameAfterMs: max('worstFrameAfterMs'),
      ...fpsStats(),
    });
    await invoke('quit');
    return;
  }

  await show(rooms[0].room);
  setInterval(() => {
    if (!locked && !switching && performance.now() - switchedAt >= DWELL_MS) go(1);
  }, 500);
}

async function snapshot(renderer: any, name: string) {
  try {
    const dataUrl: string = await renderer.app.renderer.extract.base64(renderer.app.stage, 'image/png');
    const path = await invoke('save_snapshot', { name, dataUrl });
    report({ event: 'snapshot', path });
  } catch (e) {
    report({ event: 'snapshot-failed', error: String(e) });
  }
}

main().catch(showError);
