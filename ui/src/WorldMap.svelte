<script lang="ts">
  import { commands as ipc } from './bindings';
  import { listen } from '@tauri-apps/api/event';
  import * as terrain from './terrain';
  import { BLOCK, blockInWorld, reachOf } from './mapBlocks';
  import { drawRoom, type Obj } from './roomDraw';
  import { Heat, heatColor, level as heatLevel } from './heat';
  import * as amb from './ambient';
  import { ask } from './ask';
  import { ago, Batch, isLimit, limitText, steps } from './mapStatus';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onDestroy, onMount, untrack } from 'svelte';
  import { scope, current, target, colorOf } from './scope.svelte';

  // The world map of a shard or server: terrain from the official map pictures (MMO) or drawn from the server's own
  // (others), who owns or reserves a room, novice and
  // respawn zones. The MMO allows few map requests (60 an hour, 400 rooms each), so owners are read once per block of
  // 20 × 20 rooms when you zoom in far enough, kept on disk (worldmap.rs), and asked again only with Refresh. While
  // that cache fills, yellow messages over the map say what is still missing (mapStatus.ts). Details show for
  // the room under the mouse; a click keeps them and offers the room view.
  // Zoomed in further, the map goes live: the rooms in view follow the server's `roomMap2` channel (the official
  // client's map uses it too), which tells per tick which tiles hold walls, roads, sources … and each player's creeps
  // and structures. At most LIVE_ROOMS rooms at once; the server is asked for no more than that.
  // Closer than the pictures' own size (DETAIL_SIZE), the terrain is read back from the picture and drawn tile by tile
  // (terrain.ts), so it stays sharp. Closer still (DETAIL_ROOM_SIZE), the rooms in view also follow their full channel
  // and every object gets its own shape (roomDraw.ts). The MMO sends that channel at full speed for about two rooms
  // and shares it out beyond (measured: nine rooms, each about every fourth tick), so creeps keep moving by the map
  // channel, which comes every tick, and only their bodies come from the full one.
  type MapRoom = {
    room: string; exists: boolean; owner: string | null; level: number | null; novice: boolean; respawn: boolean;
    zone_until: number | null; sign: string | null; sign_by: string | null; power_enabled: boolean;
    mineral: string | null; density: number | null;
  };
  type Facts = { sources: number; controller: boolean; keeper_lairs: number; portals: number };
  type Ranks = { season: string; world: number | null; power: number | null };
  type Info = { shard: string | null; width: number; height: number; username: string; user_id: string; own: string[] };
  type LiveObjects = { profile: string; room: string; objects: Obj[]; users: Record<string, string> };
  type LiveRoom = { profile: string; room: string | null; map: { layers: Record<string, [number, number][]> } | null; error: string | null };

  let { onshow }: { onshow?: (profile: string, room: string, shard: string | null) => void } = $props();

  /** Owners are read only when the view covers at most this many blocks. */
  const MAX_BLOCKS = 4;
  /** Terrain pictures only when at most this many rooms are in view. */
  const MAX_TERRAIN = 1600;
  const MIN_SIZE = 4;
  const MAX_SIZE = 1200;
  /** Pixels per room from which the rooms in view are shown live, and how many at most. */
  const LIVE_SIZE = 80;
  const LIVE_ROOMS = 256;
  /** Pixels per room from which every object is drawn in its own shape, and how many rooms at most. */
  const DETAIL_ROOM_SIZE = 300;
  const DETAIL_ROOMS = 36;
  /** Pixels per room from which the terrain is drawn tile by tile (the pictures are 150 × 150). */
  const DETAIL_SIZE = 150;
  /** The most pixels kept in drawn rooms (about 4 bytes each). */
  const DETAIL_BUDGET = 24_000_000;
  /** The live map's fixed keys (every other key is a user id) and their colours. */
  const LIVE_COLOR: Record<string, string> = { w: '#5a606a', r: '#9aa0a8', s: '#ffe56d', m: '#e8e8e8', c: '#ffffff', k: '#9b1c1c', p: '#7be0ff', pb: '#f41f33' };
  /** NPC user ids: Invader and Source Keeper. */
  const NPC: Record<string, string> = { '2': '#e53935', '3': '#9b1c1c' };
  const SRV = navigator.userAgent.includes('Windows') ? 'http://srv.localhost/' : 'srv://localhost/';
  const PIC = `${SRV}map/`;
  /** No srv scheme in the browser mock. */
  const BADGES = !(import.meta.env.DEV && location.search.includes('mock'));
  // The game's colours of the minerals; density 1 low … 4 ultra.
  const MINERAL_COLOR: Record<string, string> = { H: '#cccccc', O: '#cccccc', U: '#48c5e5', L: '#24d490', K: '#9370ff', Z: '#fdd388', X: '#ff7a7a' };
  const DENSITY = ['', 'low', 'moderate', 'high', 'ultra'];
  /** The NPC that holds rooms with its strongholds and cores; always red on the map. */
  const INVADER = 'Invader';
  const INVADER_RED = '#e53935';

  const profile = $derived(current()?.login ? scope.profile : '');
  /** The MMO: a world centred on W0/E0 and N0/S0, official terrain pictures. Other servers lie anywhere around the
   * centre (a local one usually W0–W10, N0–N10); which rooms exist the map stats tell. */
  const mmo = $derived(current()?.kind === 'mmo');
  const shard = $derived(target());
  let info = $state<Info | null>(null);
  let error = $state('');
  let loading = $state(0);
  /** Blocks read so far, by "bx,by": when (unix ms). */
  let blocks = $state<Record<string, number>>({});
  const rooms = new Map<string, MapRoom>();
  let version = $state(0);
  let pending = new Set<string>();
  /** Goes up when the map starts over (profile, shard, cache reset): answers to earlier questions are dropped. */
  let run = 0;
  /** Cache resets so far; in the picture addresses, so the web engine does not give its own copies. */
  let resets = 0;
  let resetting = $state(false);

  // ---- what is still being loaded ----
  const terrainBatch = new Batch();
  const badgeBatch = new Batch();
  const blockBatch = new Batch();
  const none = { done: 0, total: 0 };
  let batches = $state.raw({ blocks: none, terrain: none, badges: none });
  let publishTimer: ReturnType<typeof setTimeout> | undefined;
  // Pictures come by the hundred: the message follows a few times a second. (Set later, never while drawing.)
  function publish() {
    publishTimer ??= setTimeout(() => {
      publishTimer = undefined;
      const of = (b: Batch) => ({ done: b.done, total: b.total });
      batches = { blocks: of(blockBatch), terrain: of(terrainBatch), badges: of(badgeBatch) };
    }, 150);
  }
  /** Counts a picture until it is there or failed. */
  function counted(batch: Batch, img: HTMLImageElement) {
    const mine = run;
    const done = () => {
      if (mine !== run) return;
      batch.finish();
      publish();
    };
    img.addEventListener('load', done, { once: true });
    img.addEventListener('error', done, { once: true });
    batch.add();
    publish();
  }
  const todo = $derived(profile ? steps({ opening: !info && !error, ...batches, official: mmo }) : []);
  // Only whether there is something: the steps change many times a second, and each change would start the wait anew.
  const busy = $derived(todo.length > 0);
  // From the disk it all comes in a moment: no message for that.
  let slow = $state(false);
  $effect(() => {
    if (!busy) {
      slow = false;
      return;
    }
    if (untrack(() => slow)) return;
    const t = setTimeout(() => (slow = true), 700);
    return () => clearTimeout(t);
  });
  /** What the server said when it did not give newer owners; the map shows the ones it had. */
  let problem = $state('');
  // A limit goes by itself: what is missing is asked for again. Until then the app answers without asking the server.
  const limited = $derived(isLimit(error));
  $effect(() => {
    if (!limited) return;
    const t = setInterval(() => (info ? fetchBlocks() : start()), 20_000);
    return () => clearInterval(t);
  });
  /** Fetched on demand for the room in the card: its sources (once per session), its owner's rank. */
  let facts = $state<Record<string, Facts | 'failed'>>({});
  let ranks = $state<Record<string, Ranks | 'failed'>>({});
  /** What the map shows besides terrain: owners, minerals or traffic. */
  const LKEY = 'stillsuit.worldmap.layer';
  type Layer = 'owners' | 'minerals' | 'traffic';
  const LAYERS: Layer[] = ['owners', 'minerals', 'traffic'];
  let layer = $state<Layer>(LAYERS.find((l) => l === localStorage.getItem(LKEY)) ?? 'owners');

  // Traffic: where creeps went while the rooms were live (heat.ts), kept for the session.
  const heat = new Heat();
  // The view: the room coordinate at the centre and pixels per room.
  let cx = $state(0);
  let cy = $state(0);
  let size = $state(24);
  let canvas: HTMLCanvasElement;
  let box: HTMLDivElement;
  let w = $state(800);
  let h = $state(600);
  let hover = $state<{ room: string; x: number; y: number } | null>(null);
  let picked = $state<string | null>(null);
  let goto = $state('');

  // Room names ↔ coordinates (W0 is x = -1, E0 is x = 0; N0 is y = -1, S0 is y = 0).
  function parse(name: string): { x: number; y: number } | null {
    const m = /^([WE])(\d+)([NS])(\d+)$/.exec(name.trim().toUpperCase());
    if (!m) return null;
    const x = m[1] === 'W' ? -Number(m[2]) - 1 : Number(m[2]);
    const y = m[3] === 'N' ? -Number(m[4]) - 1 : Number(m[4]);
    return { x, y };
  }
  const nameOf = (x: number, y: number) => `${x < 0 ? `W${-x - 1}` : `E${x}`}${y < 0 ? `N${-y - 1}` : `S${y}`}`;
  /** Highway, source keeper room or sector centre, from the name (sectors are 10 × 10 rooms). */
  function kindOf(name: string): string | null {
    const m = /^[WE](\d+)[NS](\d+)$/.exec(name);
    if (!m) return null;
    const a = Number(m[1]) % 10;
    const b = Number(m[2]) % 10;
    if (a === 0 && b === 0) return 'Crossroads (highway)';
    if (a === 0 || b === 0) return 'Highway';
    if (a === 5 && b === 5) return 'Sector centre';
    if (a >= 4 && a <= 6 && b >= 4 && b <= 6) return 'Source keeper room';
    return null;
  }
  const inWorld = (x: number, y: number) =>
    !!info &&
    x >= -reachOf(info.width, mmo) &&
    x < reachOf(info.width, mmo) &&
    y >= -reachOf(info.height, mmo) &&
    y < reachOf(info.height, mmo);
  /** The most blocks read for one view: only the official server counts map requests. */
  const maxBlocks = () => (mmo ? MAX_BLOCKS : 64);

  // Close enough that the view spans at most 2 × 2 blocks, so the owners are read right away.
  const near = () => Math.min(MAX_SIZE, Math.max(24, Math.ceil(Math.max(w, h) / BLOCK) + 1));

  /** Forgets what was read, for a fresh start. */
  function forget() {
    run++;
    error = '';
    problem = '';
    blocks = {};
    pending = new Set();
    rooms.clear();
    facts = {};
    ranks = {};
    for (const b of [blockBatch, terrainBatch, badgeBatch]) b.clear();
    publish();
  }

  /** Everything kept for this map goes, on disk too, and is asked for again. The view stays. */
  async function resetCache() {
    if (!info) return;
    const what = mmo
      ? "Forget the owners, terrain pictures and player badges kept for this map?\n\nThe map then asks the server for all of it again. That uses some of the 60 map requests an hour, and the badges take a few minutes."
      : 'Forget the owners and the terrain kept for this map, and ask the server for them again?';
    const late = isLimit(error) || isLimit(problem) ? '\n\nThe limit is used up right now: until it starts afresh, the map stays without owners.' : '';
    if (!(await ask(what + late, 'Reset the cache', 'Keep it'))) return;
    resetting = true;
    try {
      await ipc.worldReset(profile, shard);
      resets++;
      forget();
      pics.clear();
      grids.clear();
      painted.clear();
      paintedPx = 0;
      badgePics.clear();
      version++;
      draw();
      want();
    } catch (e) {
      error = String(e);
    } finally {
      resetting = false;
    }
  }

  async function start() {
    info = null;
    forget();
    picked = null;
    live.clear();
    details.clear();
    heat.clear();
    liveIds.clear();
    liveSent = '';
    liveError = '';
    if (!profile) return;
    const mine = run;
    try {
      const got = await ipc.worldInfo(profile, shard);
      if (mine !== run) return;
      info = got;
      const home = got.own.map(parse).filter((p) => !!p);
      if (home.length) {
        cx = home.reduce((a, p) => a + p!.x, 0) / home.length + 0.5;
        cy = home.reduce((a, p) => a + p!.y, 0) / home.length + 0.5;
        size = near();
      } else if (mmo) {
        cx = 0;
        cy = 0;
        size = 8;
      } else {
        // All of a small world in view, wherever it lies around the centre.
        cx = 0;
        cy = 0;
        size = Math.max(MIN_SIZE, Math.min(near(), Math.floor(Math.min(w, h) / (2 * Math.max(got.width, got.height) + 2))));
      }
      draw();
      want();
    } catch (e) {
      if (mine === run) error = String(e);
    }
  }
  $effect(() => {
    profile;
    shard;
    untrack(start);
  });

  /** The rooms in view, as a range of coordinates. */
  function view() {
    const x0 = Math.floor(cx - w / 2 / size);
    const y0 = Math.floor(cy - h / 2 / size);
    const x1 = Math.ceil(cx + w / 2 / size);
    const y1 = Math.ceil(cy + h / 2 / size);
    return { x0, y0, x1, y1 };
  }

  // Reads the blocks in view that are not read yet, if few enough are in view. Debounced while the view moves.
  let wantTimer: ReturnType<typeof setTimeout> | undefined;
  function want() {
    clearTimeout(wantTimer);
    wantTimer = setTimeout(() => {
      fetchBlocks();
      liveSync();
    }, 400);
  }

  // ---- live ----
  /** The newest map of each room followed live. */
  const live = new Map<string, Record<string, [number, number][]>>();
  /** The newest objects of each room followed in full. */
  const details = new Map<string, Obj[]>();
  let detailSent: string[] = [];
  /** User ids of the live map → player names, from the full rooms, else learnt from the rooms they own. */
  const liveIds = new Map<string, string>();
  let liveSent = '';
  let liveCount = $state(0);
  let liveError = $state('');
  /** The rooms that should be live now: those in view, when close enough and few enough. */
  function liveWanted(): string[] {
    if (!info || size < LIVE_SIZE) return [];
    const v = view();
    const out: string[] = [];
    for (let y = v.y0; y < v.y1; y++)
      for (let x = v.x0; x < v.x1; x++) {
        if (!inWorld(x, y)) continue;
        const room = nameOf(x, y);
        if (rooms.get(room)?.exists === false) continue;
        out.push(room);
      }
    return out.length <= LIVE_ROOMS ? out : [];
  }
  /** Of those, the rooms to follow in full. */
  const detailWanted = (list: string[]) => (size >= DETAIL_ROOM_SIZE && list.length <= DETAIL_ROOMS ? list : []);
  async function liveSync() {
    if (!profile) return;
    const list = liveWanted();
    const detail = detailWanted(list);
    const key = list.join(',') + '|' + detail.join(',');
    if (key === liveSent) return;
    liveSent = key;
    detailSent = detail;
    for (const r of [...live.keys()])
      if (!list.includes(r)) {
        live.delete(r);
        heat.forget(r);
      }
    for (const r of [...details.keys()]) if (!detail.includes(r)) details.delete(r);
    liveCount = list.length;
    try {
      await ipc.worldLive(profile, shard, list, detail);
      liveError = '';
    } catch (e) {
      liveError = String(e);
      liveSent = '';
    }
  }
  let liveFrame = 0;
  const unlisten = listen<LiveRoom>('world-live', (e) => {
    const ev = e.payload;
    if (ev.profile !== profile) return;
    if (ev.error != null) {
      liveError = `Live map closed (${ev.error})`;
      liveSent = '';
      return;
    }
    if (!ev.room || !ev.map || !liveSent.split('|')[0].split(',').includes(ev.room)) return;
    live.set(ev.room, ev.map.layers);
    const tiles: number[] = [];
    for (const [k, cells] of Object.entries(ev.map.layers)) if (!(k in LIVE_COLOR)) for (const [x, y] of cells) tiles.push(y * 50 + x);
    heat.add(ev.room, tiles);
    // Who is who: in a room owned by someone else, the id with the most tiles is the owner.
    const owner = rooms.get(ev.room)?.owner;
    if (owner && owner !== info?.username) {
      let best = '';
      let n = 0;
      for (const [k, cells] of Object.entries(ev.map.layers))
        if (!(k in LIVE_COLOR) && !(k in NPC) && k !== info?.user_id && cells.length > n) [best, n] = [k, cells.length];
      if (best) liveIds.set(best, owner);
    }
    if (!liveFrame) liveFrame = requestAnimationFrame(() => { liveFrame = 0; draw(); });
  });
  const unlistenRoom = listen<LiveObjects>('world-room', (e) => {
    const ev = e.payload;
    if (ev.profile !== profile || !detailSent.includes(ev.room)) return;
    details.set(ev.room, ev.objects);
    for (const [id, name] of Object.entries(ev.users)) liveIds.set(id, name);
    if (!liveFrame) liveFrame = requestAnimationFrame(() => { liveFrame = 0; draw(); });
  });
  function liveUserColor(id: string | undefined): string {
    if (!id) return '#c9ccd1';
    if (id === info?.user_id) return ownerColor(info.username);
    return NPC[id] ?? ownerColor(liveIds.get(id) ?? id);
  }
  /** A room's traffic over its square: per tile close up, the room as a whole from afar. */
  function drawHeat(ctx: CanvasRenderingContext2D, room: string, X: number, Y: number, maxTotal: number) {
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
  function drawLive(ctx: CanvasRenderingContext2D, X: number, Y: number, layers: Record<string, [number, number][]>) {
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
      dot(cells, liveUserColor(k), Math.max(1.1, t * 0.38));
    }
  }
  const blocksInView = () => {
    const v = view();
    const out: [number, number][] = [];
    for (let by = Math.floor(v.y0 / BLOCK); by <= Math.floor((v.y1 - 1) / BLOCK); by++)
      for (let bx = Math.floor(v.x0 / BLOCK); bx <= Math.floor((v.x1 - 1) / BLOCK); bx++) {
        if (info && blockInWorld(bx, reachOf(info.width, mmo)) && blockInWorld(by, reachOf(info.height, mmo))) out.push([bx, by]);
      }
    return out;
  };
  const tooFar = $derived.by(() => {
    version;
    size;
    cx;
    cy;
    w;
    h;
    return !!info && blocksInView().length > maxBlocks();
  });
  /** When the oldest owners in view were read. */
  const oldest = $derived.by(() => {
    if (tooFar) return null;
    const at = blocksInView().map(([bx, by]) => blocks[`${bx},${by}`]).filter((t) => t != null);
    return at.length ? Math.min(...at) : null;
  });
  async function fetchBlocks(fresh = false) {
    if (!info || !profile) return;
    const list = blocksInView();
    if (list.length > maxBlocks()) return;
    const mine = run;
    const asked = pending;
    const name = profile;
    const sh = shard;
    const wanted = list.map(([bx, by]) => ({ bx, by, key: `${bx},${by}` })).filter(({ key }) => (fresh || !blocks[key]) && !asked.has(key));
    for (const { key } of wanted) {
      asked.add(key);
      blockBatch.add();
    }
    publish();
    for (const { bx, by, key } of wanted) {
      loading++;
      try {
        const got = await ipc.worldBlock(name, sh, bx, by, fresh);
        if (mine !== run) return;
        for (const r of got.rooms) rooms.set(r.room, r);
        blocks = { ...blocks, [key]: got.at };
        version++;
        error = '';
        problem = got.problem ?? '';
      } catch (e) {
        if (mine !== run) return;
        error = String(e);
      } finally {
        loading--;
        if (mine === run) {
          asked.delete(key);
          blockBatch.finish();
          publish();
        }
      }
    }
  }
  function refresh() {
    fetchBlocks(true);
  }

  // Terrain pictures, loaded when first needed and kept.
  const again = () => (resets ? `?reset=${resets}` : '');
  const terrainUrl = (room: string) => `${shard ? `${PIC}${profile}/${shard}` : `${SRV}lmap/${profile}`}/${room}.png${again()}`;
  const pics = new Map<string, HTMLImageElement | 'failed'>();
  // The MMO has official pictures per shard; other servers draw them from their own terrain (lmap).
  function pic(room: string): HTMLImageElement | null {
    if (!profile || !BADGES) return null;
    const key = `${profile}|${shard ?? ''}|${room}`;
    const p = pics.get(key);
    if (p === 'failed') return null;
    if (p) return p.complete && p.naturalWidth ? p : null;
    const img = new Image();
    img.onload = () => draw();
    img.onerror = () => pics.set(key, 'failed');
    counted(terrainBatch, img);
    img.src = terrainUrl(room);
    pics.set(key, img);
    return null;
  }

  // Terrain per tile, read back from the picture once (a picture loaded for reading: crossOrigin, so the canvas may
  // read it; the picture on the map is left as it is). The mock has no pictures: made-up terrain there.
  const grids = new Map<string, Uint8Array | 'loading' | 'failed'>();
  function grid(room: string): Uint8Array | null {
    if (!profile) return null;
    const key = `${profile}|${shard ?? ''}|${room}`;
    const g = grids.get(key);
    if (g instanceof Uint8Array) return g;
    if (g) return null;
    if (!BADGES) {
      const d = terrain.demo(room);
      grids.set(key, d);
      return d;
    }
    grids.set(key, 'loading');
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      try {
        const c = document.createElement('canvas');
        c.width = c.height = 150;
        const x = c.getContext('2d', { willReadFrequently: true })!;
        x.drawImage(img, 0, 0, 150, 150);
        grids.set(key, terrain.decode(x.getImageData(0, 0, 150, 150).data));
        draw();
      } catch {
        grids.set(key, 'failed');
      }
    };
    img.onerror = () => grids.set(key, 'failed');
    img.src = terrainUrl(room);
    return null;
  }
  /** Rooms drawn at a scale, newest last; the oldest go when they hold more than DETAIL_BUDGET pixels. */
  const painted = new Map<string, HTMLCanvasElement>();
  let paintedPx = 0;
  /** Rooms still to be drawn in this frame; the rest wait for the next ones (the picture stands in meanwhile). */
  let paintBudget = 0;
  let paintMore = 0;
  function paintedRoom(room: string, tiles: Uint8Array, t: number): HTMLCanvasElement | null {
    const key = `${profile}|${shard ?? ''}|${room}|${t}`;
    let c = painted.get(key);
    if (c) {
      painted.delete(key);
      painted.set(key, c);
      return c;
    }
    if (paintBudget <= 0) {
      if (!paintMore) paintMore = requestAnimationFrame(() => { paintMore = 0; draw(); });
      return null;
    }
    paintBudget--;
    c = terrain.paint(tiles, t);
    painted.set(key, c);
    paintedPx += c.width * c.height;
    for (const [k, old] of painted) {
      if (paintedPx <= DETAIL_BUDGET || k === key) break;
      painted.delete(k);
      paintedPx -= old.width * old.height;
    }
    return c;
  }

  // Player badges from the server (through the srv scheme), loaded when first needed and kept.
  const badgePics = new Map<string, HTMLImageElement | 'failed'>();
  const badgeUrl = (user: string) => `${SRV}badge/${profile}/${encodeURIComponent(user)}.svg${again()}`;
  function badge(user: string): HTMLImageElement | null {
    if (!BADGES || !profile) return null;
    const p = badgePics.get(user);
    if (p === 'failed') return null;
    if (p) return p.complete && p.naturalWidth ? p : null;
    const img = new Image();
    img.onload = () => draw();
    img.onerror = () => badgePics.set(user, 'failed');
    counted(badgeBatch, img);
    img.src = badgeUrl(user);
    badgePics.set(user, img);
    return null;
  }

  // Owners in a colour of their own, from the name; yours in the shard's colour (green without shards).
  function ownerColor(name: string): string {
    if (info && name === info.username) return shard ? colorOf(shard) : '#4cc38a';
    if (name === INVADER) return INVADER_RED;
    let hsh = 0;
    for (const c of name) hsh = (hsh * 31 + c.charCodeAt(0)) | 0;
    // Players never get red: it is kept for the invaders.
    return `hsl(${25 + (Math.abs(hsh) % 310)} 65% 58%)`;
  }

  function draw() {
    if (!canvas || !info) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = '#0d0e10';
    ctx.fillRect(0, 0, w, h);
    const v = view();
    const showPics = (v.x1 - v.x0) * (v.y1 - v.y0) <= MAX_TERRAIN;
    // Pixels per tile of the drawn rooms: a few fixed steps, so zooming does not draw them again at every step.
    const scale = [8, 12, 16, 24, 32].find((t) => t * 50 >= size * dpr) ?? 32;
    paintBudget = 8;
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
        const tiles = size >= DETAIL_SIZE ? grid(room) : null;
        const drawn = tiles ? paintedRoom(room, tiles, scale) : null;
        const img = showPics && !drawn ? pic(room) : null;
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
            const b = owner === INVADER ? null : badge(owner);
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
          drawRoom({ ctx, X, Y, t: size / 50, color: liveUserColor }, objs, creepsAt);
        } else if (lm) drawLive(ctx, X, Y, lm);
        if (r?.mineral && size >= 48 && !lm) {
          ctx.fillStyle = MINERAL_COLOR[r.mineral] ?? '#fff';
          ctx.font = `700 ${Math.round(size / 6)}px system-ui, sans-serif`;
          ctx.textAlign = 'right';
          ctx.textBaseline = 'bottom';
          ctx.fillText(r.mineral, X + size - 4, Y + size - 3);
        }
        if (layer === 'traffic') drawHeat(ctx, room, X, Y, heatMax);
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
    for (const [room, color] of [[hover?.room, 'rgba(255,255,255,0.8)'], [picked, accent]] as const) {
      const p = room ? parse(room) : null;
      if (!p) continue;
      ctx.strokeStyle = color;
      ctx.lineWidth = 2;
      ctx.strokeRect(px(p.x) + 1, py(p.y) + 1, size - 2, size - 2);
    }
  }
  $effect(() => {
    version;
    cx;
    cy;
    size;
    w;
    h;
    hover;
    picked;
    layer;
    untrack(draw);
  });

  // Mouse: drag to move, wheel to zoom at the mouse, hover for details, click to keep them, double click for the room view.
  let drag = $state<{ x: number; y: number; cx: number; cy: number; moved: boolean } | null>(null);
  const at = (e: MouseEvent) => {
    const b = canvas.getBoundingClientRect();
    return { mx: e.clientX - b.left, my: e.clientY - b.top };
  };
  const roomAt = (mx: number, my: number) => {
    const x = Math.floor(cx + (mx - w / 2) / size);
    const y = Math.floor(cy + (my - h / 2) / size);
    return inWorld(x, y) ? nameOf(x, y) : null;
  };
  function down(e: MouseEvent) {
    if (ambient) return showHint();
    drag = { x: e.clientX, y: e.clientY, cx, cy, moved: false };
  }
  function move(e: MouseEvent) {
    if (ambient) return showHint();
    const { mx, my } = at(e);
    if (drag) {
      const dx = e.clientX - drag.x;
      const dy = e.clientY - drag.y;
      if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
      if (drag.moved) {
        cx = drag.cx - dx / size;
        cy = drag.cy - dy / size;
        hover = null;
        return;
      }
    }
    const room = roomAt(mx, my);
    hover = room ? { room, x: mx, y: my } : null;
  }
  function up(e: MouseEvent) {
    if (drag && !drag.moved) {
      const { mx, my } = at(e);
      picked = roomAt(mx, my);
    }
    if (drag?.moved) want();
    drag = null;
  }
  function dbl(e: MouseEvent) {
    if (ambient) return;
    const { mx, my } = at(e);
    const room = roomAt(mx, my);
    if (room && onshow && rooms.get(room)?.exists !== false) onshow(profile, room, info?.shard ?? null);
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
    if (ambient) return showHint();
    const { mx, my } = at(e);
    const before = { x: cx + (mx - w / 2) / size, y: cy + (my - h / 2) / size };
    size = Math.max(MIN_SIZE, Math.min(MAX_SIZE, size * (e.deltaY < 0 ? 1.2 : 1 / 1.2)));
    cx = before.x - (mx - w / 2) / size;
    cy = before.y - (my - h / 2) / size;
    want();
  }
  function zoom(f: number) {
    size = Math.max(MIN_SIZE, Math.min(MAX_SIZE, size * f));
    want();
  }
  function go() {
    const p = parse(goto);
    if (!p) {
      error = `${goto} is not a room name`;
      return;
    }
    error = '';
    cx = p.x + 0.5;
    cy = p.y + 0.5;
    size = Math.max(size, 30);
    picked = nameOf(p.x, p.y);
    want();
  }
  function home() {
    if (!info?.own.length) return;
    const p = parse(info.own[0])!;
    cx = p.x + 0.5;
    cy = p.y + 0.5;
    size = Math.max(size, near());
    want();
  }

  // Ambient mode (ambient.ts): fullscreen, no controls, the camera tours your rooms and the busiest ones on its own
  // and goes at once to a room where the voice monitor reports a fight, a nuke, a new level or a new room. Esc ends it.
  const DWELL_MS = 22_000;
  const URGENT = new Set(['attack', 'battle', 'battle-end', 'nuke', 'rcl', 'room-gained', 'room-lost']);
  let ambient = $state(false);
  let caption = $state<{ room: string; owner: string | null; line: string } | null>(null);
  let clock = $state('');
  let hint = $state(false);
  let urgent: { room: string; line: string }[] = [];
  let round: string[] = [];
  let tourFrame = 0;
  let tourTimer: ReturnType<typeof setTimeout> | undefined;
  let clockTimer: ReturnType<typeof setInterval> | undefined;
  let hintTimer: ReturnType<typeof setTimeout> | undefined;
  let wasFull = false;
  const unlistenVoice = listen<{ profile: string; notice: { notice: string; event?: { kind: string; room?: string | null; text: string } } }>('voice', (e) => {
    const ev = e.payload.notice.event;
    if (!ambient || e.payload.profile !== profile || e.payload.notice.notice !== 'event' || !ev?.room || !URGENT.has(ev.kind)) return;
    const room = ev.room;
    urgent = [...urgent.filter((u) => u.room !== room), { room, line: ev.text }];
  });
  /** Pixels per room at a stop: the room about half the screen, close enough for every object's shape. */
  const closeSize = () => Math.min(MAX_SIZE, Math.max(DETAIL_ROOM_SIZE, Math.min(w, h) * 0.55));
  function fly(to: amb.View, ms: number, mid: number): Promise<void> {
    const from = { cx, cy, size };
    const t0 = performance.now();
    return new Promise((done) => {
      const step = (now: number) => {
        if (!ambient) return done();
        const t = Math.min(1, (now - t0) / ms);
        const v = amb.between(from, to, t, mid);
        cx = v.cx;
        cy = v.cy;
        size = v.size;
        if (t < 1) tourFrame = requestAnimationFrame(step);
        else done();
      };
      tourFrame = requestAnimationFrame(step);
    });
  }
  /** Rests at a stop, drifting slowly closer; cut short when something urgent comes in. */
  function rest(ms: number): Promise<void> {
    const from = { cx, cy, size };
    const t0 = performance.now();
    return new Promise((done) => {
      const step = (now: number) => {
        if (!ambient) return done();
        const t = Math.min(1, (now - t0) / ms);
        size = from.size * (1 + 0.12 * t);
        if (t < 1 && !(urgent.length && t > 0.25)) tourFrame = requestAnimationFrame(step);
        else done();
      };
      tourFrame = requestAnimationFrame(step);
    });
  }
  async function tour() {
    while (ambient) {
      const next = urgent.shift();
      let room = next?.room;
      if (!room) {
        if (!round.length) round = amb.stops(info?.own ?? [], heat.totals(), 12, caption?.room);
        room = round.shift();
      }
      const p = room ? parse(room) : null;
      if (!room || !p) {
        // Nothing to tour (no rooms of yours, nothing seen yet): look at the whole map and wait.
        caption = null;
        await new Promise((r) => (tourTimer = setTimeout(r, 5000)));
        continue;
      }
      caption = null;
      const dist = Math.hypot(p.x + 0.5 - cx, p.y + 0.5 - cy);
      const to = { cx: p.x + 0.5, cy: p.y + 0.5, size: closeSize() };
      await fly(to, amb.flightMs(dist), amb.midSize(dist, Math.max(w, h), to.size, MIN_SIZE));
      if (!ambient) break;
      want();
      const owner = rooms.get(room)?.owner ?? (info?.own.includes(room) ? info.username : null);
      caption = { room, owner, line: next?.line ?? '' };
      await rest(DWELL_MS);
    }
  }
  async function startAmbient() {
    if (ambient || !info) return;
    ambient = true;
    picked = null;
    hover = null;
    urgent = [];
    round = [];
    // The whole window fills the screen (the map takes it all, see the style); back as it was afterwards.
    try {
      const win = getCurrentWindow();
      wasFull = await win.isFullscreen();
      if (!wasFull) await win.setFullscreen(true);
    } catch {
      // The browser preview has no window to make fullscreen; the map still fills the page.
    }
    const tick = () => (clock = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }));
    tick();
    clockTimer = setInterval(tick, 10_000);
    showHint();
    tour();
  }
  async function stopAmbient() {
    if (!ambient) return;
    ambient = false;
    caption = null;
    cancelAnimationFrame(tourFrame);
    clearTimeout(tourTimer);
    clearInterval(clockTimer);
    try {
      if (!wasFull) await getCurrentWindow().setFullscreen(false);
    } catch {
      // as above
    }
    want();
  }
  function showHint() {
    hint = true;
    clearTimeout(hintTimer);
    hintTimer = setTimeout(() => (hint = false), 3000);
  }
  function ambientKey(e: KeyboardEvent) {
    if (ambient && e.key === 'Escape') {
      e.preventDefault();
      stopAmbient();
    }
  }

  let ro: ResizeObserver | undefined;
  onMount(() => {
    window.addEventListener('keydown', ambientKey);
    ro = new ResizeObserver(() => {
      w = box.clientWidth;
      h = box.clientHeight;
      want();
    });
    ro.observe(box);
    canvas.addEventListener('wheel', wheel, { passive: false });
  });
  onDestroy(() => {
    clearTimeout(publishTimer);
    stopAmbient();
    window.removeEventListener('keydown', ambientKey);
    unlistenVoice.then((f) => f());
    clearTimeout(hintTimer);
    ro?.disconnect();
    clearTimeout(wantTimer);
    cancelAnimationFrame(liveFrame);
    cancelAnimationFrame(paintMore);
    unlisten.then((f) => f());
    unlistenRoom.then((f) => f());
    if (liveSent && profile) ipc.worldLive(profile, shard, [], []).catch(() => {});
  });

  // A clicked room stays in the card (with its buttons) until closed; without one the card follows the mouse.
  const shown = $derived(picked ?? hover?.room ?? null);
  const detail = $derived.by(() => {
    version;
    return shown ? rooms.get(shown) : undefined;
  });
  $effect(() => localStorage.setItem(LKEY, layer));

  // Sources and the owner's rank of the room in the card: asked when the mouse rests on it for a moment (or it is
  // kept), once per room and player.
  const kind = $derived(shown ? kindOf(shown) : null);
  const fkey = (room: string) => `${info?.shard ?? ''}|${room}`;
  let askTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const room = shown;
    const owner = detail?.owner ?? null;
    const exists = detail?.exists;
    clearTimeout(askTimer);
    if (!room || !profile || !exists) return;
    const name = profile;
    const sh = info?.shard ?? null;
    askTimer = setTimeout(async () => {
      const k = fkey(room);
      const highway = kindOf(room)?.includes('ighway');
      if (!highway && !(k in untrack(() => facts))) {
        try {
          const f = await ipc.worldRoom(name, sh, room);
          facts = { ...facts, [k]: f };
        } catch {
          facts = { ...facts, [k]: 'failed' };
        }
      }
      if (owner && owner !== INVADER && !(owner in untrack(() => ranks))) {
        try {
          const r = await ipc.worldRanks(name, owner);
          ranks = { ...ranks, [owner]: r };
        } catch {
          ranks = { ...ranks, [owner]: 'failed' };
        }
      }
    }, picked ? 0 : 350);
  });
  const fact = $derived(shown ? facts[fkey(shown)] : undefined);
  const rank = $derived(detail?.owner ? ranks[detail.owner] : undefined);
  const place = (n: number | null) => (n == null ? '–' : `#${n.toLocaleString()}`);

  const days = (ms: number) => {
    const d = (ms - Date.now()) / 86_400_000;
    return d >= 1 ? `${Math.round(d)} days` : `${Math.max(1, Math.round(d * 24))} h`;
  };
</script>

<div class="world" class:ambient>
  <div class="head">
    <h2>World map</h2>
    {#if info?.shard}<span class="shard"><i class="sdot" style:background={colorOf(info.shard)}></i>{info.shard}</span>{/if}
    <form class="go" onsubmit={(e) => { e.preventDefault(); go(); }}>
      <input bind:value={goto} placeholder="Go to room, e.g. W7N7" aria-label="Go to room" />
      <button type="submit">Go</button>
    </form>
    <div class="zoom" role="group" aria-label="Zoom">
      <button onclick={() => zoom(1 / 1.5)} aria-label="Zoom out">−</button>
      <button onclick={() => zoom(1.5)} aria-label="Zoom in">+</button>
    </div>
    <button onclick={home} disabled={!info?.own.length}>Your rooms</button>
    <button onclick={startAmbient} disabled={!info} title="Fullscreen camera tour over your rooms and where things happen; Esc ends it">Ambient</button>
    <div class="layers" role="radiogroup" aria-label="Show">
      <button role="radio" aria-checked={layer === 'owners'} class:on={layer === 'owners'} onclick={() => (layer = 'owners')}>Owners</button>
      <button role="radio" aria-checked={layer === 'minerals'} class:on={layer === 'minerals'} onclick={() => (layer = 'minerals')}>Minerals</button>
      <button role="radio" aria-checked={layer === 'traffic'} class:on={layer === 'traffic'} onclick={() => (layer = 'traffic')} title="Where creeps went while the rooms were live">Traffic</button>
    </div>
    <button onclick={refresh} disabled={!info || tooFar || loading > 0}>{loading ? 'Loading…' : 'Refresh'}</button>
    <button onclick={resetCache} disabled={!info || resetting} title="Forget everything kept for this map and ask the server again, as on the first start">Cache Reset</button>
    {#if oldest != null && !ambient}<span class="muted small">Owners read {ago(Date.now() - oldest)}</span>{/if}
  </div>
  {#if !profile}
    <p class="muted">The world map needs a login: pick a profile with one in the sidebar, or log in under Settings → Profiles.</p>
  {/if}
  {#if error && !limited}<p class="fail small">{error}</p>{/if}

  <div class="stage" bind:this={box}>
    <canvas bind:this={canvas} style:width="{w}px" style:height="{h}px"
      onmousedown={down} onmousemove={move} onmouseup={up} ondblclick={dbl} onmouseleave={() => { hover = null; drag = null; }}
      class:dragging={!!drag?.moved}></canvas>
    {#if !ambient && (limited || problem || (slow && todo.length))}
      <div class="status" role="status">
        {#if limited}<p>{limitText(error)}</p>
        {:else if problem}<p>No newer owners right now, so the map shows those it had. {isLimit(problem) ? limitText(problem).replace('The map goes on by itself', 'New ones are possible') : problem}</p>{/if}
        {#if slow && todo.length}
          <b>Building the map</b>
          {#each todo as s (s.text)}
            <div class="step"><span>{s.text}</span>{#if s.total}<span class="count">{s.done} of {s.total}</span>{/if}</div>
            <div class="track" class:unknown={!s.total}><i style:width="{s.total ? (s.done / s.total) * 100 : 100}%"></i></div>
          {/each}
          {#if mmo}<small>Only while the cache is empty: after this it comes from your disk.</small>{/if}
        {/if}
      </div>
    {/if}
    {#if info && tooFar}<div class="note">Zoom in to see who owns the rooms (the server allows few map requests).</div>
    {:else if liveError}<div class="note">{liveError}</div>
    {:else if info && size >= LIVE_SIZE && liveCount === 0}<div class="note">Zoom in further to see the rooms live (at most {LIVE_ROOMS} at once).</div>{/if}
    {#if liveCount > 0 && !liveError && !ambient}<div class="live"><i></i>Live · {liveCount} room{liveCount === 1 ? '' : 's'}</div>{/if}
    {#if ambient}
      <div class="vignette"></div>
      {#if caption}
        {#key caption.room}
          <div class="caption">
            <b class="mono">{caption.room}</b>
            {#if caption.owner}<span>{caption.owner}</span>{/if}
            {#if caption.line}<p>{caption.line}</p>{/if}
          </div>
        {/key}
      {/if}
      <div class="clock">{clock}</div>
      <div class="hint" class:on={hint}>Ambient mode · Esc to leave</div>
    {/if}
    {#if shown && info && !ambient}
      <div class="card" class:pinned={!!picked}>
        <div class="top"><b class="mono">{shown}</b>{#if kind}<span class="muted small kind">{kind}</span>{/if}{#if picked}<button class="x" onclick={() => (picked = null)} aria-label="Close">×</button>{/if}</div>
        {#if detail}
          {#if !detail.exists}<p class="muted">Outside the world.</p>
          {:else}
            {#if detail.owner}
              <div class="owner">
                {#if BADGES && detail.owner !== INVADER}<img class="badge" src={badgeUrl(detail.owner)} alt="" width="30" height="30" />{:else}<i class="sdot big" style:background={ownerColor(detail.owner)}></i>{/if}
                <div>
                  <p><b>{detail.owner}</b>{detail.owner === info.username ? ' (you)' : ''} · {detail.level ? `RCL ${detail.level}` : 'reserved'}</p>
                  {#if detail.owner === INVADER}
                    <p class="small invader">NPC: a stronghold or invader core</p>
                  {:else if rank && rank !== 'failed'}
                    <p class="small muted" title="This season ({rank.season}): control points (World) and power processed (Power)">World {place(rank.world)} · Power {place(rank.power)}</p>
                  {:else if rank !== 'failed'}<p class="small muted">Rank …</p>{/if}
                </div>
              </div>
            {:else if !kind?.includes('ighway')}<p class="muted">No owner.</p>{/if}
            {#if detail.mineral || fact}
              <p class="res">
                {#if fact && fact !== 'failed'}<span>{fact.sources} source{fact.sources === 1 ? '' : 's'}</span>{/if}
                {#if detail.mineral}<span><b style:color={MINERAL_COLOR[detail.mineral]}>{detail.mineral}</b> mineral{detail.density ? `, ${DENSITY[detail.density]} density` : ''}</span>{/if}
                {#if fact && fact !== 'failed' && fact.portals}<span>portal</span>{/if}
              </p>
            {:else if !kind?.includes('ighway')}<p class="small muted">Sources …</p>{/if}
            {#if detail.novice}<p class="zone novice">Novice zone{detail.zone_until ? ` · ${days(detail.zone_until)} left` : ''}</p>{/if}
            {#if detail.respawn}<p class="zone respawn">Respawn zone{detail.zone_until ? ` · ${days(detail.zone_until)} left` : ''}</p>{/if}
            {#if detail.power_enabled}<p class="small muted">Power enabled</p>{/if}
            {#if detail.sign}<p class="sign">“{detail.sign}”{#if detail.sign_by}<span class="muted"> — {detail.sign_by}</span>{/if}</p>{/if}
          {/if}
        {:else}
          <p class="muted small">{tooFar ? 'Zoom in to read the owners here.' : 'Reading…'}</p>
        {/if}
        {#if onshow && picked && detail?.exists !== false}
          <button class="primary" onclick={() => onshow(profile, shown!, info?.shard ?? null)}>Show in the room view</button>
        {/if}
      </div>
    {/if}
  </div>
  <div class="legend small muted">
    {#if layer === 'minerals'}
      {#each Object.entries(MINERAL_COLOR) as [m, c] (m)}<span><b style:color={c}>{m}</b></span>{/each}
      <span>stronger colour: denser mineral; frames: owners</span>
    {:else if layer === 'traffic'}
      <span><i style:background="linear-gradient(90deg, {heatColor(0)}, {heatColor(0.5)}, {heatColor(1)})"></i>rarely → often walked</span>
      <span>Counted while the rooms are live (zoomed in), since the map was opened: leave it open over the rooms to see the paths.</span>
    {:else}
    <span><i class="mine" style:background={shard ? colorOf(shard) : '#4cc38a'}></i>yours (white frame)</span>
    <span><i style:background="linear-gradient(90deg, hsl(40 65% 58%), hsl(140 65% 58%), hsl(220 65% 58%), hsl(320 65% 58%))"></i>other players (one colour each)</span>
    <span><i style:background={INVADER_RED}></i>invaders</span>
    <span><i class="dashed"></i>reserved</span>
    <span><i style:background="#4cc38a" style:opacity="0.4"></i>novice zone</span>
    <span><i style:background="#64b5f6" style:opacity="0.4"></i>respawn zone</span>
    {/if}
    <span>Zoom in close to see the rooms live: creeps and structures as dots in their player's colour.</span>
    <span>Drag to move, wheel to zoom, click a room to keep its details, double-click to open it in the room view. Owners are read once and kept {mmo ? '12 hours' : '15 minutes'}; Refresh asks again.</span>
  </div>
</div>

<style>
  .world { display: flex; flex-direction: column; gap: 8px; height: 100%; min-height: 0; }
  .head { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  h2 { font-size: 18px; margin: 0; }
  .shard { display: inline-flex; align-items: center; gap: 5px; font-size: 13px; }
  .sdot { width: 9px; height: 9px; border-radius: 50%; display: inline-block; margin-right: 5px; }
  .go { display: flex; gap: 4px; }
  .go input { width: 170px; font-family: var(--mono); }
  .zoom { display: flex; gap: 2px; }
  .zoom button { width: 30px; }
  .small { font-size: 12.5px; }
  p { margin: 0; }
  .stage { position: relative; flex: 1; min-height: 300px; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; }
  canvas { display: block; cursor: crosshair; }
  canvas.dragging { cursor: grabbing; }
  .live { position: absolute; left: 10px; top: 10px; display: inline-flex; align-items: center; gap: 6px; background: rgba(13, 14, 16, 0.85); border: 1px solid var(--line); border-radius: 6px; padding: 3px 9px; font-size: 12px; color: #e8e8ea; pointer-events: none; font-variant-numeric: tabular-nums; }
  .live i { width: 7px; height: 7px; border-radius: 50%; background: #4cc38a; box-shadow: 0 0 0 3px rgb(76 195 138 / 0.18); }
  .note { position: absolute; left: 50%; bottom: 10px; transform: translateX(-50%); background: rgba(13, 14, 16, 0.85); border: 1px solid var(--line); border-radius: 6px; padding: 4px 10px; font-size: 12.5px; color: var(--muted); pointer-events: none; }
  .status { position: absolute; z-index: 2; left: 50%; top: 10px; transform: translateX(-50%); width: min(400px, calc(100% - 24px)); display: flex; flex-direction: column; gap: 5px;
    padding: 9px 13px; background: rgb(38 30 12 / 0.95); border: 1px solid #f0b43c; border-radius: 8px; color: #ffd982; font-size: 12.5px; pointer-events: none; }
  .status b { font-size: 13px; }
  .status small { font-size: 11.5px; color: #cdb380; }
  .step { display: flex; justify-content: space-between; gap: 12px; }
  .count { flex: none; font-variant-numeric: tabular-nums; }
  .track { height: 4px; border-radius: 2px; background: rgb(240 180 60 / 0.22); overflow: hidden; }
  .track i { display: block; height: 100%; background: #f0b43c; transition: width 0.2s; }
  .track.unknown i { animation: wait 1.4s ease-in-out infinite alternate; }
  @keyframes wait { from { opacity: 0.25; } to { opacity: 0.9; } }
  @media (prefers-reduced-motion: reduce) { .track.unknown i { animation: none; } .track i { transition: none; } }
  .card { position: absolute; right: 10px; top: 10px; width: 250px; background: rgba(23, 25, 29, 0.95); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; display: flex; flex-direction: column; gap: 4px; font-size: 13px; pointer-events: none; }
  .card.pinned { pointer-events: auto; border-color: var(--accent); }
  .top { display: flex; justify-content: space-between; align-items: center; }
  .top b { font-size: 15px; color: var(--accent); }
  .x { background: none; border: none; color: var(--muted); font-size: 18px; cursor: pointer; padding: 0 4px; }
  .mono { font-family: var(--mono); }
  .zone.novice { color: #4cc38a; }
  .zone.respawn { color: #64b5f6; }
  .layers { display: flex; gap: 2px; }
  .layers button { padding: 3px 10px; }
  .layers button.on { border-color: var(--accent); color: var(--accent); }
  .kind { margin-left: auto; margin-right: 6px; font-size: 11.5px; }
  .owner { display: flex; gap: 8px; align-items: center; }
  .badge { width: 30px; height: 30px; flex: none; }
  .sdot.big { width: 14px; height: 14px; }
  .invader { color: #e53935; }
  .res { display: flex; gap: 10px; flex-wrap: wrap; }
  .sign { font-style: italic; overflow-wrap: anywhere; }
  .legend { display: flex; gap: 14px; flex-wrap: wrap; align-items: center; }
  .legend i { display: inline-block; width: 11px; height: 11px; border-radius: 2px; margin-right: 5px; vertical-align: -1px; }
  .legend i.dashed { border: 1px dashed var(--muted); }
  .legend i.mine { box-shadow: inset 0 0 0 1.5px #fff; }
  /* Ambient mode: the map over the whole window (the window itself goes fullscreen), nothing else. */
  .world.ambient { position: fixed; inset: 0; z-index: 1000; background: #0d0e10; gap: 0; }
  .world.ambient .head, .world.ambient .legend, .world.ambient > p { display: none; }
  .world.ambient .stage { border: none; border-radius: 0; }
  .world.ambient canvas { cursor: none; }
  .world.ambient .note { display: none; }
  .vignette { position: absolute; inset: 0; pointer-events: none; background: radial-gradient(ellipse 34% 48% at 50% 50%, transparent 70%, rgb(8 9 11 / 0.62) 100%); }
  .caption { position: absolute; left: 48px; bottom: 44px; color: #e8e8ea; text-shadow: 0 2px 12px rgb(0 0 0 / 0.9); pointer-events: none; display: flex; flex-direction: column; gap: 2px; max-width: 60%; animation: rise 1.2s ease-out; }
  .caption b { font-size: 44px; font-weight: 600; letter-spacing: 0.02em; }
  .caption span { font-size: 18px; opacity: 0.8; }
  .caption p { font-size: 17px; margin-top: 6px; opacity: 0.9; }
  .clock { position: absolute; right: 40px; top: 28px; font-size: 22px; color: #e8e8ea; opacity: 0.55; font-variant-numeric: tabular-nums; text-shadow: 0 2px 10px rgb(0 0 0 / 0.9); pointer-events: none; }
  .hint { position: absolute; left: 50%; top: 24px; transform: translateX(-50%); background: rgba(13, 14, 16, 0.8); border: 1px solid var(--line); border-radius: 6px; padding: 5px 12px; font-size: 13px; color: #e8e8ea; opacity: 0; transition: opacity 0.6s; pointer-events: none; }
  .hint.on { opacity: 1; }
  @keyframes rise { from { opacity: 0; transform: translateY(12px); } to { opacity: 1; transform: none; } }
</style>
