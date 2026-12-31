import { commands as ipc, type FishbowlStatus_Serialize, type Preset } from '../bindings';
// The room view: shows the room the Rust chooser picks, with @screeps/renderer. Mounted twice in the app: in the
// Room View tab (embedded) and as the full room view window (`fishbowl.html`, standalone). Both follow the same
// chooser in Rust, so they show the same room.
// Order matters: the renderer bundle sets window.PIXI, which the metadata bundle needs.
import '@screeps/renderer';
import type { ViewContext } from '../placeholders';
import '@screeps/renderer-metadata';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import './roomView.css';
import { drawVisuals, parseVisuals } from './visuals';
import { cardsAt } from './objectInfo';
import { cardHtml } from './cards';
import { frameTimes } from './frames';
import { esc, patchText, shape } from './html';
import { rampartOverlays } from './ramparts';
import { colourUsers, terrainObjects } from './roomData';
import { MARKUP } from './roomMarkup';
import { tileMemory } from './tileMemory';
import { tileTools } from './tileTools';
import type { MapCell, RoomChange, RoomUpdate, Tile } from './types';
import type { Texts } from './personality';
import { withoutEval } from './noEval';

/** What the fishbowl shows (generated from the Rust side). */
type Status = FishbowlStatus_Serialize;

const w = window as any;
const GameRenderer = w.GameRenderer;
const metadata = w.RENDERER_METADATA;
withoutEval(w.PIXI);

// Every texture the metadata names ships in @screeps/renderer-metadata/images.
const images = import.meta.glob('../../../node_modules/@screeps/renderer-metadata/images/*.{svg,png}', {
  eager: true,
  query: '?url',
  import: 'default',
}) as Record<string, string>;
// With the whole address: from a bare `/assets/x.svg` PixiJS makes `tauri://assets/x.svg` in the installed app on Linux
// and macOS (it knows hosts only in http addresses), and the room view does not start.
const resourceMap: Record<string, string> = {};
for (const [path, url] of Object.entries(images))
  resourceMap[path.split('/').pop()!.replace(/\.(svg|png)$/, '')] = new URL(url, location.href).href;

const VIEW_BOX = 5000; // 50 cells * CELL_SIZE
/** A failed start (e.g. the server is down) is tried again after this long (ms). */
const RETRY_START = 10_000;
const FIRST_STATE_TIMEOUT = 3000;
// PixiJS picks its loader by file extension, so the badge URL ends in .svg (served by the app's srv:// scheme).
const BADGE_URL =
  // The demo data in a plain browser (?mock) has no srv:// scheme: every player gets the demo badge.
  import.meta.env.DEV && location.search.includes('mock') ? '/src/fishbowl/demoBadge.svg'
  : navigator.userAgent.includes('Windows') ? 'http://srv.localhost/badge/%1.svg' : 'srv://localhost/badge/%1.svg';

export type RoomViewOptions = {
  /** In the Room View tab: sized by its box, keys only while it has focus, ⛶ opens the room view window. */
  embedded?: boolean;
  /** Embedded: the profile whose rooms to show (the chooser is started for it if it runs for another one). */
  profile?: string;
  /** Embedded: the MMO shard to show (none: the profile's start shard). */
  shard?: string | null;
  /** Embedded: what ⛶ does. */
  onPopOut?: () => void;
  /** Embedded: where the panel for a clicked tile goes (e.g. the Room View tab's sidebar) instead of over the room. */
  infoHost?: HTMLElement;
  /** Embedded: where the menu (room name, jump to, fishbowl, zoom, …) goes instead of over the room's corner. */
  menuHost?: HTMLElement;
  /** Told the room, shard, player and selected tile whenever they change (console placeholders). */
  onContext?: (c: ViewContext) => void;
  /** The start test (selftest.ts): this terrain and the rooms sent as events, no profile and no server. */
  demoTerrain?: string;
};

/** `shard`: the MMO shard to show (none: the one it shows, or the profile's start shard). */
export type RoomView = {
  setProfile: (name: string, shard?: string | null) => Promise<void>;
  /** Selects the object with this id once `room` shows (a console link of the bot), as a click on its tile would. */
  selectObject: (room: string, id: string) => void;
  destroy: () => void;
};

/** Builds the room view inside `root`. */
export async function mountRoomView(root: HTMLElement, opts: RoomViewOptions = {}): Promise<RoomView> {
  const embedded = !!opts.embedded;
  root.classList.add('roomview', embedded ? 'embedded' : 'standalone');
  root.innerHTML = MARKUP;
  // The panel and its notice are kept as elements: when docked they live outside `root`.
  const infoEl = root.querySelector<HTMLElement>('[data-rv="info"]')!;
  const toastEl = root.querySelector<HTMLElement>('[data-rv="toast"]')!;
  // The panel: what is on the tile (rebuilt or patched every tick) and, below it, what you can do there (kept while
  // you fill in a form).
  const bodyEl = document.createElement('div');
  const actionsEl = document.createElement('div');
  actionsEl.className = 'rv-actions';
  const memEl = document.createElement('div');
  memEl.className = 'rv-memory';
  infoEl.append(bodyEl, actionsEl, memEl);
  if (embedded) {
    root.tabIndex = 0;
    const full = root.querySelector('[data-rv="full"]')!;
    full.setAttribute('title', 'Open the room view in a window of its own (e.g. for a second screen)');
    full.textContent = '⧉';
    root.querySelector('[data-rv="home"]')!.remove();
  }
  const unlisteners: UnlistenFn[] = [];
  const cleanups: (() => void)[] = [];
  const on = <K extends keyof WindowEventMap>(t: EventTarget, type: K | string, fn: (e: any) => void, opts?: AddEventListenerOptions) => {
    t.addEventListener(type, fn, opts);
    cleanups.push(() => t.removeEventListener(type, fn, opts));
  };
  let alive = true;
  // The menu may be docked outside `root` (menuHost): look there too.
  const hudEl = root.querySelector<HTMLElement>('[data-rv="hud"]')!;
  const $ = (id: string) => (root.querySelector<HTMLElement>(`[data-rv="${id}"]`) ?? hudEl.querySelector<HTMLElement>(`[data-rv="${id}"]`))!;
  const showError = (e: unknown) => ($('error').textContent = String(e instanceof Error ? e.message : e));
  if (!embedded) on(window, 'unhandledrejection', (e) => showError(e.reason));

  const frames = frameTimes(() => alive);
  const fps = frames.fps;

  // ---- renderer ----
  // The renderer reads this on every update, so `player` can be filled in once the chooser reports it.
  const gameData: Record<string, unknown> = {
    player: null,
    showCreepSpeech: true,
    showFlagsNames: true,
    showMyNames: { creeps: false, spawns: true },
    showEnemyNames: { creeps: false, spawns: true },
    swampTexture: 'animated',
  };
  let renderer: any;
  let size = 0;
  const boxSize = () => Math.max(50, Math.floor(embedded ? Math.min(root.clientWidth, root.clientHeight) : Math.min(window.innerWidth, window.innerHeight)));

  async function createRenderer() {
    size = boxSize();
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
        // How far a creep lunges toward what it harvests, attacks, heals or reserves. The renderer has no default:
        // without it the lunge moved the creep to NaN and it vanished until its next step (e.g. a mineral harvester
        // standing on its container).
        ATTACK_PENETRATION: 10,
        VIEW_BOX,
        RENDER_SIZE: { width: 2048, height: 2048 },
        BADGE_URL,
        lighting: 'normal',
        // As in the Screeps client: own ramparts and structure outlines green, everyone else's red (needs `player`).
        userOwnerColor: true,
        // Flags in their own two colours, as in the client. Without it the renderer takes `color` for a hex text and
        // stops on the numbers the server sends (the whole tick was lost, not only the flag).
        userFlagColor: true,
        gameData,
      },
    });
    await renderer.init($('stage'));
    // The room changes once a tick; 30 frames a second are plenty beside the console and save CPU. The room view
    // window, often on a screen of its own, keeps 60.
    if (renderer.app?.ticker) renderer.app.ticker.maxFPS = embedded ? 30 : 60;
    applyView();
  }

  // ---- zoom ----
  // The renderer scales and moves its own stage (zoomLevel, stage position), so the room stays sharp and the canvas
  // keeps its size. `zoom` 1 shows the whole room; `pan` is where the room's corner sits on the canvas, in CSS
  // pixels, kept so the room always covers the canvas.
  const ZOOM_MAX = 5;
  let zoom = 1;
  const pan = { x: 0, y: 0 };
  function applyView() {
    if (!renderer?.app?.stage) return;
    const span = size * zoom;
    pan.x = Math.min(0, Math.max(size - span, pan.x));
    pan.y = Math.min(0, Math.max(size - span, pan.y));
    renderer.zoomLevel = (size / VIEW_BOX) * zoom;
    renderer.app.stage.position.set(pan.x, pan.y);
    $('zoomfit').textContent = `${+zoom.toFixed(1)}×`;
    $('zoomfit').setAttribute('aria-pressed', String(zoom > 1));
    $('stage').classList.toggle('zoomed', zoom > 1);
    requestAnimationFrame(() => {
      placeMark();
      drawRoomVisuals();
    });
  }
  /** A point on the canvas (client pixels) in the renderer's CSS pixels; null off the canvas. */
  function canvasPoint(clientX: number, clientY: number) {
    const canvas = $('stage').querySelector('canvas');
    if (!canvas) return null;
    const c = canvas.getBoundingClientRect();
    return { x: ((clientX - c.left) * size) / c.width, y: ((clientY - c.top) * size) / c.height };
  }
  /** Zoom to `next`, keeping the point `at` (canvas CSS pixels; default the middle) where it is. */
  function zoomTo(next: number, at = { x: size / 2, y: size / 2 }) {
    next = Math.min(ZOOM_MAX, Math.max(1, next));
    if (next === zoom) return;
    const k = next / zoom;
    pan.x = at.x - (at.x - pan.x) * k;
    pan.y = at.y - (at.y - pan.y) * k;
    zoom = next;
    applyView();
  }
  $('zoomin').addEventListener('click', () => zoomTo(zoom * 1.5));
  $('zoomout').addEventListener('click', () => zoomTo(zoom / 1.5));
  $('zoomfit').addEventListener('click', () => zoomTo(1));
  on($('stage'), 'wheel', (e: WheelEvent) => {
    const at = canvasPoint(e.clientX, e.clientY);
    if (!at) return;
    e.preventDefault();
    zoomTo(zoom * Math.pow(1.0015, -e.deltaY), at);
  }, { passive: false });
  // Drag to move while zoomed; a drag is not a click on a tile.
  let drag: { x: number; y: number; moved: boolean } | null = null;
  let dragged = false;
  on($('stage'), 'mousedown', (e: MouseEvent) => {
    dragged = false; // a drag that ended off the view left no click behind
    if (e.button === 0 && zoom > 1) drag = { x: e.clientX, y: e.clientY, moved: false };
  });
  on(window, 'mousemove', (e: MouseEvent) => {
    if (!drag) return;
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    drag.moved = true;
    const canvas = $('stage').querySelector('canvas');
    const f = canvas ? size / canvas.getBoundingClientRect().width : 1;
    pan.x += dx * f;
    pan.y += dy * f;
    drag.x = e.clientX;
    drag.y = e.clientY;
    $('stage').classList.add('dragging');
    applyView();
  });
  on(window, 'mouseup', () => {
    if (drag?.moved) dragged = true;
    drag = null;
    $('stage').classList.remove('dragging');
  });

  let resizeTimer: ReturnType<typeof setTimeout> | undefined;
  const resized = new ResizeObserver(() => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      const next = boxSize();
      if (!renderer || next === size || next < 50) return;
      // The same part of the room stays in view.
      pan.x *= next / size;
      pan.y *= next / size;
      size = next;
      renderer.resize({ width: size, height: size });
      applyView();
    }, 150);
  });
  resized.observe(root);
  cleanups.push(() => resized.disconnect());

  // Embedded, the Room View tab may be hidden behind another tab: no drawing then.
  if (embedded) {
    const seen = new IntersectionObserver(([e]) => {
      const app = renderer?.app;
      if (!app) return;
      if (e.isIntersecting) app.start();
      else app.stop();
    });
    seen.observe(root);
    cleanups.push(() => seen.disconnect());
  }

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

  const ramparts = rampartOverlays(() => renderer);

  /** Why a room is shown, without the bare creep count (it says little). */
  function plainReason(reason: string) {
    return /^\d+ creeps$/.test(reason) ? '' : reason;
  }
  const reasonsText = (rs: string[]) => rs.filter((x) => plainReason(x)).slice(0, 2).join(', ');

  async function switchTo(room: string, reason: string) {
    switchStarted = performance.now();
    if (document.activeElement !== $('room')) ($('room') as HTMLInputElement).value = room;
    if (!renderer) return;
    $('reason').textContent = plainReason(reason);
    // A short fade hides the 0.2–0.3 s hitch of building the new scene.
    $('veil').classList.remove('open');
    const before = shown;
    shown = room;
    waitingFirst = true;
    const [terrain] = await Promise.all([opts.demoTerrain ?? ipc.fishbowlTerrain(room), new Promise((r) => setTimeout(r, 220))]);
    if (shown !== room) return;
    // Another room: the whole of it again (a zoom on a spot of the last room says nothing about this one). Done
    // under the veil, so the old room does not jump first.
    if (room !== before) {
      zoom = 1;
      pan.x = pan.y = 0;
      applyView();
    }
    roomTerrain = terrain;
    lastVisual = '';
    drawRoomVisuals();
    lastState = null;
    showTicks(null);
    select(null);
    renderer.erase();
    ramparts.clear();
    renderer.setTerrain(terrainObjects(room, terrain));
    firstStateTimer = setTimeout(reveal, FIRST_STATE_TIMEOUT);
    refreshPicker();
  }

  /** While a test plays: its own tick beside the server's, which never starts anew. */
  function showTicks(s: RoomUpdate | null) {
    const run = s?.game_time != null && s.run_start != null && s.game_time >= s.run_start ? s.game_time - s.run_start : null;
    $('ticks').hidden = run == null;
    if (run != null) $('ticks').innerHTML = `<b>Run tick ${run.toLocaleString()}</b> · game tick ${s!.game_time!.toLocaleString()}`;
  }

  function onState(s: RoomUpdate) {
    if (!renderer || s.room !== shown) return;
    const now = performance.now();
    // The renderer wants the tick's length in seconds (its animations multiply by 1000); in milliseconds every
    // animation took 1000 times as long, e.g. tower beams stayed on screen for minutes.
    const tick = waitingFirst ? 0 : Math.min(1.5, (now - lastStateAt) / 1000);
    lastStateAt = now;
    renderer.applyState({ objects: s.objects, users: colourUsers(s.users), gameTime: s.game_time ?? undefined }, tick);
    ramparts.dropStale();
    if (waitingFirst) requestAnimationFrame(() => requestAnimationFrame(reveal));
    lastState = s;
    if (selected?.follow) {
      const o = (s.objects as { _id?: string; x?: number; y?: number }[]).find((o) => o._id === selected!.follow);
      // Gone (died, left the room): the selection stays on its last tile.
      if (!o || o.x == null || o.y == null) delete selected.follow;
      else if (o.x !== selected.x || o.y !== selected.y) {
        selected.x = o.x;
        selected.y = o.y;
      }
    }
    showTicks(s);
    trySelectPending();
    if (selected) showInfo();
    reportContext();
    if (s.visual !== undefined && s.visual !== lastVisual) {
      lastVisual = s.visual;
      drawRoomVisuals();
    }
  }

  // ---- RoomVisuals: the bot's drawing of the last tick, on a canvas over the room ----
  let lastVisual = '';
  let showVisuals = (() => {
    try {
      return localStorage.getItem('stillsuit.visuals') !== 'off';
    } catch {
      return true;
    }
  })();

  function drawRoomVisuals() {
    const canvas = $('visuals') as HTMLCanvasElement;
    const room = $('stage').querySelector('canvas');
    if (!room) return;
    // Same place and size as the room; sharp on high-density screens.
    const c = room.getBoundingClientRect();
    const r = root.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    Object.assign(canvas.style, { left: `${c.left - r.left}px`, top: `${c.top - r.top}px`, width: `${c.width}px`, height: `${c.height}px` });
    const w = Math.round(c.width * dpr);
    if (canvas.width !== w || canvas.height !== w) {
      canvas.width = w;
      canvas.height = w;
    }
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    canvas.hidden = !showVisuals;
    if (!showVisuals || !lastVisual) return;
    // Zoomed: the same scale and offset as the room.
    const px = canvas.width / size;
    ctx.setTransform(1, 0, 0, 1, pan.x * px, pan.y * px);
    drawVisuals(ctx, parseVisuals(lastVisual), (canvas.width * zoom) / 50);
  }

  function toggleVisuals() {
    showVisuals = !showVisuals;
    try {
      localStorage.setItem('stillsuit.visuals', showVisuals ? 'on' : 'off');
    } catch {}
    $('visbtn').setAttribute('aria-pressed', String(showVisuals));
    drawRoomVisuals();
  }

  // ---- creep personalities (personality.ts): on or off, kept; the texts of the profile's bot if it brings any ----
  let showBios = (() => {
    try {
      return localStorage.getItem('stillsuit.personalities') !== 'off';
    } catch {
      return true;
    }
  })();
  let botTexts: Texts | null = null;
  let textsFor: string | null = null;
  function toggleBios() {
    showBios = !showBios;
    try {
      localStorage.setItem('stillsuit.personalities', showBios ? 'on' : 'off');
    } catch {}
    applyBios();
  }
  function applyBios() {
    $('biobtn').setAttribute('aria-pressed', String(showBios));
    lastInfoHtml = '';
    showInfo();
  }
  /** Reads the bot's texts again when the profile changes (a broken file is shown as an error, the defaults stay). */
  async function loadBotTexts(profile: string | null) {
    if (profile === textsFor) return;
    textsFor = profile;
    botTexts = null;
    if (!profile) return;
    try {
      const got = await ipc.personalitiesGet(profile);
      if (textsFor === profile) botTexts = (got?.texts as Texts) ?? null;
    } catch (e) {
      showError(`Creep personalities: ${e}`);
    }
    if (textsFor === profile) {
      lastInfoHtml = '';
      showInfo();
    }
  }

  // ---- clicked tile: what is there (like the client's side panel) ----
  let lastState: RoomUpdate | null = null;
  let roomTerrain = '';
  // `follow`: the creep picked on that tile; the selection moves with it, as in the Screeps client.
  let selected: { x: number; y: number; follow?: string } | null = null;
  // The fishbowl's state (asked by refreshPicker); declared here, as the tile panel and the context read it too.
  let st: Status | null = null;
  let lastInfoHtml = '';
  // The body as boxes with counts ("work 3"), or as the official client draws it: a circle per part in its colour, a
  // boosted part with a thick ring, a destroyed one (0 hits) hollow. The choice is kept.
  let bodyCircles = (() => {
    try {
      return localStorage.getItem('stillsuit.bodyParts') === 'circles';
    } catch {
      return false;
    }
  })();
  function toggleBodyStyle() {
    bodyCircles = !bodyCircles;
    try {
      localStorage.setItem('stillsuit.bodyParts', bodyCircles ? 'circles' : 'boxes');
    } catch {}
    lastInfoHtml = '';
    showInfo();
  }

  function showInfo() {
    const info = infoEl;
    if (!selected) {
      info.hidden = true;
      $('mark').hidden = true;
      return;
    }
    const { x, y } = selected;
    const v = roomTerrain ? roomTerrain.charCodeAt(y * 50 + x) - 48 : 0;
    const ground = v & 1 ? 'wall' : v & 2 ? 'swamp' : 'plain';
    const cards = lastState ? cardsAt(lastState.objects as any, lastState.users as any, lastState.game_time, x, y, showBios ? { texts: botTexts } : null) : [];
    const html = `<header><b>${esc(shown)} · ${x}, ${y}</b><span class="muted">${ground}</span><button class="close" title="Close (Esc)" aria-label="Close">×</button></header>
      ${cards.length ? cards.map((c) => cardHtml(c, bodyCircles, st?.player ?? null)).join('') : '<p class="muted">Nothing here.</p>'}`;
    if (html !== lastInfoHtml) {
      // Every tick brings new numbers. If only text changed, patch the text, so the elements (and a hover tooltip
      // or an open "More") stay; otherwise rebuild the panel.
      const patched = !info.hidden && lastInfoHtml && shape(html) === shape(lastInfoHtml) && patchText(bodyEl, html);
      if (!patched) {
        const open = [...bodyEl.querySelectorAll('details')].map((d) => d.open);
        bodyEl.innerHTML = html;
        bodyEl.querySelectorAll('details').forEach((d, i) => (d.open = open[i] ?? false));
        bodyEl.querySelectorAll('img').forEach((img) =>
          img.addEventListener('error', () => img.replaceWith(document.createTextNode(`${img.alt} `)), { once: true }),
        );
      }
      lastInfoHtml = html;
    }
    tools.render();
    memory.render();
    const opening = info.hidden;
    info.hidden = false;
    // Docked in the sidebar it may be below the fold: bring it into view when it opens.
    if (opening && opts.infoHost) requestAnimationFrame(() => info.scrollIntoView({ block: 'nearest', behavior: 'smooth' }));
    placeMark();
  }

  // The frame around the selected tile, over the canvas (which is square and centred in the stage).
  function placeMark() {
    const canvas = $('stage').querySelector('canvas');
    if (!selected || !canvas) return;
    const c = canvas.getBoundingClientRect();
    const r = root.getBoundingClientRect();
    const cell = (c.width * zoom) / 50;
    const f = c.width / size;
    const left = pan.x * f + selected.x * cell;
    const top = pan.y * f + selected.y * cell;
    const m = $('mark');
    Object.assign(m.style, { left: `${c.left - r.left + left}px`, top: `${c.top - r.top + top}px`, width: `${cell}px`, height: `${cell}px` });
    // Zoomed in, the tile may be out of view.
    m.hidden = left + cell <= 0 || top + cell <= 0 || left >= c.width || top >= c.height;
  }

  // An object to select once its room shows; dropped after a while if it never turns up (died, wrong room).
  let pendingSelect: { room: string; id: string; until: number } | null = null;
  function trySelectPending() {
    const p = pendingSelect;
    if (!p) return;
    if (performance.now() > p.until) {
      pendingSelect = null;
      return;
    }
    if (shown !== p.room || !lastState || lastState.room !== p.room) return;
    const o = (lastState.objects as { _id?: string; x?: number; y?: number }[]).find((o) => o._id === p.id);
    if (!o || o.x == null || o.y == null) return;
    pendingSelect = null;
    select({ x: o.x, y: o.y });
    // A creep on that tile is followed by `select`; anything else (a structure under a creep) is followed too.
    if (selected && !selected.follow) selected.follow = p.id;
  }

  function select(tile: { x: number; y: number } | null) {
    // A creep (or power creep) on the tile: follow it.
    const creep = tile && (lastState?.objects as { _id?: string; type?: string; x?: number; y?: number }[] | undefined)
      ?.find((o) => (o.type === 'creep' || o.type === 'powerCreep') && o.x === tile.x && o.y === tile.y);
    selected = tile && { x: tile.x, y: tile.y, ...(creep?._id ? { follow: creep._id } : {}) };
    memory.forgetKinds(); // the settings or the bot may have named new paths
    lastInfoHtml = '';
    tools.reset();
    showInfo();
    reportContext();
  }

  /** The room, shard, player and the selected tile with what is on it, for the console's placeholders. */
  function reportContext() {
    if (!opts.onContext) return;
    const objs = selected && lastState
      ? (lastState.objects as { type?: string; _id?: string; name?: string; x?: number; y?: number }[])
          .filter((o) => o.x === selected!.x && o.y === selected!.y && o.type)
          .map((o) => ({ type: o.type!, _id: o._id, name: o.name }))
      : [];
    const users = (lastState?.users ?? {}) as Record<string, { username?: string }>;
    const player = st?.player ? users[st.player]?.username ?? null : null;
    opts.onContext({ room: shown, shard: st?.shard ?? null, player, tile: selected ? { x: selected.x, y: selected.y } : null, objects: objs });
  }

  /** Whose room the panel acts on (none without a player: nothing to do by hand then). */
  function actor() {
    if (!st?.profile || !st.player || !shown) return null;
    return { profile: st.profile, shard: st.shard ?? null, player: st.player, room: shown };
  }
  const tile: Tile = { selected: () => selected, state: () => lastState, actor, toast, on };
  const tools = tileTools(actionsEl, tile);
  const memory = tileMemory(memEl, tile);

  on($('stage'), 'click', (e: MouseEvent) => {
    if (dragged) {
      dragged = false;
      return;
    }
    const at = canvasPoint(e.clientX, e.clientY);
    if (!at || at.x < 0 || at.y < 0 || at.x > size || at.y > size) return;
    const x = Math.floor(((at.x - pan.x) / (size * zoom)) * 50);
    const y = Math.floor(((at.y - pan.y) / (size * zoom)) * 50);
    if (x < 0 || y < 0 || x > 49 || y > 49) return;
    select(selected && selected.x === x && selected.y === y ? null : { x, y });
  });
  on(infoEl, 'click', (e: MouseEvent) => {
    const target = e.target as Element;
    if (target.closest('.close')) select(null);
    if (target.closest('[data-bodystyle]')) toggleBodyStyle();
    const powers = target.closest<HTMLElement>('[data-powers]')?.dataset.powers;
    if (powers && st?.profile) ipc.openPowerCreep(st.profile, powers).catch((err) => toast(String(err)));
    const id = target.closest('dd.id');
    if (id?.textContent) copy(id.textContent.trim());
  });

  // A click on an ID copies it. The clipboard API needs a secure context (the app has one); the old way through a
  // selection is the fallback. The notice sits outside the panel, so the per-tick update does not remove it.
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  function toast(text: string) {
    const t = toastEl;
    t.textContent = text;
    t.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (t.hidden = true), 1600);
  }
  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const area = document.createElement('textarea');
      area.value = text;
      area.style.position = 'fixed';
      area.style.opacity = '0';
      root.append(area);
      area.select();
      const ok = document.execCommand('copy');
      area.remove();
      if (!ok) return toast('Could not copy the ID');
    }
    toast(`ID copied: ${text}`);
  }
  cleanups.push(() => clearTimeout(toastTimer));
  if (import.meta.env.DEV) (root as any).__visual = (text: string) => {
    lastVisual = text;
    drawRoomVisuals();
  };
  if (import.meta.env.DEV) (root as any).__select = (x: number, y: number, state?: RoomUpdate, terrain?: string) => {
    if (state) lastState = state;
    if (terrain) roomTerrain = terrain;
    select({ x, y });
  };

  // ---- HUD ----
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
    st = await ipc.fishbowlStatus();
    if (!alive) return st;
    loadBotTexts(st.profile ?? null);
    if ((st.player ?? null) !== gameData.player) {
      gameData.player = st.player ?? null;
      // Colours are worked out when objects appear: draw the room again with the new owner.
      if (shown && renderer) switchTo(shown, $('reason').textContent ?? '').catch(showError);
    }
    $('lock').setAttribute('aria-pressed', String(st.locked));
    $('lockmark').hidden = !st.locked;
    const auto = $('autopilot');
    auto.setAttribute('aria-checked', String(st.autopilot));
    auto.querySelector('span')!.textContent = st.autopilot ? 'On' : 'Off';
    const preset = $('preset') as HTMLSelectElement;
    if (document.activeElement !== preset) preset.value = st.preset;
    const marked = !!shown && st.bookmarks.includes(shown);
    $('bookmark').textContent = marked ? '★' : '☆';
    $('bookmark').setAttribute('aria-pressed', String(marked));
    const picker = $('picker') as HTMLSelectElement;
    const groups: HTMLElement[] = [option('', 'Jump to…', false)];
    if (st.own_rooms.length) groups.push(group('Own rooms', st.own_rooms.map((r) => option(r, r, false))));
    if (st.bookmarks.length) groups.push(group('Bookmarks', st.bookmarks.map((r) => option(r, r, false))));
    if (st.declared.length) groups.push(group('Declared by the bot', st.declared.map((r) => option(r, r, false))));
    if (st.ranking.length)
      groups.push(group('Most going on', st.ranking.map((r) => option(r.room, [r.room, reasonsText(r.reasons)].filter(Boolean).join(' · '), false))));
    picker.replaceChildren(...groups);
    picker.value = '';
    if (!embedded) document.title = `STILLSUIT room view · ${st.profile ?? ''}`;
    if (mapOpen) drawMap();
    return st;
  }

  async function drawMap() {
    const cells = await ipc.fishbowlMap(MAP_RADIUS).catch((e) => (showError(e), [] as MapCell[]));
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

  // If the chooser was stopped meanwhile (e.g. another profile's view was opened and closed), start it again for
  // the profile this view shows, then try once more.
  async function moving<T>(call: () => Promise<T>) {
    try {
      return await call();
    } catch (e) {
      if (!String(e).includes('not running')) throw e;
      await setProfile(st?.profile ?? opts.profile ?? null, st?.shard ?? opts.shard ?? null);
      return await call();
    }
  }
  const goTo = (room: string) => moving(() => ipc.fishbowlPick(room.trim().toUpperCase())).catch(showError);
  const step = (dir: string) => moving(() => ipc.fishbowlStep(dir)).catch(showError);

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
    await ipc.fishbowlAutopilot(!st?.autopilot);
    refreshPicker();
  };
  // The fishbowl's mode: the profile's saved preset, which the running fishbowl takes at once.
  const setPreset = async (preset: string) => {
    if (!st?.profile) return;
    const cfg = await ipc.fishbowlConfigGet(st.profile);
    cfg.preset = preset as Preset;
    await ipc.fishbowlConfigSave(st.profile, cfg).catch(showError);
    refreshPicker();
  };
  const toggleLock = async () => {
    await ipc.fishbowlLock(!st?.locked);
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
    const cfg = await ipc.fishbowlConfigGet(st.profile);
    cfg.bookmarks = cfg.bookmarks.includes(shown) ? cfg.bookmarks.filter((r) => r !== shown) : [...cfg.bookmarks, shown];
    await ipc.fishbowlConfigSave(st.profile, cfg).catch(showError);
    refreshPicker();
  };
  const toggleFull = async () => {
    if (embedded) return opts.onPopOut?.();
    const win = getCurrentWindow();
    await win.setFullscreen(!(await win.isFullscreen()));
  };
  $('autopilot').addEventListener('click', toggleAutopilot);
  $('preset').addEventListener('change', (e) => setPreset((e.target as HTMLSelectElement).value));
  $('lock').addEventListener('click', toggleLock);
  $('mapbtn').addEventListener('click', toggleMap);
  $('visbtn').addEventListener('click', toggleVisuals);
  $('visbtn').setAttribute('aria-pressed', String(showVisuals));
  $('biobtn').addEventListener('click', toggleBios);
  $('biobtn').setAttribute('aria-pressed', String(showBios));
  // The room view window and the Room View tab share the choice.
  const onStorage = (e: StorageEvent) => {
    if (e.key !== 'stillsuit.personalities') return;
    showBios = e.newValue !== 'off';
    applyBios();
  };
  on(window, 'storage', onStorage);
  $('bookmark').addEventListener('click', toggleBookmark);
  $('full').addEventListener('click', () => toggleFull().catch(showError));
  // The room view window may fill the screen with the main window hidden in the tray: bring STILLSUIT back.
  const goHome = async () => {
    if (embedded) return;
    const win = getCurrentWindow();
    if (await win.isFullscreen()) await win.setFullscreen(false);
    await ipc.mainShow();
  };
  if (!embedded) $('home').addEventListener('click', () => goHome().catch(showError));
  const toggleDebug = () => {
    $('debug').hidden = !$('debug').hidden;
    $('debugbtn').setAttribute('aria-pressed', String(!$('debug').hidden));
  };
  $('debugbtn').addEventListener('click', toggleDebug);
  const typeRoom = () => {
    const input = $('room') as HTMLInputElement;
    input.focus();
    input.select();
  };
  $('gobtn').addEventListener('click', typeRoom);
  const ARROWS: Record<string, string> = { ArrowUp: 'north', ArrowRight: 'east', ArrowDown: 'south', ArrowLeft: 'west' };
  // Standalone the window takes every key; embedded only while the view has focus (click into it).
  on(embedded ? root : window, 'keydown', (e: KeyboardEvent) => {
    if (e.target instanceof HTMLSelectElement || e.target instanceof HTMLInputElement) return;
    if (e.key === 'Escape' && selected) {
      select(null);
      return;
    }
    const k = e.key.toLowerCase();
    if (ARROWS[e.key]) {
      step(ARROWS[e.key]);
      e.preventDefault();
    } else if (k === 'a') toggleAutopilot();
    else if (k === 'l') toggleLock();
    else if (k === 'm') toggleMap();
    else if (k === 'v') toggleVisuals();
    else if (k === 'p') toggleBios();
    else if (k === 'b') toggleBookmark();
    else if (k === 'f') toggleFull().catch(showError);
    else if (k === 'd') toggleDebug();
    else if (k === 'g') typeRoom();
    else if (k === 's') goHome().catch(showError);
    else if (e.key === '+' || e.key === '=') zoomTo(zoom * 1.5);
    else if (e.key === '-') zoomTo(zoom / 1.5);
    else if (e.key === '0') zoomTo(1);
  });

  // The HUD fades out when the mouse rests, so the room fills a second screen undisturbed.
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  const wake = () => {
    root.classList.remove('idle');
    clearTimeout(idleTimer);
    idleTimer = setTimeout(() => root.classList.add('idle'), 4000);
  };
  on(embedded ? root : window, 'mousemove', wake);
  wake();
  cleanups.push(() => clearTimeout(idleTimer));

  const debugTimer = setInterval(() => {
    if (!$('debug').hidden && renderer) {
      const f = fps();
      $('debug').textContent = `${f.fps} fps · p95 ${f.p95} ms · renderer ${renderer.metrics?.fps ?? '?'} fps`;
    }
  }, 500);
  cleanups.push(() => clearInterval(debugTimer));

  // ---- start ----
  try {
    await createRenderer();
  } catch (e) {
    // A failed start (e.g. no WebGL) must not leave timers and observers running against a view that is gone.
    alive = false;
    cleanups.forEach((c) => c());
    throw e;
  }
  // Docked only once the view runs: a failed start (e.g. no WebGL) must not leave a panel behind.
  if (opts.infoHost) {
    infoEl.classList.add('docked');
    opts.infoHost.append(infoEl, toastEl);
  }
  if (opts.menuHost) {
    // The host takes the room view's styles for its controls, without being a stage itself.
    opts.menuHost.classList.add('roomview', 'rv-menu-host');
    opts.menuHost.append(hudEl);
  }
  if (import.meta.env.DEV && !embedded) (window as any).__renderer = renderer;
  if (opts.demoTerrain) (root as any).__renderer = renderer;
  unlisteners.push(
    await listen<RoomChange>('fishbowl-room', (e) => switchTo(e.payload.room, e.payload.reason).catch(showError)),
    await listen<RoomUpdate>('fishbowl-state', (e) => onState(e.payload)),
    await listen('fishbowl-ranking', () => refreshPicker()),
    await listen('fishbowl-status', () => refreshPicker()),
    await listen<string>('fishbowl-error', (e) => showError(e.payload)),
    // The server was stopped: a new start, tried again until it is back.
    await listen<string>('fishbowl-lost', (e) => setProfile(e.payload).catch(showError)),
  );

  let profileCalls = 0;
  let retryTimer: ReturnType<typeof setTimeout> | undefined;
  cleanups.push(() => clearTimeout(retryTimer));
  /** Shows `name`'s rooms: (re)starts the chooser if it runs for another profile (or none). */
  async function setProfile(name: string | null, shard?: string | null) {
    const call = ++profileCalls;
    clearTimeout(retryTimer);
    $('error').textContent = '';
    let now = await ipc.fishbowlStatus();
    if (!now.profile || (name && now.profile !== name) || (shard && now.shard !== shard)) {
      // Another profile: its first room may take a while (a slow server); the last profile's room must not stay
      // on screen meanwhile as if it were this one's.
      if (now.profile && name && now.profile !== name) {
        $('veil').classList.remove('open');
        renderer?.erase();
        ($('room') as HTMLInputElement).value = '';
        $('reason').textContent = '';
      }
      shown = '';
      try {
        await ipc.fishbowlStart(name, shard ?? null);
      } catch (e) {
        // E.g. a local server that is not started yet: try again now and then, unless another profile was picked.
        if (!alive || call !== profileCalls) throw e;
        retryTimer = setTimeout(() => retryProfile(name, shard).catch(showError), RETRY_START);
        throw new Error(`${e instanceof Error ? e.message : e}; trying again every ${RETRY_START / 1000} s`);
      }
      now = await refreshPicker();
    }
    showShard(now.profile, now.shard ?? null);
    if (now.current && now.current !== shown) await switchTo(now.current, 'current');
    else refreshPicker();
  }

  /** Tries again after a failed start; what the other room view window started meanwhile stays. */
  async function retryProfile(name: string | null, shard?: string | null) {
    const call = profileCalls;
    const now = await ipc.fishbowlStatus();
    if (!alive || call !== profileCalls) return;
    await (now.profile ? setProfile(now.profile, now.shard) : setProfile(name, shard));
  }

  // The shard next to the room name, in its colour (MMO only).
  const shardColors = new Map<string, Promise<Record<string, string>>>();
  async function showShard(profile: string | null, shard: string | null) {
    const box = $('shard');
    box.hidden = !shard;
    if (!shard || !profile) return;
    $('shard-name').textContent = shard;
    if (!shardColors.has(profile)) {
      shardColors.set(profile, ipc.shardsGet(profile)
        .then((v) => Object.fromEntries(v.shards.map((s) => [s.name, s.color])))
        .catch(() => ({})));
    }
    const color = (await shardColors.get(profile)!)[shard];
    $('shard-dot').style.background = color ?? 'var(--muted, #8b929c)';
  }
  if (!opts.demoTerrain) await setProfile(opts.profile ?? null, opts.shard ?? null).catch(showError);
  if (import.meta.env.DEV && !embedded && (await invoke<boolean>('dev_fishbowl_bench').catch(() => false))) {
    const { bench } = await import('./bench');
    bench({ ...frames, renderer, shown: () => shown, waiting: () => waitingFirst, onVisible: (f) => (onVisible = f), el: $ });
  }

  return {
    setProfile: (name: string, shard?: string | null) => setProfile(name, shard).catch((e) => { showError(e); }),
    selectObject: (room: string, id: string) => {
      pendingSelect = { room, id, until: performance.now() + 20_000 };
      trySelectPending();
    },
    destroy: () => {
      alive = false;
      unlisteners.forEach((u) => u());
      cleanups.forEach((c) => c());
      try {
        renderer?.app?.destroy(true);
      } catch {}
      root.replaceChildren();
      infoEl.remove();
      toastEl.remove();
      hudEl.remove();
    },
  };
  }
