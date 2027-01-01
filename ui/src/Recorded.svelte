<script lang="ts">
  import { commands as ipc } from './bindings';
  import { onDestroy, untrack } from 'svelte';
  import { scope, current, inUse, multi, colorOf, loadProfiles } from './scope.svelte';
  import LineChart from './LineChart.svelte';

  import { byRoom, levelUps, MARKS, type Marker, type Point } from './chart';
  import RangeBar from './RangeBar.svelte';
  import RoomStats from './RoomStats.svelte';
  import { compact as k, view } from './statsView.svelte';

  // Values recorded while STILLSUIT runs with the Room View tab's console connected to a profile: CPU and memory per
  // minute, the rest every 5 minutes. Recent days in detail, older ones as hourly averages, 30 days in all. `part`:
  // all rooms together, or each on its own.
  let { part }: { part: 'overview' | 'rooms' } = $props();
  const one = (v: number) => v.toFixed(1);
  const CHARTS = [
    { id: 'harvest', label: 'Energy harvested per hour', tile: 'Energy / h', format: k, color: '#ffd54f', zero: true },
    { id: 'cpu', label: 'CPU used per tick', tile: 'CPU / tick', format: one, color: 'var(--accent)', average: true },
    { id: 'bucket', label: 'CPU bucket', tile: 'Bucket', format: (v: number) => v.toFixed(0), color: '#4dd0e1', zero: true, lowest: true },
    { id: 'storage_energy', label: 'Energy in storages', tile: 'Storage energy', format: k, color: '#e0a800' },
    { id: 'upgrade', label: 'Controller upgrades per tick', tile: 'Upgrade / tick', format: one, color: '#4cc38a', zero: true, average: true },
    { id: 'gcl', label: 'GCL (level and progress)', tile: 'GCL', format: (v: number) => v.toFixed(2), color: '#b39ddb' },
    { id: 'gpl', label: 'GPL (level and progress)', tile: 'GPL', format: (v: number) => v.toFixed(2), color: '#e57373' },
    { id: 'credits', label: 'Credits', tile: 'Credits', format: k, color: '#4dd0e1' },
    { id: 'creeps', label: 'Creeps in own rooms', tile: 'Creeps', format: (v: number) => v.toFixed(0), color: '#4cc38a' },
    { id: 'rooms', label: 'Rooms', tile: 'Rooms', format: (v: number) => v.toFixed(0), color: '#9aa1ab' },
    { id: 'storage_used', label: 'Everything in storages', tile: '', format: k, color: '#a1887f' },
    { id: 'memory', label: 'Memory (KB)', tile: 'Memory', format: (v: number) => `${v.toFixed(0)} KB`, color: '#64b5f6' },
    { id: 'tick', label: 'Seconds per tick', tile: 'Tick', format: (v: number) => `${v.toFixed(2)} s`, color: '#90a4ae', average: true },
  ];

  // Profile and shard from the sidebar. On the MMO, all but GCL, GPL and credits are also kept per shard
  // (`cpu@shard3`): with all shards picked, each shard gets its own line in its colour; with one, only its line.
  const ACCOUNT = new Set(['gcl', 'gpl', 'credits']);
  const PER_SHARD = { has: (id: string) => !ACCOUNT.has(id) };
  const profile = $derived(current()?.login ? scope.profile : '');
  const range = $derived(view.range);
  let data = $state.raw<Record<string, Point[]>>({});
  let perRoom = $state.raw<Record<string, Point[]>>({});
  let noted = $state.raw<Marker[]>([]);
  let now = $state(Math.floor(Date.now() / 1000));
  let error = $state('');

  let asked = 0;
  async function load() {
    if (!profile) return;
    const mine = ++asked;
    const [t, since] = [Math.floor(Date.now() / 1000), Math.floor(Date.now() / 1000) - range.secs];
    try {
      const shards = scope.shards.map((s) => s.name);
      const metrics = CHARTS.flatMap((c) => [c.id, ...(PER_SHARD.has(c.id) ? shards.map((s) => `${c.id}@${s}`) : [])]);
      const [all, rooms, events] = await Promise.all([ipc.historyGet(profile, metrics, since), ipc.historyRooms(profile, since), ipc.historyEvents(profile, since)]);
      if (mine !== asked) return;
      now = t;
      data = all as Record<string, Point[]>;
      perRoom = rooms as Record<string, Point[]>;
      // Levels come from the recorded rooms below: the diary knows only those reached while voice watched.
      noted = events.filter((e) => MARKS[e.kind] && e.kind !== 'rcl').map((e) => ({ t: e.at, kind: e.kind, text: e.text || `${MARKS[e.kind].label}${e.room ? ` in ${e.room}` : ''}${e.owner ? ` (${e.owner})` : ''}` }));
      error = '';
    } catch (e) {
      if (mine === asked) error = String(e);
    }
  }
  $effect(() => {
    profile;
    range;
    scope.shards;
    untrack(load);
  });
  $effect(() => {
    profile;
    view.zoom = null;
  });
  const rooms = $derived(byRoom(perRoom));
  $effect(() => {
    const ups = rooms.filter((r) => !scope.shard || !r.shard || r.shard === scope.shard).flatMap((r) => levelUps(r.room, r.values.level ?? []));
    view.markers = [...noted, ...ups];
  });
  const markers = $derived(view.events ? view.markers : []);
  const span = $derived(view.zoom ?? { from: now - range.secs, to: now });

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
  /** A tile: the value now (jumpy ones as the average of the last hour) and how it changed over the range. */
  function tile(c: (typeof CHARTS)[number]) {
    const l = lines(c);
    // The shards' buckets do not add up: the one lowest now is the one to know.
    const low = c.lowest && !l.points.length && l.extra.length > 1
      ? l.extra.reduce((a, b) => ((b.points.at(-1)?.[1] ?? Infinity) < (a.points.at(-1)?.[1] ?? Infinity) ? b : a)) : null;
    const p = (low?.points ?? last(l)).filter(([t]) => t >= span.from && t <= span.to);
    if (!p.length) return null;
    const end = p[p.length - 1];
    const mean = (l: Point[]) => l.reduce((a, [, v]) => a + v, 0) / l.length;
    const v = c.average ? mean(p.filter(([t]) => t > end[0] - 3600)) : end[1];
    const was = c.average ? mean(p.filter(([t]) => t < p[0][0] + 3600)) : p[0][1];
    const change = c.format(Math.abs(v - was));
    // Values no one adds up over the shards say whose they are.
    const of = low ?? (!l.points.length && l.extra.length > 1 ? l.extra.find((e) => e.points.length) : null);
    return { name: of ? `${c.tile} · ${of.name}` : c.tile, v: c.format(v), change: change === c.format(0) ? '' : `${v > was ? '+' : '−'}${change}` };
  }
  let switching = $state(false);
  async function recordBucket(on: boolean) {
    switching = true;
    try {
      await ipc.bucketRecord(profile, on);
      await loadProfiles();
      // The answer takes a tick or two.
      if (on) setTimeout(load, 8000);
      error = '';
    } catch (e) {
      error = String(e);
    } finally {
      switching = false;
    }
  }
  const has = (l: Line) => l.points.length > 0 || l.extra.some((e) => e.points.length > 0);
  const last = (l: Line) => (l.points.length ? l.points : (l.extra.find((e) => e.points.length)?.points ?? []));
  const timer = setInterval(load, 60_000);
  onDestroy(() => clearInterval(timer));

  const empty = $derived(CHARTS.every((c) => !has(lines(c))));
  // An hour between values means hourly averages: a gap is only a gap beyond that.
  const gap = $derived(range.secs > 2 * 86400 ? 2 * 3600 + 60 : 900);
</script>

<div class="recorded">
  <RangeBar />
  {#if error}<p class="fail small">{error}</p>{/if}
  {#if !profile}<p class="muted">Recorded stats need a profile with a login (pick one in the sidebar; Settings → Profiles).</p>
  {:else if part === 'rooms'}<RoomStats {rooms} from={span.from} to={span.to} {gap} {markers} />
  {:else if empty}<p class="muted">Nothing recorded for {profile} in this range yet. Open the Room View tab with this profile and let it run.</p>
  {:else}
    <div class="tiles">
      {#each CHARTS.filter((c) => c.tile) as c (c.id)}
        {@const t = tile(c)}
        {#if t}<div class="tile"><span class="tl">{t.name}</span><span class="tv">{t.v}</span><span class="ts muted">{t.change ? `${t.change} in ${view.zoom ? 'this part' : range.label}` : 'unchanged'}</span></div>{/if}
      {/each}
    </div>
    <div class="charts">
      {#each CHARTS as c (c.id)}
        {@const l = lines(c)}
        {#if has(l)}
          {@const pts = last(l)}
          <section>
            <h3>{c.label}{#if pts.length && (l.points.length || l.extra.length < 2)}<span class="muted now">{' '}now {c.format(pts[pts.length - 1][1])}</span>{/if}</h3>
            <LineChart points={l.points} name={l.name} extra={l.extra} from={span.from} to={span.to} format={c.format} color={l.color} zero={c.zero}
              gap={c.id === 'harvest' ? Math.max(gap, 1500) : gap} {markers} onzoom={(z) => (view.zoom = z)} />
            {#if l.extra.length}
              <div class="legend">{#if l.points.length}<span><i style:background={l.color}></i>all</span>{/if}{#each l.extra as e (e.name)}<span><i style:background={e.color}></i>{e.name}</span>{/each}</div>
            {/if}
          </section>
        {/if}
      {/each}
    </div>
  {/if}
  {#if profile && part === 'overview'}
    <label class="small ask"><input type="checkbox" checked={!!current()?.record_bucket} disabled={switching} onchange={(e) => recordBucket(e.currentTarget.checked)} />
      <span>Record the CPU bucket <span class="muted">– no server tells it, so STILLSUIT asks the game's console for <code>Game.cpu.bucket</code> every 5 minutes{multi() ? ', on each shard with rooms' : ''}.
        It only reads, costs your bot next to no CPU and is hidden in this console; the official client shows it.</span></span></label>
  {/if}
  <p class="small muted">
    Recorded while STILLSUIT runs and the Room View tab's console is connected to the profile: CPU and memory every minute,
    the rest every 5 minutes. The last 48 hours in detail, older days as hourly averages, 30 days in all. Harvested energy
    comes from the official server, so other servers have none.
  </p>
</div>

<style>
  .recorded { display: flex; flex-direction: column; gap: 10px; }
  .small { font-size: 12.5px; margin: 0; }
  .ask { display: flex; gap: 6px; align-items: baseline; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(135px, 1fr)); gap: 8px; }
  .tile { display: flex; flex-direction: column; gap: 2px; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; }
  .tl { font-size: 11px; letter-spacing: 0.06em; text-transform: uppercase; color: var(--muted); }
  .tv { font: 600 19px var(--mono); }
  .ts { font-size: 11.5px; }
  .charts { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(420px, 100%), 1fr)); gap: 10px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; min-width: 0; }
  h3 { font-size: 13px; margin: 0 0 4px; display: flex; justify-content: space-between; }
  .now { font-weight: 400; font-size: 12px; font-family: var(--mono); }
  .legend { display: flex; gap: 12px; font-size: 12px; color: var(--muted); margin-top: 2px; }
  .legend i { display: inline-block; width: 9px; height: 9px; border-radius: 50%; margin-right: 5px; }
</style>
