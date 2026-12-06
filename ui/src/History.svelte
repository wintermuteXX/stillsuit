<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { scope, current, inUse, multi, colorOf } from './scope.svelte';
  import LineChart from './LineChart.svelte';

  // Values recorded while STILLSUIT runs with the Control tab's console connected to a profile: CPU and memory per
  // minute, GCL and storage every 5 minutes. Recent days in detail, older ones as hourly averages, 30 days in all.
  const RANGES = [
    { id: '6h', label: '6 h', secs: 6 * 3600 },
    { id: '24h', label: '24 h', secs: 86400 },
    { id: '7d', label: '7 days', secs: 7 * 86400 },
    { id: '30d', label: '30 days', secs: 30 * 86400 },
  ];
  const k = (v: number) => (Math.abs(v) >= 1e6 ? `${(v / 1e6).toFixed(2)}M` : Math.abs(v) >= 1e4 ? `${(v / 1e3).toFixed(0)}k` : v.toFixed(0));
  const CHARTS = [
    { id: 'cpu', label: 'CPU used per tick', format: (v: number) => v.toFixed(1), color: 'var(--accent)' },
    { id: 'memory', label: 'Memory (KB)', format: (v: number) => `${v.toFixed(0)} KB`, color: '#64b5f6' },
    { id: 'gcl', label: 'GCL (level and progress)', format: (v: number) => v.toFixed(2), color: '#b39ddb' },
    { id: 'storage_energy', label: 'Energy in storages', format: k, color: '#ffd54f' },
    { id: 'storage_used', label: 'Everything in storages', format: k, color: '#e3e5e8' },
    { id: 'creeps', label: 'Creeps in own rooms', format: (v: number) => v.toFixed(0), color: '#4cc38a' },
    { id: 'rooms', label: 'Rooms', format: (v: number) => v.toFixed(0), color: '#9aa1ab' },
  ];

  // Profile and shard from the sidebar. On the MMO, CPU, memory and the rooms' values are also kept per shard
  // (`cpu@shard3`): with all shards picked, each shard gets its own line in its colour; with one, only its line.
  const PER_SHARD = new Set(['cpu', 'memory', 'storage_energy', 'storage_used', 'creeps', 'rooms']);
  const profile = $derived(current()?.login ? scope.profile : '');
  let range = $state(RANGES[1]);
  let data = $state<Record<string, [number, number][]>>({});
  let now = $state(Math.floor(Date.now() / 1000));
  let error = $state('');

  async function load() {
    if (!profile) return;
    now = Math.floor(Date.now() / 1000);
    try {
      const shards = scope.shards.map((s) => s.name);
      const metrics = CHARTS.flatMap((c) => [c.id, ...(PER_SHARD.has(c.id) ? shards.map((s) => `${c.id}@${s}`) : [])]);
      data = await invoke('history_get', { name: profile, metrics, since: now - range.secs });
      error = '';
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => {
    profile;
    range;
    scope.shards;
    untrack(load);
  });

  type Line = { points: [number, number][]; name: string; color: string; extra: { name: string; color: string; points: [number, number][] }[] };
  /** What a chart draws: the total (or the only line), plus a line per shard. */
  function lines(c: (typeof CHARTS)[number]): Line {
    const own = (s: string) => data[`${c.id}@${s}`] ?? [];
    if (!PER_SHARD.has(c.id) || !scope.shards.length) return { points: data[c.id] ?? [], name: '', color: c.color, extra: [] };
    if (scope.shard) return { points: own(scope.shard), name: scope.shard, color: colorOf(scope.shard), extra: [] };
    const shards = inUse().filter((s) => own(s.name).length);
    // One shard only: its line (or the total from before shards were told apart).
    if (!multi()) return { points: data[c.id]?.length ? data[c.id] : own(shards[0]?.name ?? ''), name: '', color: c.color, extra: [] };
    // The total in the text colour: the chart's own colour may be a shard's.
    return { points: data[c.id] ?? [], name: 'all', color: 'var(--text)', extra: shards.map((s) => ({ name: s.name, color: s.color, points: own(s.name) })) };
  }
  const has = (l: Line) => l.points.length > 0 || l.extra.some((e) => e.points.length > 0);
  const last = (l: Line) => (l.points.length ? l.points : (l.extra.find((e) => e.points.length)?.points ?? []));
  const timer = setInterval(load, 60_000);
  onDestroy(() => clearInterval(timer));

  const empty = $derived(CHARTS.every((c) => !has(lines(c))));
  // An hour between values means hourly averages: a gap is only a gap beyond that.
  const gap = $derived(range.secs > 2 * 86400 ? 2 * 3600 + 60 : 900);
</script>

<div class="history">
  <div class="head">
    <h2>History</h2>
    <span class="muted small">{scope.profile}{multi() ? ` · ${scope.shard || 'all shards'}` : ''}</span>
    <div class="ranges" role="radiogroup" aria-label="Range">
      {#each RANGES as r (r.id)}
        <button role="radio" aria-checked={range.id === r.id} class:on={range.id === r.id} onclick={() => (range = r)}>{r.label}</button>
      {/each}
    </div>
  </div>
  <p class="small muted">
    Recorded while STILLSUIT runs and the Control tab's console is connected to the profile: CPU and memory every minute,
    GCL and storage every 5 minutes. The last 48 hours in detail, older days as hourly averages, 30 days in all.
  </p>
  {#if error}<p class="fail small">{error}</p>{/if}
  {#if !profile}<p class="muted">History needs a profile with a login (pick one in the sidebar; Settings → Profiles).</p>
  {:else if empty}<p class="muted">Nothing recorded for {profile} in this range yet. Open the Control tab with this profile and let it run.</p>{/if}

  <div class="charts">
    {#each CHARTS as c (c.id)}
      {@const l = lines(c)}
      {#if has(l)}
        {@const pts = last(l)}
        <section>
          <h3>{c.label}{#if pts.length}<span class="muted now">{' '}now {c.format(pts[pts.length - 1][1])}</span>{/if}</h3>
          <LineChart points={l.points} name={l.name} extra={l.extra} from={now - range.secs} to={now} format={c.format} color={l.color} {gap} />
          {#if l.extra.length}
            <div class="legend">{#if l.points.length}<span><i style:background={l.color}></i>all</span>{/if}{#each l.extra as e (e.name)}<span><i style:background={e.color}></i>{e.name}</span>{/each}</div>
          {/if}
        </section>
      {/if}
    {/each}
  </div>
</div>

<style>
  .history { display: flex; flex-direction: column; gap: 10px; }
  .head { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  .ranges { display: flex; gap: 4px; }
  .ranges button { padding: 3px 10px; }
  .ranges button.on { border-color: var(--accent); color: var(--accent); }
  .small { font-size: 12.5px; margin: 0; }
  .charts { display: grid; grid-template-columns: repeat(auto-fill, minmax(420px, 1fr)); gap: 10px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; }
  h3 { font-size: 13px; margin: 0 0 4px; display: flex; justify-content: space-between; }
  .now { font-weight: 400; font-size: 12px; font-family: var(--mono); }
  h2 { font-size: 18px; margin: 0; }
  .legend { display: flex; gap: 12px; font-size: 12px; color: var(--muted); margin-top: 2px; }
  .legend i { display: inline-block; width: 9px; height: 9px; border-radius: 50%; margin-right: 5px; }
</style>
