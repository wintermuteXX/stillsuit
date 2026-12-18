<script lang="ts">
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { scope, current, multi, colorOf } from './scope.svelte';
  import LineChart from './LineChart.svelte';

  // The statistics the official server keeps per room (the game client's Overview): one stat over an hour, a day or
  // a week, per room, plus the totals of every stat. The server keeps them whether STILLSUIT runs or not. Answers are
  // kept 5 minutes; Refresh asks again.
  const INTERVALS = [
    { id: 8, label: '1 hour', step: '8 min' },
    { id: 180, label: '24 hours', step: '3 h' },
    { id: 1440, label: '7 days', step: '1 day' },
  ];
  const STATS = [
    { id: 'energyHarvested', label: 'Energy harvested' },
    { id: 'energyControl', label: 'To controllers' },
    { id: 'energyCreeps', label: 'On creeps' },
    { id: 'energyConstruction', label: 'On construction' },
    { id: 'creepsProduced', label: 'Creeps produced' },
    { id: 'creepsLost', label: 'Creeps lost' },
    { id: 'powerProcessed', label: 'Power processed' },
  ];
  const ROOM_COLORS = ['#ffd54f', '#64b5f6', '#4cc38a', '#e57373', '#b39ddb', '#f0b43c', '#4dd0e1', '#a1887f'];
  const MAX_LINES = 8;

  type Series = { shard: string; room: string; points: [number, number][]; total: number };
  type Overview = { interval: number; stat: string; totals: Record<string, number>; series: Series[]; shards: string[] };

  const IKEY = 'stillsuit.stats.interval';
  const SKEY = 'stillsuit.stats.stat';
  let interval = $state(INTERVALS.find((i) => String(i.id) === localStorage.getItem(IKEY)) ?? INTERVALS[1]);
  let stat = $state(STATS.find((s) => s.id === localStorage.getItem(SKEY)) ?? STATS[0]);
  const profile = $derived(current()?.login ? scope.profile : '');
  // Which official server: screeps.com, or e.g. screeps.com/season.
  const where = $derived((current()?.url ?? 'https://screeps.com').replace(/^https?:\/\//, '').replace(/\/$/, ''));
  let data = $state<Overview | null>(null);
  let loading = $state(false);
  let error = $state('');

  async function load(fresh = false) {
    if (!profile) return;
    loading = true;
    error = '';
    const want = { name: profile, interval: interval.id, stat: stat.id };
    try {
      const got = await invoke<Overview>('overview_get', { ...want, fresh });
      if (want.name === profile && want.interval === interval.id && want.stat === stat.id) data = got;
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    profile;
    interval;
    stat;
    localStorage.setItem(IKEY, String(interval.id));
    localStorage.setItem(SKEY, stat.id);
    untrack(() => load());
  });

  const k = (v: number) => (Math.abs(v) >= 1e6 ? `${(v / 1e6).toFixed(2)}M` : Math.abs(v) >= 1e4 ? `${(v / 1e3).toFixed(0)}k` : Math.round(v).toLocaleString());
  // The sidebar's shard filters the rooms; the totals are the server's, for all shards. When the answer names the
  // shards differently than the sidebar (none of its rooms on that shard), all rooms show rather than none.
  const onShard = $derived((data?.series ?? []).filter((s) => !scope.shard || s.shard === scope.shard));
  const shardMismatch = $derived(!!scope.shard && !onShard.length && !!data?.series.length);
  const rooms = $derived(shardMismatch ? (data?.series ?? []) : onShard);
  const anyTotal = $derived(Object.values(data?.totals ?? {}).some((v) => v));
  // Lost creeps per room: on the MMO the server put all of them in one room (checked), so per room it says nothing.
  const perRoom = $derived(stat.id !== 'creepsLost');
  const sum = $derived(rooms.reduce((a, s) => a + s.total, 0));
  const top = $derived(rooms.filter((s) => s.total > 0).slice(0, MAX_LINES));
  const colorFor = (s: Series) => ROOM_COLORS[top.indexOf(s) % ROOM_COLORS.length] ?? 'var(--muted)';
  // All rooms together, one value per time.
  const all = $derived.by<[number, number][]>(() => {
    const m = new Map<number, number>();
    for (const s of rooms) for (const [t, v] of s.points) m.set(t, (m.get(t) ?? 0) + v);
    return [...m.entries()].sort((a, b) => a[0] - b[0]);
  });
  const span = $derived.by(() => {
    const ts = all.map((p) => p[0]);
    const step = interval.id * 60;
    return ts.length ? { from: Math.min(...ts) - step, to: Math.max(...ts) } : { from: 0, to: 1 };
  });
</script>

<div class="official">
  <div class="head">
    <div class="chips" role="radiogroup" aria-label="Range">
      {#each INTERVALS as i (i.id)}
        <button role="radio" aria-checked={interval.id === i.id} class:on={interval.id === i.id} onclick={() => (interval = i)}>{i.label}</button>
      {/each}
    </div>
    <button onclick={() => load(true)} disabled={loading || !profile}>{loading ? 'Loading…' : 'Refresh'}</button>
  </div>
  <p class="small muted">
    What {where} keeps per room, also for the time STILLSUIT was not running; one value every {interval.step}.
    Kept here for 5 minutes.
  </p>
  {#if !profile}<p class="muted">The server's stats need a profile with a login (pick one in the sidebar; Settings → Profiles).</p>{/if}
  {#if error}<p class="fail small">{error}</p>{/if}

  {#if data}
    <div class="tiles" role="radiogroup" aria-label="Statistic">
      {#each STATS as s (s.id)}
        <button class="tile" role="radio" aria-checked={stat.id === s.id} class:on={stat.id === s.id} onclick={() => (stat = s)}>
          <span class="tl">{s.label}</span>
          <span class="tv">{k(data.totals[s.id] ?? 0)}</span>
        </button>
      {/each}
    </div>
    <p class="small muted">The tiles: all rooms{multi() ? ' on all shards' : ''} in the last {interval.label}. Click one to see it per room.</p>

    {#if shardMismatch}<p class="small muted">{where} has no rooms of yours on {scope.shard} in its answer; these are on {[...new Set(data.series.map((s) => s.shard))].join(', ')}.</p>{/if}
    {#if !data.series.length && !anyTotal}
      <p class="warn small">{where} answered, but with no numbers at all for your player in the last {interval.label}
        (shards in the answer: {data.shards.length ? data.shards.join(', ') : 'none'}). Either it keeps no statistics there, or your rooms had nothing
        to count yet; Refresh asks again.</p>
    {:else if !rooms.length || !sum}
      <p class="muted">No {stat.label.toLowerCase()} in the last {interval.label}{scope.shard && !shardMismatch ? ` on ${scope.shard}` : ''}.</p>
    {:else}
      <div class="charts">
        <section>
          <h3>{stat.label} per {interval.step}, all rooms{scope.shard ? ` · ${scope.shard}` : ''}<span class="muted now">{k(sum)} in all</span></h3>
          <LineChart points={all} color="var(--accent)" from={span.from} to={span.to} format={k} gap={interval.id * 60 * 3} />
        </section>
        {#if perRoom}
        <section>
          <h3>Per room{rooms.filter((s) => s.total > 0).length > top.length ? ` · the ${top.length} with the most` : ''}</h3>
          <LineChart
            points={top[0]?.points ?? []}
            name={top[0]?.room ?? ''}
            color={top[0] ? colorFor(top[0]) : 'var(--accent)'}
            extra={top.slice(1).map((s) => ({ name: s.room, color: colorFor(s), points: s.points }))}
            from={span.from}
            to={span.to}
            format={k}
            gap={interval.id * 60 * 3}
          />
          <div class="legend">{#each top as s (s.shard + s.room)}<span><i style:background={colorFor(s)}></i>{s.room}</span>{/each}</div>
        </section>
        {/if}
      </div>

      {#if perRoom}
      <table>
        <thead><tr><th>Room</th>{#if multi()}<th>Shard</th>{/if}<th class="num">{stat.label}</th><th class="share">Share</th></tr></thead>
        <tbody>
          {#each rooms as s (s.shard + s.room)}
            <tr>
              <td class="mono">{#if top.includes(s)}<i class="dot" style:background={colorFor(s)}></i>{/if}{s.room}</td>
              {#if multi()}<td><i class="dot" style:background={colorOf(s.shard)}></i>{s.shard}</td>{/if}
              <td class="num">{s.total.toLocaleString()}</td>
              <td class="share"><div class="bar"><div style="width: {sum ? (s.total / sum) * 100 : 0}%"></div></div><span class="muted">{sum ? Math.round((s.total / sum) * 100) : 0} %</span></td>
            </tr>
          {/each}
        </tbody>
      </table>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .official { display: flex; flex-direction: column; gap: 10px; }
  .warn { color: var(--warn); }
  .head { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  .chips { display: flex; gap: 4px; }
  .chips button { padding: 3px 10px; }
  .chips button.on { border-color: var(--accent); color: var(--accent); }
  .small { font-size: 12.5px; margin: 0; }
  p { margin: 0; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 8px; }
  .tile { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; cursor: pointer; color: var(--text); font: inherit; text-align: left; }
  .tile:hover { border-color: var(--muted); }
  .tile.on { border-color: var(--accent); }
  .tl { font-size: 11px; letter-spacing: 0.06em; text-transform: uppercase; color: var(--muted); }
  .tv { font: 600 19px var(--mono); }
  .tile.on .tv { color: var(--accent); }
  .charts { display: grid; grid-template-columns: repeat(auto-fit, minmax(420px, 1fr)); gap: 10px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; }
  h3 { font-size: 13px; margin: 0 0 4px; display: flex; justify-content: space-between; gap: 10px; }
  .now { font-weight: 400; font-size: 12px; font-family: var(--mono); }
  .legend { display: flex; gap: 12px; flex-wrap: wrap; font-size: 12px; color: var(--muted); margin-top: 2px; }
  .legend i, .dot { display: inline-block; width: 9px; height: 9px; border-radius: 50%; margin-right: 5px; }
  table { border-collapse: collapse; font-size: 13px; max-width: 760px; }
  th { text-align: left; font-weight: 500; color: var(--muted); font-size: 12px; padding: 4px 10px; border-bottom: 1px solid var(--line); }
  td { padding: 4px 10px; border-bottom: 1px solid var(--line); }
  .num { text-align: right; font-family: var(--mono); font-variant-numeric: tabular-nums; }
  .mono { font-family: var(--mono); }
  .share { min-width: 180px; }
  td.share { display: flex; align-items: center; gap: 8px; }
  .bar { flex: 1; height: 5px; background: var(--panel-2); border-radius: 3px; overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); }
</style>
