<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { scope, current, target, colorOf } from './scope.svelte';

  // The world map of a shard: terrain from the official map pictures, who owns or reserves a room, novice and
  // respawn zones. The MMO allows few map requests (60 an hour, 400 rooms each), so owners are read once per block of
  // 20 × 20 rooms when you zoom in far enough, kept 15 minutes, and asked again only with Refresh. Details show for
  // the room under the mouse; a click keeps them and offers the room view.
  type MapRoom = {
    room: string; exists: boolean; owner: string | null; level: number | null; novice: boolean; respawn: boolean;
    zone_until: number | null; sign: string | null; sign_by: string | null; power_enabled: boolean;
  };
  type Info = { shard: string | null; width: number; height: number; username: string; own: string[] };

  let { onshow }: { onshow?: (profile: string, room: string, shard: string | null) => void } = $props();

  const BLOCK = 20;
  /** Owners are read only when the view covers at most this many blocks. */
  const MAX_BLOCKS = 4;
  /** Terrain pictures only when at most this many rooms are in view. */
  const MAX_TERRAIN = 1600;
  const MIN_SIZE = 4;
  const MAX_SIZE = 160;
  const PIC = navigator.userAgent.includes('Windows') ? 'http://srv.localhost/map/' : 'srv://localhost/map/';

  const profile = $derived(current()?.login && current()?.kind === 'mmo' ? scope.profile : '');
  const shard = $derived(target());
  let info = $state<Info | null>(null);
  let error = $state('');
  let loading = $state(0);
  /** Blocks read so far, by "bx,by". */
  let blocks = $state<Record<string, true>>({});
  const rooms = new Map<string, MapRoom>();
  let version = $state(0);
  let pending = new Set<string>();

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
  const inWorld = (x: number, y: number) => !!info && x >= -info.width / 2 && x < info.width / 2 && y >= -info.height / 2 && y < info.height / 2;

  // Close enough that the view spans at most 2 × 2 blocks, so the owners are read right away.
  const near = () => Math.min(MAX_SIZE, Math.max(24, Math.ceil(Math.max(w, h) / BLOCK) + 1));

  async function start() {
    info = null;
    error = '';
    blocks = {};
    rooms.clear();
    picked = null;
    if (!profile) return;
    const name = profile;
    try {
      const got = await invoke<Info>('world_info', { name, shard });
      if (name !== profile) return;
      info = got;
      const home = got.own.map(parse).filter((p) => !!p);
      if (home.length) {
        cx = home.reduce((a, p) => a + p!.x, 0) / home.length + 0.5;
        cy = home.reduce((a, p) => a + p!.y, 0) / home.length + 0.5;
        size = near();
      } else {
        cx = 0;
        cy = 0;
        size = 8;
      }
      draw();
      want();
    } catch (e) {
      error = String(e);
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
    wantTimer = setTimeout(fetchBlocks, 400);
  }
  const blocksInView = () => {
    const v = view();
    const out: [number, number][] = [];
    for (let by = Math.floor(v.y0 / BLOCK); by <= Math.floor((v.y1 - 1) / BLOCK); by++)
      for (let bx = Math.floor(v.x0 / BLOCK); bx <= Math.floor((v.x1 - 1) / BLOCK); bx++) {
        const x = bx * BLOCK;
        const y = by * BLOCK;
        if (info && x + BLOCK > -info.width / 2 && x < info.width / 2 && y + BLOCK > -info.height / 2 && y < info.height / 2) out.push([bx, by]);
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
    return !!info && blocksInView().length > MAX_BLOCKS;
  });
  async function fetchBlocks(fresh = false) {
    if (!info || !profile) return;
    const list = blocksInView();
    if (list.length > MAX_BLOCKS) return;
    const name = profile;
    for (const [bx, by] of list) {
      const key = `${bx},${by}`;
      if ((!fresh && blocks[key]) || pending.has(key)) continue;
      pending.add(key);
      loading++;
      try {
        const got = await invoke<MapRoom[]>('world_block', { name, shard, bx, by, fresh });
        if (name !== profile) return;
        for (const r of got) rooms.set(r.room, r);
        blocks = { ...blocks, [key]: true };
        version++;
        error = '';
      } catch (e) {
        error = String(e);
      } finally {
        pending.delete(key);
        loading--;
      }
    }
  }
  function refresh() {
    fetchBlocks(true);
  }

  // Terrain pictures, loaded when first needed and kept.
  const pics = new Map<string, HTMLImageElement | 'failed'>();
  function pic(room: string): HTMLImageElement | null {
    if (!shard) return null;
    const p = pics.get(room);
    if (p === 'failed') return null;
    if (p) return p.complete && p.naturalWidth ? p : null;
    const img = new Image();
    img.onload = () => draw();
    img.onerror = () => pics.set(room, 'failed');
    img.src = `${PIC}${shard}/${room}.png`;
    pics.set(room, img);
    return null;
  }

  // Owners in a colour of their own, from the name; yours in the shard's colour (green without shards).
  function ownerColor(name: string): string {
    if (info && name === info.username) return shard ? colorOf(shard) : '#4cc38a';
    let hsh = 0;
    for (const c of name) hsh = (hsh * 31 + c.charCodeAt(0)) | 0;
    return `hsl(${Math.abs(hsh) % 360} 65% 58%)`;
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
    const terrain = (v.x1 - v.x0) * (v.y1 - v.y0) <= MAX_TERRAIN;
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
        const img = terrain ? pic(room) : null;
        if (img) ctx.drawImage(img, X, Y, size, size);
        else {
          ctx.fillStyle = '#2a2d33';
          ctx.fillRect(X, Y, size, size);
        }
        const owner = r?.owner ?? (own.has(room) ? info.username : null);
        if (owner) {
          const col = ownerColor(owner);
          const reserved = (r?.level ?? 1) === 0;
          ctx.globalAlpha = reserved ? 0.22 : 0.5;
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
          if (!reserved && r?.level && size >= 22) {
            ctx.fillStyle = '#fff';
            ctx.font = `600 ${Math.min(16, size / 3)}px system-ui, sans-serif`;
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText(String(r.level), X + size / 2, Y + size / 2);
          }
        } else if (r && (r.novice || r.respawn)) {
          ctx.globalAlpha = 0.18;
          ctx.fillStyle = r.novice ? '#4cc38a' : '#64b5f6';
          ctx.fillRect(X, Y, size, size);
          ctx.globalAlpha = 1;
        }
      }
    }
    // Sector lines every 10 rooms (the highways), room lines when big enough.
    ctx.lineWidth = 1;
    for (let x = v.x0; x <= v.x1; x++) {
      const sector = ((x % 10) + 10) % 10 === 0;
      if (!sector && size < 14) continue;
      ctx.strokeStyle = sector ? 'rgba(255,255,255,0.16)' : 'rgba(255,255,255,0.05)';
      ctx.beginPath();
      ctx.moveTo(Math.round(px(x)) + 0.5, 0);
      ctx.lineTo(Math.round(px(x)) + 0.5, h);
      ctx.stroke();
    }
    for (let y = v.y0; y <= v.y1; y++) {
      const sector = ((y % 10) + 10) % 10 === 0;
      if (!sector && size < 14) continue;
      ctx.strokeStyle = sector ? 'rgba(255,255,255,0.16)' : 'rgba(255,255,255,0.05)';
      ctx.beginPath();
      ctx.moveTo(0, Math.round(py(y)) + 0.5);
      ctx.lineTo(w, Math.round(py(y)) + 0.5);
      ctx.stroke();
    }
    for (const [room, color] of [[hover?.room, 'rgba(255,255,255,0.8)'], [picked, '#f0b43c']] as const) {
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
    drag = { x: e.clientX, y: e.clientY, cx, cy, moved: false };
  }
  function move(e: MouseEvent) {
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
    const { mx, my } = at(e);
    const room = roomAt(mx, my);
    if (room && onshow && rooms.get(room)?.exists !== false) onshow(profile, room, info?.shard ?? null);
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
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
    ro?.disconnect();
    clearTimeout(wantTimer);
  });

  // A clicked room stays in the card (with its buttons) until closed; without one the card follows the mouse.
  const shown = $derived(picked ?? hover?.room ?? null);
  const detail = $derived.by(() => {
    version;
    return shown ? rooms.get(shown) : undefined;
  });
  const days = (ms: number) => {
    const d = (ms - Date.now()) / 86_400_000;
    return d >= 1 ? `${Math.round(d)} days` : `${Math.max(1, Math.round(d * 24))} h`;
  };
</script>

<div class="world">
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
    <button onclick={refresh} disabled={!info || tooFar || loading > 0}>{loading ? 'Loading…' : 'Refresh'}</button>
  </div>
  {#if !profile}
    <p class="muted">The world map is for the official MMO: pick an MMO profile with a login in the sidebar.</p>
  {/if}
  {#if error}<p class="fail small">{error}</p>{/if}

  <div class="stage" bind:this={box}>
    <canvas bind:this={canvas} style:width="{w}px" style:height="{h}px"
      onmousedown={down} onmousemove={move} onmouseup={up} ondblclick={dbl} onmouseleave={() => { hover = null; drag = null; }}
      class:dragging={!!drag?.moved}></canvas>
    {#if info && tooFar}<div class="note">Zoom in to see who owns the rooms (the server allows few map requests).</div>{/if}
    {#if shown && info}
      <div class="card" class:pinned={!!picked}>
        <div class="top"><b class="mono">{shown}</b>{#if picked}<button class="x" onclick={() => (picked = null)} aria-label="Close">×</button>{/if}</div>
        {#if detail}
          {#if !detail.exists}<p class="muted">Outside the world.</p>
          {:else}
            {#if detail.owner}
              <p><i class="sdot" style:background={ownerColor(detail.owner)}></i>{detail.owner}{detail.owner === info.username ? ' (you)' : ''}
                · {detail.level ? `RCL ${detail.level}` : 'reserved'}</p>
            {:else}<p class="muted">No owner.</p>{/if}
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
    <span><i class="mine" style:background={shard ? colorOf(shard) : '#4cc38a'}></i>yours (white frame)</span>
    <span><i style:background="linear-gradient(90deg, hsl(0 65% 58%), hsl(60 65% 58%), hsl(140 65% 58%), hsl(280 65% 58%))"></i>other players (one colour each)</span>
    <span><i class="dashed"></i>reserved</span>
    <span><i style:background="#4cc38a" style:opacity="0.4"></i>novice zone</span>
    <span><i style:background="#64b5f6" style:opacity="0.4"></i>respawn zone</span>
    <span>Drag to move, wheel to zoom, click a room to keep its details, double-click to open it in the room view. Owners are read once and kept 15 minutes.</span>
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
  .note { position: absolute; left: 50%; bottom: 10px; transform: translateX(-50%); background: rgba(13, 14, 16, 0.85); border: 1px solid var(--line); border-radius: 6px; padding: 4px 10px; font-size: 12.5px; color: var(--muted); pointer-events: none; }
  .card { position: absolute; right: 10px; top: 10px; width: 250px; background: rgba(23, 25, 29, 0.95); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; display: flex; flex-direction: column; gap: 4px; font-size: 13px; pointer-events: none; }
  .card.pinned { pointer-events: auto; border-color: var(--accent); }
  .top { display: flex; justify-content: space-between; align-items: center; }
  .top b { font-size: 15px; color: var(--accent); }
  .x { background: none; border: none; color: var(--muted); font-size: 18px; cursor: pointer; padding: 0 4px; }
  .mono { font-family: var(--mono); }
  .zone.novice { color: #4cc38a; }
  .zone.respawn { color: #64b5f6; }
  .sign { font-style: italic; overflow-wrap: anywhere; }
  .legend { display: flex; gap: 14px; flex-wrap: wrap; align-items: center; }
  .legend i { display: inline-block; width: 11px; height: 11px; border-radius: 2px; margin-right: 5px; vertical-align: -1px; }
  .legend i.dashed { border: 1px dashed var(--muted); }
  .legend i.mine { box-shadow: inset 0 0 0 1.5px #fff; }
</style>
