<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { api, type ProfileView } from './api';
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

  let profiles = $state<ProfileView[]>([]);
  let profile = $state('');
  let range = $state(RANGES[1]);
  let data = $state<Record<string, [number, number][]>>({});
  let now = $state(Math.floor(Date.now() / 1000));
  let error = $state('');

  api.profiles().then((p) => {
    profiles = p.filter((x) => x.login);
    profile = (profiles.find((x) => x.is_default) ?? profiles[0])?.name ?? '';
  }).catch(() => {});

  async function load() {
    if (!profile) return;
    now = Math.floor(Date.now() / 1000);
    try {
      data = await invoke('history_get', { name: profile, metrics: CHARTS.map((c) => c.id), since: now - range.secs });
      error = '';
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => {
    profile;
    range;
    untrack(load);
  });
  const timer = setInterval(load, 60_000);
  onDestroy(() => clearInterval(timer));

  const empty = $derived(CHARTS.every((c) => !(data[c.id]?.length)));
  // An hour between values means hourly averages: a gap is only a gap beyond that.
  const gap = $derived(range.secs > 2 * 86400 ? 2 * 3600 + 60 : 900);
</script>

<div class="history">
  <div class="head">
    <label>Profile
      <select bind:value={profile}>{#each profiles as p (p.name)}<option value={p.name}>{p.name} · {p.kind}</option>{/each}</select>
    </label>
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
  {#if !profiles.length}<p class="muted">History needs a profile with a login (Settings → Profiles).</p>
  {:else if empty}<p class="muted">Nothing recorded for {profile} in this range yet. Open the Control tab with this profile and let it run.</p>{/if}

  <div class="charts">
    {#each CHARTS as c (c.id)}
      {#if data[c.id]?.length}
        <section>
          <h3>{c.label}{#if data[c.id].length}<span class="muted now">{' '}now {c.format(data[c.id][data[c.id].length - 1][1])}</span>{/if}</h3>
          <LineChart points={data[c.id]} from={now - range.secs} to={now} format={c.format} color={c.color} {gap} />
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
</style>
