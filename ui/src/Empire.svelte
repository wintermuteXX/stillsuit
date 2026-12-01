<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { api, type ProfileView } from './api';

  // All own rooms at a glance. Rooms with warnings come first. Refreshed every minute while the tab is open (one
  // request per room plus two); a click on a room shows it in the room view of the Control tab.
  type Room = {
    room: string; level: number; progress: number | null; downgrade_in: number | null; safe_mode_for: number | null;
    energy: number; energy_capacity: number; storage_energy: number | null; storage_used: number | null; storage_capacity: number | null;
    terminal_used: number | null; spawns: number; spawning: string[]; towers: number; own_creeps: number;
    hostile_creeps: number; invaders: number; construction_sites: number; warnings: string[];
  };
  type Empire = { game_time: number | null; rooms: Room[]; problems: [string, string][] };
  const REFRESH_MS = 60_000;

  let { onshow }: { onshow: (profile: string, room: string) => void } = $props();
  let profiles = $state<ProfileView[]>([]);
  let profile = $state('');
  let empire = $state<Empire | null>(null);
  let loading = $state(false);
  let error = $state('');
  let at = $state<Date | null>(null);

  api.profiles().then((p) => {
    profiles = p.filter((x) => x.login);
    profile = (profiles.find((x) => x.is_default) ?? profiles[0])?.name ?? '';
  }).catch(() => {});

  async function load() {
    if (!profile || loading) return;
    loading = true;
    error = '';
    try {
      empire = await invoke<Empire>('empire_get', { name: profile });
      at = new Date();
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }
  // Only the profile triggers a load here (load() reads `loading`, which must not re-trigger it).
  $effect(() => {
    if (!profile) return;
    untrack(() => {
      empire = null;
      load();
    });
  });
  const timer = setInterval(load, REFRESH_MS);
  onDestroy(() => clearInterval(timer));

  const k = (n: number | null | undefined) => (n == null ? '—' : n >= 1e6 ? `${(n / 1e6).toFixed(n >= 1e7 ? 0 : 1)}M` : n >= 1e4 ? `${Math.round(n / 1e3)}k` : String(n));
  const totals = $derived.by(() => {
    const r = empire?.rooms ?? [];
    return { rooms: r.length, creeps: r.reduce((a, x) => a + x.own_creeps, 0), energy: r.reduce((a, x) => a + (x.storage_energy ?? 0), 0), warn: r.filter((x) => x.warnings.length).length };
  });
</script>

<div class="empire">
  <div class="head">
    <label>Profile
      <select bind:value={profile}>{#each profiles as p (p.name)}<option value={p.name}>{p.name} · {p.kind}</option>{/each}</select>
    </label>
    <button onclick={load} disabled={loading || !profile}>{loading ? 'Loading…' : 'Refresh'}</button>
    {#if at}<span class="muted small">updated {at.toLocaleTimeString()} · every minute{empire?.game_time ? ` · tick ${empire.game_time.toLocaleString()}` : ''}</span>{/if}
  </div>
  {#if !profiles.length}<p class="muted">The empire view needs a profile with a login (Settings → Profiles).</p>{/if}
  {#if error}<p class="fail small">{error}</p>{/if}

  {#if empire}
    <p class="summary">
      <b>{totals.rooms}</b> rooms · <b>{totals.creeps}</b> creeps · <b>{k(totals.energy)}</b> energy in storages
      {#if totals.warn}· <span class="warn">{totals.warn} with warnings</span>{/if}
    </p>
    <div class="grid">
      {#each empire.rooms as r (r.room)}
        <button class="room" class:alert={r.warnings.length} onclick={() => onshow(profile, r.room)} title="Show {r.room} in the room view">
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
        </button>
      {/each}
    </div>
    {#if !empire.rooms.length}<p class="muted">No rooms with a controller of yours on this server{profiles.find((p) => p.name === profile)?.kind === 'mmo' ? ' and shard' : ''}.</p>{/if}
    {#each empire.problems as [room, msg] (room)}<p class="fail small">{room}: {msg}</p>{/each}
  {/if}
</div>

<style>
  .empire { display: flex; flex-direction: column; gap: 10px; }
  .head { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .small { font-size: 12.5px; }
  .summary { margin: 0; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); gap: 10px; }
  .room { display: flex; flex-direction: column; gap: 4px; text-align: left; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; cursor: pointer; color: var(--text); font: inherit; }
  .room:hover { border-color: var(--accent); }
  .room.alert { border-color: var(--warn); }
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
