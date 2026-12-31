<script lang="ts">
  import { latest } from './latest';
  import { commands as ipc } from './bindings';
  import { onDestroy, untrack } from 'svelte';
  import { scope, current, multi, colorOf } from './scope.svelte';
  import Chronicle from './Chronicle.svelte';

  // All own rooms at a glance. Rooms with warnings come first. Refreshed every minute while the tab is open (one
  // request per room plus two); a click on a room shows it in the room view of the Room View tab.
  type Room = {
    room: string; level: number; progress: number | null; downgrade_in: number | null; safe_mode_for: number | null;
    energy: number; energy_capacity: number; storage_energy: number | null; storage_used: number | null; storage_capacity: number | null;
    terminal_used: number | null; spawns: number; spawning: string[]; towers: number; own_creeps: number;
    hostile_creeps: number; invaders: number; construction_sites: number; warnings: string[];
    terrain: string; features: [string, number, number][];
  };
  /** One shard's rooms (MMO), or the whole world (private server: shard null). */
  type Empire = { shard: string | null; game_time: number | null; rooms: Room[]; problems: [string, string][] };
  const REFRESH_MS = 60_000;

  let { onshow }: { onshow: (profile: string, room: string, shard: string | null) => void } = $props();
  // The profile and shard come from the sidebar; all shards with rooms are read, the shard picked only filters.
  const profile = $derived(current()?.login ? scope.profile : '');
  let parts = $state<Empire[] | null>(null);
  const shown = $derived((parts ?? []).filter((e) => !scope.shard || !e.shard || e.shard === scope.shard));
  const shardInfo = (name: string | null) => scope.shards.find((s) => s.name === name);
  let loading = $state(false);
  let error = $state('');
  let at = $state<Date | null>(null);

  const asked = latest();
  async function load() {
    if (!profile || loading) return;
    const name = profile;
    const mine = asked.next();
    loading = true;
    error = '';
    try {
      const got = await ipc.empireGet(name);
      if (!mine()) return;
      parts = got;
      at = new Date();
    } catch (e) {
      if (mine()) error = String(e);
    } finally {
      if (mine()) loading = false;
    }
  }
  // Only the profile triggers a load here (load() reads `loading`, which must not re-trigger it).
  $effect(() => {
    profile;
    untrack(() => {
      // Another profile: its own is read at once, without waiting for the answer of the one before.
      asked.drop();
      loading = false;
      parts = null;
      load();
    });
  });
  const timer = setInterval(load, REFRESH_MS);
  onDestroy(() => clearInterval(timer));

  // A small map of the room to recognise it by: terrain, then roads, walls and ramparts, then the rest on top.
  // Others' structures (marked "!") are red. 3 px per tile.
  const COLORS: Record<string, string> = {
    road: '#6b6f76', constructedWall: '#a3a7ad', rampart: '#2e7d32', spawn: '#ffd54f', extension: '#f0b43c',
    tower: '#e57373', storage: '#e3e5e8', terminal: '#e3e5e8', factory: '#e3e5e8', lab: '#d7dbe0', link: '#d7dbe0',
    nuker: '#e3e5e8', powerSpawn: '#e3e5e8', observer: '#e3e5e8', container: '#8d6e63', controller: '#b39ddb',
    source: '#ffeb3b', mineral: '#64b5f6', extractor: '#64b5f6', keeperLair: '#c62828', portal: '#7e57c2',
    invaderCore: '#c62828', powerBank: '#ef5350', deposit: '#90a4ae',
  };
  const LAYER = (t: string) => (t === 'road' ? 0 : t === 'constructedWall' || t === 'rampart' ? 1 : 2);
  const TILE = 3;

  function sketch(canvas: HTMLCanvasElement, r: Room) {
    const draw = (r: Room) => {
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.fillStyle = '#2a2d33';
      ctx.fillRect(0, 0, 50 * TILE, 50 * TILE);
      if (r.terrain.length === 2500) {
        for (let i = 0; i < 2500; i++) {
          const v = r.terrain.charCodeAt(i) - 48;
          if (!v) continue;
          ctx.fillStyle = v & 1 ? '#111214' : '#2c3a1e';
          ctx.fillRect((i % 50) * TILE, Math.floor(i / 50) * TILE, TILE, TILE);
        }
      }
      for (const layer of [0, 1, 2]) {
        for (const [tag, x, y] of r.features) {
          const type = tag.replace(/!$/, '');
          if (LAYER(type) !== layer) continue;
          ctx.fillStyle = tag.endsWith('!') ? '#ef5350' : (COLORS[type] ?? '#9aa1ab');
          const big = type === 'controller' || type === 'source' || type === 'mineral' || type === 'spawn';
          if (big) ctx.fillRect(x * TILE - 1, y * TILE - 1, TILE + 2, TILE + 2);
          else ctx.fillRect(x * TILE, y * TILE, TILE, TILE);
        }
      }
    };
    draw(r);
    return { update: draw };
  }

  const k = (n: number | null | undefined) => (n == null ? '—' : n >= 1e6 ? `${(n / 1e6).toFixed(n >= 1e7 ? 0 : 1)}M` : n >= 1e4 ? `${Math.round(n / 1e3)}k` : String(n));
  const totals = $derived.by(() => {
    const r = shown.flatMap((e) => e.rooms);
    return { rooms: r.length, creeps: r.reduce((a, x) => a + x.own_creeps, 0), energy: r.reduce((a, x) => a + (x.storage_energy ?? 0), 0), warn: r.filter((x) => x.warnings.length).length };
  });
</script>

<div class="empire">
  <div class="head">
    <h2>Empire</h2>
    <span class="muted small">{scope.profile}{multi() ? ` · ${scope.shard || 'all shards'}` : ''}</span>
    <button onclick={load} disabled={loading || !profile}>{loading ? 'Loading…' : 'Refresh'}</button>
    {#if at}<span class="muted small">updated {at.toLocaleTimeString()} · every minute</span>{/if}
  </div>
  {#if !profile}<p class="muted">The empire view needs a profile with a login (pick one in the sidebar; Settings → Profiles).</p>{/if}
  {#if error}<p class="fail small">{error}</p>{/if}

  {#if parts}
    <p class="summary">
      <b>{totals.rooms}</b> rooms · <b>{totals.creeps}</b> creeps · <b>{k(totals.energy)}</b> energy in storages
      {#if totals.warn}· <span class="warn">{totals.warn} with warnings</span>{/if}
    </p>
    {#each shown as empire (empire.shard ?? '')}
    {#if empire.shard && (multi() || parts.length > 1)}
      {@const info = shardInfo(empire.shard)}
      <h3 class="shard-head"><i class="sdot" style:background={colorOf(empire.shard)}></i>{empire.shard}
        <span class="muted small">{empire.rooms.length} rooms · CPU {info?.cpu ?? '?'}{empire.game_time ? ` · tick ${empire.game_time.toLocaleString()}` : ''}</span>
        {#if info && !info.cpu}<span class="warn small">no CPU: the code on this shard does not run until you give it CPU on screeps.com</span>{/if}
      </h3>
    {/if}
    <div class="grid">
      {#each empire.rooms as r (r.room)}
        <button class="room" class:alert={r.warnings.length} onclick={() => onshow(profile, r.room, empire.shard)} title="Show {r.room} in the room view">
          <canvas class="sketch" width={50 * TILE} height={50 * TILE} use:sketch={r} aria-hidden="true"></canvas>
          <div class="details">
          <div class="top">
            <span class="name">{r.room}</span>
            <span class="rcl" title="Controller level">RCL {r.level}</span>
          </div>
          {#if r.progress != null}
            <div class="bar" title="{Math.round(r.progress * 100)} % to RCL {r.level + 1}"><div style="width: {r.progress * 100}%"></div></div>
          {/if}
          {#each r.warnings as w (w)}<div class="warning">⚠ {w}</div>{/each}
          {#if r.safe_mode_for}<div class="info">Safe mode · {k(r.safe_mode_for)} ticks</div>{/if}
          <dl>
            <dt>Energy</dt><dd>{k(r.energy)} / {k(r.energy_capacity)}</dd>
            {#if r.storage_used != null}<dt>Storage</dt><dd>{k(r.storage_used)} / {k(r.storage_capacity)} <span class="muted">({k(r.storage_energy)} energy)</span></dd>{/if}
            {#if r.terminal_used != null}<dt>Terminal</dt><dd>{k(r.terminal_used)}</dd>{/if}
            <dt>Creeps</dt><dd>{r.own_creeps}{#if r.hostile_creeps}{' · '}<span class="warn">{r.hostile_creeps} hostile</span>{/if}</dd>
            <dt>Spawns</dt><dd>{r.spawns}{#if r.spawning.length}{' · '}<span class="muted">{r.spawning.join(', ')}</span>{/if}</dd>
            <dt>Towers</dt><dd>{r.towers}</dd>
            {#if r.construction_sites}<dt>Sites</dt><dd>{r.construction_sites}</dd>{/if}
            {#if r.downgrade_in != null && r.level < 8}<dt>Downgrade</dt><dd>{k(r.downgrade_in)} ticks</dd>{/if}
          </dl>
          </div>
        </button>
      {/each}
    </div>
    {#each empire.problems as [room, msg] (room)}<p class="fail small">{room}: {msg}</p>{/each}
    {/each}
    {#if !totals.rooms}<p class="muted">No rooms with a controller of yours on this server{scope.shard ? ` and shard ${scope.shard}` : ''}.</p>{/if}
  {/if}
  {#if profile}<Chronicle {profile} />{/if}
</div>

<style>
  .empire { display: flex; flex-direction: column; gap: 10px; }
  .head { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .small { font-size: 12.5px; }
  .summary { margin: 0; }
  h2 { font-size: 18px; margin: 0; }
  .shard-head { display: flex; align-items: baseline; gap: 10px; flex-wrap: wrap; font-size: 15px; margin: 6px 0 0; }
  .sdot { width: 10px; height: 10px; border-radius: 50%; display: inline-block; align-self: center; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(410px, 1fr)); gap: 10px; }
  .room { display: flex; flex-direction: row; gap: 12px; align-items: flex-start; text-align: left; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; cursor: pointer; color: var(--text); font: inherit; }
  .room:hover { border-color: var(--accent); }
  .room.alert { border-color: var(--warn); }
  .sketch { flex: none; width: 150px; height: 150px; border-radius: 4px; image-rendering: pixelated; }
  .details { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  @media (max-width: 520px) { .grid { grid-template-columns: 1fr; } .room { flex-direction: column; } }
  .top { display: flex; justify-content: space-between; align-items: baseline; }
  .name { font: 600 16px var(--mono); color: var(--accent); }
  .rcl { font-size: 12px; color: var(--muted); }
  .bar { height: 4px; background: var(--panel-2); border-radius: 2px; overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); }
  .warning { color: var(--warn); font-size: 12.5px; }
  .info { color: var(--ok); font-size: 12.5px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 1px 10px; margin: 4px 0 0; font-size: 12.5px; }
  dt { color: var(--muted); }
  dd { margin: 0; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .warn { color: var(--warn); }
</style>
