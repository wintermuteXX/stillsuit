<script lang="ts">
  // The recorded values room by room: a table of all rooms (sortable, with a little curve), and a chart per value with
  // one line for each of the rooms picked in the table.
  import LineChart from './LineChart.svelte';
  import { hourAverage, LINE_COLORS, nearest, pieces, type Point, type RoomValues } from './chart';
  import { colorOf, multi, scope } from './scope.svelte';
  import { compact, view } from './statsView.svelte';

  let { rooms, from, to, gap, markers }: { rooms: RoomValues[]; from: number; to: number; gap: number; markers: import('./chart').Marker[] } = $props();

  const pct = (v: number) => `${v.toFixed(v < 10 ? 1 : 0)} %`;
  const VALUES = [
    { id: 'harvest', label: 'Energy harvested', short: 'Harvest/h', hint: 'per hour, from the server', format: compact, zero: true },
    { id: 'upgrade', label: 'Controller upgrades', short: 'Upgrade/t', hint: 'points per tick; level 8 keeps none', format: (v: number) => v.toFixed(1), zero: true },
    { id: 'storage', label: 'Energy in storage', short: 'Storage', hint: '', format: compact },
    { id: 'progress', label: 'Controller progress', short: 'Progress', hint: 'of the current level', format: pct },
    { id: 'creeps', label: 'Creeps', short: 'Creeps', hint: 'yours in the room', format: (v: number) => v.toFixed(0), zero: true },
    { id: 'spawning', label: 'Spawns busy', short: 'Spawns', hint: 'averaged over an hour', format: pct, zero: true },
  ];
  const MOST = LINE_COLORS.length;

  const shown = $derived(
    rooms
      .filter((r) => !scope.shard || !r.shard || r.shard === scope.shard)
      .map((r) => ({ ...r, values: { ...r.values, ...(r.values.spawning ? { spawning: hourAverage(r.values.spawning) } : {}) } as Record<string, Point[]> })),
  );
  /** The value at the end of the time in view; none for a room not seen lately. */
  const now = (r: RoomValues, id: string) => {
    const p = nearest(r.values[id] ?? [], to);
    return p && to - p[0] < Math.max(gap, 2 * 3600) ? p[1] : null;
  };

  // ---- picked rooms ----
  const PKEY = $derived(`stillsuit.stats.rooms.${scope.profile}`);
  let picked = $state<string[] | null>(null);
  $effect(() => {
    try {
      const kept = JSON.parse(localStorage.getItem(PKEY) ?? 'null');
      picked = Array.isArray(kept) ? kept.filter((k) => typeof k === 'string') : null;
    } catch {
      picked = null;
    }
  });
  const byName = $derived([...shown].sort((a, b) => a.room.localeCompare(b.room, undefined, { numeric: true })));
  const lines = $derived((picked ?? byName.slice(0, 3).map((r) => r.key)).filter((k) => shown.some((r) => r.key === k)).slice(0, MOST));
  const color = (key: string) => LINE_COLORS[lines.indexOf(key)] ?? 'var(--muted)';
  function pick(keys: string[]) {
    picked = keys;
    localStorage.setItem(PKEY, JSON.stringify(keys));
  }
  const toggle = (key: string) => pick(lines.includes(key) ? lines.filter((k) => k !== key) : lines.length < MOST ? [...lines, key] : lines);
  const title = (r: RoomValues) => (multi() && r.shard && !scope.shard ? `${r.room} · ${r.shard}` : r.room);

  // ---- the table ----
  let sort = $state({ id: 'room', dir: 1 });
  const sortBy = (id: string) => (sort = { id, dir: sort.id === id ? -sort.dir : id === 'room' ? 1 : -1 });
  const table = $derived.by(() => {
    if (sort.id === 'room') return sort.dir > 0 ? byName : [...byName].reverse();
    return [...byName].sort((a, b) => {
      const [x, y] = [now(a, sort.id), now(b, sort.id)];
      return x === null || y === null ? (x === null ? 1 : 0) - (y === null ? 1 : 0) : (x - y) * sort.dir;
    });
  });
  const has = (id: string) => shown.some((r) => r.values[id]?.length);
  const COLUMNS = $derived([{ id: 'level', short: 'RCL', format: (v: number) => v.toFixed(0) }, ...VALUES].filter((c) => has(c.id)));
  const trend = $derived(has('harvest') ? VALUES[0] : VALUES[2]);
  function spark(points: Point[]): string[] {
    const p = points.filter(([t]) => t >= from && t <= to);
    if (p.length < 2) return [];
    const vs = p.map((v) => v[1]);
    const [lo, hi] = [Math.min(...vs), Math.max(...vs)];
    // No more points than pixels.
    const every = Math.ceil(p.length / 110);
    return pieces(p, Math.max(gap, 1500)).map((part) => part.filter((_, i) => i % every === 0 || i === part.length - 1)
      .map(([t, v]) => `${(((t - from) / (to - from)) * 110).toFixed(1)},${(hi > lo ? 22 - ((v - lo) / (hi - lo)) * 20 : 12).toFixed(1)}`).join(' '));
  }
</script>

{#if !shown.length}
  <p class="muted">Nothing recorded per room{scope.shard ? ` on ${scope.shard}` : ''} in this range yet. It comes every 5 minutes while the Room View tab's console is connected.</p>
{:else}
  <div class="wrap">
    <table>
      <thead><tr>
        {#each [{ id: 'room', short: 'Room' }, ...COLUMNS] as c (c.id)}
          <th class:num={c.id !== 'room'} aria-sort={sort.id === c.id ? (sort.dir > 0 ? 'ascending' : 'descending') : undefined}>
            <button onclick={() => sortBy(c.id)}>{c.short}{sort.id === c.id ? (sort.dir > 0 ? ' ▲' : ' ▼') : ''}</button></th>
        {/each}
        <th>{trend.label}</th>
      </tr></thead>
      <tbody>
        {#each table as r (r.key)}
          {@const on = lines.includes(r.key)}
          <tr class:on onclick={() => toggle(r.key)}>
            <td><button class="room" aria-pressed={on} disabled={!on && lines.length >= MOST} title={on ? 'Take it out of the charts' : lines.length >= MOST ? `At most ${MOST} rooms at once` : 'Show it in the charts'}
              onclick={(e) => { e.stopPropagation(); toggle(r.key); }}><i style:background={on ? color(r.key) : 'transparent'} style:border-color={color(r.key)}></i>{r.room}</button>
              {#if multi() && r.shard && !scope.shard}<span class="shard"><i style:background={colorOf(r.shard)}></i>{r.shard}</span>{/if}</td>
            {#each COLUMNS as c (c.id)}{@const v = now(r, c.id)}<td class="num">{v === null ? '–' : c.format(v)}</td>{/each}
            <td><svg width="110" height="24" aria-hidden="true">{#each spark(r.values[trend.id] ?? []) as line, i (i)}<polyline points={line} fill="none" stroke={color(r.key)} stroke-width="1.5" />{/each}</svg></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="picks small muted">
    Click a room to show it in the charts ({lines.length} of at most {MOST}).
    <button onclick={() => pick(table.slice(0, MOST).map((r) => r.key))}>First {Math.min(MOST, shown.length)}</button>
    <button onclick={() => pick([])} disabled={!lines.length}>None</button>
  </div>
  {#if lines.length}
    <div class="charts">
      {#each VALUES.filter((v) => has(v.id)) as v (v.id)}
        {@const series = lines.map((k) => shown.find((r) => r.key === k)!).map((r) => ({ name: title(r), color: color(r.key), points: r.values[v.id] ?? [] }))}
        <section>
          <h3>{v.label}{#if v.hint}<span class="muted hint">{v.hint}</span>{/if}</h3>
          <LineChart points={series[0].points} name={series[0].name} color={series[0].color} extra={series.slice(1)} {from} {to} format={v.format} zero={v.zero}
            gap={v.id === 'harvest' ? Math.max(gap, 1500) : gap} {markers} onzoom={(z) => (view.zoom = z)} />
        </section>
      {/each}
    </div>
  {/if}
{/if}

<style>
  .wrap { overflow-x: auto; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 4px 6px; }
  table { border-collapse: collapse; font-size: 13px; width: 100%; }
  th { text-align: left; font-weight: 500; font-size: 12px; padding: 4px 8px; border-bottom: 1px solid var(--line); color: var(--muted); white-space: nowrap; }
  th button { background: none; border: 0; padding: 0; color: var(--muted); font: inherit; cursor: pointer; }
  th button:hover, th[aria-sort] button { color: var(--text); }
  td { padding: 3px 8px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  tr:last-child td { border-bottom: 0; }
  tbody tr { cursor: pointer; }
  tbody tr:hover, tr.on { background: var(--panel-2); }
  .num { text-align: right; font-family: var(--mono); font-variant-numeric: tabular-nums; }
  .room { background: none; border: 0; padding: 2px 0; font: inherit; font-family: var(--mono); color: var(--text); cursor: pointer; }
  .room i { display: inline-block; width: 9px; height: 9px; border-radius: 50%; margin-right: 7px; border: 1.5px solid; }
  .shard { color: var(--muted); font-size: 12px; margin-left: 8px; }
  .shard i { display: inline-block; width: 7px; height: 7px; border-radius: 50%; margin-right: 4px; }
  td svg { display: block; }
  .picks { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .picks button { padding: 2px 8px; font-size: 12px; }
  .small { font-size: 12.5px; }
  .charts { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(420px, 100%), 1fr)); gap: 10px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; min-width: 0; }
  h3 { font-size: 13px; margin: 0 0 4px; display: flex; justify-content: space-between; gap: 10px; }
  .hint { font-weight: 400; font-size: 12px; }
</style>
