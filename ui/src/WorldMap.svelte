<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { ambientTour } from './ambientTour.svelte';
  import { ask } from './ask';
  import type { Player } from './api';
  import { commands as ipc } from './bindings';
  import { Heat } from './heat';
  import { BLOCK, blockInWorld, reachOf } from './mapBlocks';
  import { drawMap, ICON_SIZE, LIVE_COLOR, NPC, playerColor, viewOf } from './mapDraw';
  import { readShows, type Shows } from './mapLayers';
  import MapLayers from './MapLayers.svelte';
  import MapLegend from './MapLegend.svelte';
  import { BADGES, mapPictures } from './mapPictures';
  import { frame, type Known } from './mapSearch';
  import MapSearch from './MapSearch.svelte';
  import { ago, Batch, isLimit, limitText, steps } from './mapStatus';
  import { DETAIL_ROOM_SIZE, DETAIL_ROOMS, INVADER, LIVE_ROOMS, LIVE_SIZE, MAX_SIZE, MIN_SIZE, nameOf, parseRoom, type Info, type Layers, type MapRoom } from './mapView';
  import PlayerCard from './PlayerCard.svelte';
  import RoomCard from './RoomCard.svelte';
  import type { Obj } from './roomDraw';
  import { RoomFacts } from './roomFacts.svelte';
  import { fromTheMiddle, PATIENCE, SourceCounts } from './sourceCounts';
  import { scope, current, target, colorOf, inUse } from './scope.svelte';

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
  type LiveObjects = { profile: string; room: string; objects: Obj[]; users: Record<string, string> };
  type LiveRoom = { profile: string; room: string | null; map: { layers: Layers } | null; error: string | null };

  let { onshow }: { onshow?: (profile: string, room: string, shard: string | null) => void } = $props();

  /** Owners are read only when the view covers at most this many blocks. */
  const MAX_BLOCKS = 4;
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
  const facts = new RoomFacts();

  // ---- sources ----
  let sources = new SourceCounts(false, () => {});
  /** The rooms followed only until they told their sources; empty when there are none or rooms are live. */
  let counting = new Set<string>();
  let countTimer: ReturnType<typeof setTimeout> | undefined;
  function startSources() {
    sources.flush();
    clearTimeout(countTimer);
    counting.clear();
    const [name, sh] = [profile, shard];
    const mine = (sources = new SourceCounts(mmo, (found) => ipc.worldSourcesKeep(name, sh, found).catch(() => {})));
    if (!name) return;
    ipc.worldSources(name, sh).then((kept) => {
      if (mine !== sources) return;
      mine.kept(kept);
      draw();
    }, () => {});
  }
  /** This batch is done or took too long: the next one, if the view needs more. */
  function batchDone() {
    clearTimeout(countTimer);
    sources.giveUp([...counting]);
    sources.flush();
    counting = new Set();
    liveSync();
  }
  /** The parts of the map switched on; the older key is of versions that showed one layer at a time. */
  const LKEY = 'stillsuit.worldmap.shows';
  let shows = $state.raw<Shows>(readShows(localStorage.getItem(LKEY), localStorage.getItem('stillsuit.worldmap.layer')));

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

  // ---- the search ----
  let known = $state.raw<Known[]>([]);
  let asking = $state(false);
  /** What a search came to when it found nobody or failed. */
  let nobody = $state('');
  /** The player searched for, and on which profile. */
  let found = $state.raw<{ profile: string; player: Player } | null>(null);
  const foundRooms = $derived.by(() => {
    const p = found?.player.places.find((p) => p.shard === (info?.shard ?? null));
    return p ? [...p.owned, ...p.reserved] : [];
  });
  async function readKnown() {
    const mine = run;
    try {
      const got = await ipc.worldPlayers(profile, shard);
      if (mine === run) known = got;
    } catch {
      // Only suggestions: the server can still be asked.
    }
  }
  /** Read when the search is first used, then again whenever more of the map was read. */
  let knownWanted = $state(false);
  $effect(() => {
    version;
    if (knownWanted && info) untrack(readKnown);
  });
  let search = 0;
  async function findPlayer(name: string) {
    const mine = ++search;
    const who = profile;
    asking = true;
    nobody = '';
    try {
      const player = await ipc.worldPlayer(who, name);
      if (mine !== search || who !== profile) return;
      if (!player) {
        found = null;
        nobody = `Nobody is called ${name} on this server.`;
        return;
      }
      // The server lists no rooms for the invaders; the map knows some.
      if (player.name === INVADER) await readKnown();
      if (mine !== search) return;
      const npc = player.name === INVADER ? known.find((k) => k.name === INVADER) : undefined;
      found = { profile: who, player: npc ? { ...player, places: [{ shard: info?.shard ?? null, owned: npc.owned, reserved: npc.reserved }] } : player };
      picked = null;
      showFound();
    } catch (e) {
      if (mine === search && who === profile) nobody = `Could not look for ${name}: ${e}`;
    } finally {
      if (mine === search) asking = false;
    }
  }
  /** Moves so that all rooms of the player searched for are in view. */
  function showFound() {
    // The player's card covers the left of the map: the rooms go beside it.
    const card = w > 700 ? 270 : 0;
    const v = frame(foundRooms, w - card, h, 60, MIN_SIZE);
    if (!v) return;
    ({ cx, cy, size } = v);
    cx -= card / 2 / size;
    want();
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
    facts.clear();
    known = [];
    startSources();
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
      forget();
      pictures.reset();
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
    // Another shard of the same profile: the player searched for stays.
    if (found?.profile !== profile) found = null;
    search++;
    asking = false;
    nobody = '';
    if (!profile) return;
    const mine = run;
    try {
      const got = await ipc.worldInfo(profile, shard);
      if (mine !== run) return;
      info = got;
      const home = got.own.map(parseRoom).filter((p) => !!p);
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
      showFound();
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
  const view = () => viewOf({ w, h, cx, cy, size });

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
  const live = new Map<string, Layers>();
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
    // No room is live: the connection is free to ask the rooms in view for their sources.
    const ask = !list.length && info && shows.sources && size >= ICON_SIZE
      ? sources.next(fromTheMiddle(view()).filter((r) => { const p = parseRoom(r)!; return inWorld(p.x, p.y) && rooms.get(r)?.exists !== false; }), LIVE_ROOMS)
      : [];
    const key = [...list, ...ask].join(',') + '|' + detail.join(',');
    if (key === liveSent) return;
    liveSent = key;
    clearTimeout(countTimer);
    counting = new Set(ask);
    if (ask.length) countTimer = setTimeout(batchDone, PATIENCE);
    else sources.flush();
    detailSent = detail;
    for (const r of [...live.keys()])
      if (!list.includes(r)) {
        live.delete(r);
        heat.forget(r);
      }
    for (const r of [...details.keys()]) if (!detail.includes(r)) details.delete(r);
    liveCount = list.length;
    try {
      await ipc.worldLive(profile, shard, list.length ? list : ask, detail);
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
    sources.learn(ev.room, ev.map.layers.s?.length ?? 0);
    if (!liveFrame) liveFrame = requestAnimationFrame(() => { liveFrame = 0; draw(); });
    if (counting.size) {
      counting.delete(ev.room);
      if (!counting.size) batchDone();
      return;
    }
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

  const pictures = mapPictures(() => ({ profile, shard }), draw, (what, img) => counted(what === 'terrain' ? terrainBatch : badgeBatch, img));

  /** The colour of your rooms. */
  const mine = $derived(shard ? colorOf(shard) : '#4cc38a');
  // Owners in a colour of their own, from the name; yours in the shard's colour (green without shards).
  function ownerColor(name: string): string {
    if (info && name === info.username) return mine;
    return playerColor(name);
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
    pictures.newFrame();
    drawMap(ctx, dpr, { w, h, cx, cy, size, info, shows, found: found && !tour.on ? { rooms: new Set(foundRooms), color: ownerColor(found.player.name) } : null, rooms, live, details, heat, sourcesOf: (r) => sources.of(r), hover: hover?.room ?? null, picked, pictures, inWorld, ownerColor, userColor: liveUserColor });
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
    shows;
    foundRooms;
    tour.on;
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
    if (tour.on) return tour.showHint();
    drag = { x: e.clientX, y: e.clientY, cx, cy, moved: false };
  }
  function move(e: MouseEvent) {
    if (tour.on) return tour.showHint();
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
    if (tour.on) return;
    const { mx, my } = at(e);
    const room = roomAt(mx, my);
    if (room && onshow && rooms.get(room)?.exists !== false) onshow(profile, room, info?.shard ?? null);
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
    if (tour.on) return tour.showHint();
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
  function go(room: string) {
    const p = parseRoom(room);
    if (!p) return;
    nobody = '';
    cx = p.x + 0.5;
    cy = p.y + 0.5;
    size = Math.max(size, 30);
    picked = nameOf(p.x, p.y);
    want();
  }
  function home() {
    if (!info?.own.length) return;
    const p = parseRoom(info.own[0])!;
    cx = p.x + 0.5;
    cy = p.y + 0.5;
    size = Math.max(size, near());
    want();
  }

  const tour = ambientTour({
    profile: () => profile,
    view: () => ({ cx, cy, size }),
    look: (v) => ({ cx, cy, size } = v),
    box: () => [w, h],
    own: () => info?.own ?? [],
    traffic: () => heat.totals(),
    ownerOf: (room) => rooms.get(room)?.owner ?? (info?.own.includes(room) ? info.username : null),
    settled: want,
  });
  function startAmbient() {
    if (tour.on || !info) return;
    picked = null;
    hover = null;
    tour.start();
  }

  let ro: ResizeObserver | undefined;
  onMount(() => {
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
    tour.end();
    ro?.disconnect();
    clearTimeout(wantTimer);
    cancelAnimationFrame(liveFrame);
    clearTimeout(countTimer);
    sources.flush();
    pictures.stop();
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
  $effect(() => {
    if (shows.sources) untrack(want);
  });
  $effect(() => localStorage.setItem(LKEY, JSON.stringify(shows)));

</script>

<div class="world" class:ambient={tour.on}>
  <div class="head">
    <h2>World map</h2>
    {#if info?.shard}<span class="shard"><i class="sdot" style:background={colorOf(info.shard)}></i>{info.shard}</span>{/if}
    <MapSearch {known} busy={asking} disabled={!info} onopen={() => (knownWanted = true)} onroom={go} onplayer={findPlayer} />
    <div class="zoom" role="group" aria-label="Zoom">
      <button onclick={() => zoom(1 / 1.5)} aria-label="Zoom out">−</button>
      <button onclick={() => zoom(1.5)} aria-label="Zoom in">+</button>
    </div>
    <button onclick={home} disabled={!info?.own.length}>Your rooms</button>
    <button onclick={startAmbient} disabled={!info} title="Fullscreen camera tour over your rooms and where things happen; Esc ends it">Ambient</button>
    <MapLayers {shows} onchange={(s) => (shows = s)} />
    <button onclick={refresh} disabled={!info || tooFar || loading > 0}>{loading ? 'Loading…' : 'Refresh'}</button>
    <button onclick={resetCache} disabled={!info || resetting} title="Forget everything kept for this map and ask the server again, as on the first start">Cache Reset</button>
    {#if oldest != null && !tour.on}<span class="muted small">Owners read {ago(Date.now() - oldest)}</span>{/if}
  </div>
  {#if !profile}
    <p class="muted">The world map needs a login: pick a profile with one in the sidebar, or log in under Settings → Profiles.</p>
  {/if}
  {#if error && !limited}<p class="fail small">{error}</p>{/if}
  {#if nobody}<p class="fail small" role="status">{nobody}</p>{/if}

  <div class="stage" bind:this={box}>
    <canvas bind:this={canvas} style:width="{w}px" style:height="{h}px"
      onmousedown={down} onmousemove={move} onmouseup={up} ondblclick={dbl} onmouseleave={() => { hover = null; drag = null; }}
      class:dragging={!!drag?.moved}></canvas>
    {#if !tour.on && (limited || problem || (slow && todo.length))}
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
    {#if liveCount > 0 && !liveError && !tour.on}<div class="live"><i></i>Live · {liveCount} room{liveCount === 1 ? '' : 's'}</div>{/if}
    {#if tour.on}
      <div class="vignette"></div>
      {#if tour.caption}
        {@const caption = tour.caption}
        {#key caption.room}
          <div class="caption">
            <b class="mono">{caption.room}</b>
            {#if caption.owner}<span>{caption.owner}</span>{/if}
            {#if caption.line}<p>{caption.line}</p>{/if}
          </div>
        {/key}
      {/if}
      <div class="clock">{tour.clock}</div>
      <div class="hint" class:on={tour.hint}>Ambient mode · Esc to leave</div>
    {/if}
    {#if found && info && !tour.on}
      <PlayerCard player={found.player} shard={info.shard} shards={inUse().map((s) => s.name)} badgeUrl={BADGES ? pictures.badgeUrl : null} color={ownerColor(found.player.name)}
        onroom={go} onall={showFound} onshard={(s) => (scope.shard = s)} onclose={() => (found = null)} />
    {/if}
    {#if shown && info && !tour.on}
      <RoomCard room={shown} {detail} {info} {profile} {facts} {tooFar} pinned={!!picked} badgeUrl={BADGES ? pictures.badgeUrl : null} {ownerColor} onclose={() => (picked = null)} {onshow} onplayer={findPlayer} />
    {/if}
  </div>
  <MapLegend {shows} {mmo} {mine} />
</div>

<style>
  .world { display: flex; flex-direction: column; gap: 8px; height: 100%; min-height: 0; }
  .head { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  h2 { font-size: 18px; margin: 0; }
  .shard { display: inline-flex; align-items: center; gap: 5px; font-size: 13px; }
  .sdot { width: 9px; height: 9px; border-radius: 50%; display: inline-block; margin-right: 5px; }
  .zoom { display: flex; gap: 2px; }
  .zoom button { width: 30px; }
  .small { font-size: 12.5px; }
  .mono { font-family: var(--mono); }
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
  /* Ambient mode: the map over the whole window (the window itself goes fullscreen), nothing else. */
  .world.ambient { position: fixed; inset: 0; z-index: 1000; background: #0d0e10; gap: 0; }
  .world.ambient .head, .world.ambient :global(.legend), .world.ambient > p { display: none; }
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
