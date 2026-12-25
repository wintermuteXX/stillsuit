<script lang="ts" module>
  import type { LevelStats, Split } from './bindings';
  export type LevelLine = { id: string; label: string; version: string; levels: Split[]; note?: string };
</script>

<script lang="ts">
  // Speedruns side by side: the tick each room level was reached. A click on a level ranks by it, a click on a bot
  // shows how it played on the way to each level.
  import { num } from './testRun.svelte';

  let { rows, noted = '' }: { rows: LevelLine[]; /** Heading of the notes; none: no such column. */ noted?: string } = $props();
  const at = (r: LevelLine, rcl: number) => r.levels.find((l) => l.rcl === rcl)?.tick;
  const top = $derived(Math.max(0, ...rows.flatMap((r) => r.levels.map((l) => l.rcl))));
  const levels = $derived([2, 3, 4, 5, 6, 7, 8].filter((l) => l <= Math.max(5, top)));
  const best = $derived(new Map(levels.map((l) => [l, Math.min(...rows.map((r) => at(r, l) ?? Infinity))])));
  /** The bots whose values are open. */
  let open = $state<string[]>([]);
  const toggle = (id: string) => (open = open.includes(id) ? open.filter((x) => x !== id) : [...open, id]);
  const VALUES: { label: string; title: string; of: (s: LevelStats) => string }[] = [
    { label: 'Extensions', title: 'Extensions standing in the room when the level was reached', of: (s) => String(s.extensions) },
    { label: 'Spawn use', title: 'Share of the time a spawn was at work, since the level before', of: (s) => `${Math.round(s.spawn_use * 100)} %` },
    { label: 'CPU per tick', title: 'Average since the level before, as the server measured it; compare only runs on the same computer', of: (s) => s.cpu.toFixed(1) },
    { label: 'Code errors', title: 'Since the level before: errors nobody caught, and those the bot caught and logged', of: (s) => s.errors.toLocaleString() },
  ];
  /** Ranked by this level; none: the highest level reached, then its tick. */
  let by = $state<number | null>(null);
  const sorted = $derived(
    [...rows].sort((a, b) => {
      if (by != null) return (at(a, by) ?? Infinity) - (at(b, by) ?? Infinity) || 0;
      const [x, y] = [a.levels.at(-1), b.levels.at(-1)];
      return (y?.rcl ?? 0) - (x?.rcl ?? 0) || (x?.tick ?? 0) - (y?.tick ?? 0);
    }));
</script>

<table>
  <thead>
    <tr><th>#</th><th>Bot</th><th>Version</th>
      {#each levels as l (l)}<th class="num" aria-sort={by === l ? 'ascending' : 'none'}><button class:on={by === l} onclick={() => (by = by === l ? null : l)} title="Rank by RCL {l}">RCL {l}</button></th>{/each}
      {#if noted}<th>{noted}</th>{/if}</tr>
  </thead>
  <tbody>
    {#each sorted as r, i (r.id)}
      {@const more = r.levels.some((l) => l.stats)}
      {@const shown = more && open.includes(r.id)}
      <tr><td class="muted">{i + 1}</td><td>{#if more}<button class="bot" aria-expanded={shown} onclick={() => toggle(r.id)} title="How it played on the way to each level"><span class="mark">{shown ? '▾' : '▸'}</span>{r.label}</button>{:else}{r.label}{/if}</td><td class="mono">{r.version}</td>
        {#each levels as l (l)}{@const t = at(r, l)}<td class="num" class:best={t != null && rows.length > 1 && t === best.get(l)} class:muted={t == null}>{t != null ? num(t) : '—'}</td>{/each}
        {#if noted}<td class="muted note">{r.note ?? ''}</td>{/if}</tr>
      {#if shown}
        {#each VALUES as v (v.label)}
          <tr class="value"><td></td><td colspan="2" title={v.title}>{v.label}</td>
            {#each levels as l (l)}{@const s = r.levels.find((x) => x.rcl === l)?.stats}<td class="num" class:bad={v.label === 'Code errors' && !!s?.errors}>{s ? v.of(s) : '—'}</td>{/each}
            {#if noted}<td></td>{/if}</tr>
        {/each}
      {/if}
    {/each}
  </tbody>
</table>

<style>
  table { border-collapse: collapse; font-size: 13px; }
  th, td { text-align: left; padding: 4px 14px 4px 0; border-top: 1px solid var(--line); white-space: nowrap; }
  thead th { border-top: none; font-size: 12px; font-weight: 500; color: var(--muted); }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  th button { background: none; border: none; padding: 0; color: inherit; font: inherit; cursor: pointer; }
  th button:hover, th button.on { color: var(--accent); }
  button.bot { background: none; border: none; padding: 0; color: inherit; font: inherit; cursor: pointer; }
  button.bot:hover { color: var(--accent); }
  .mark { display: inline-block; width: 14px; color: var(--muted); }
  .value td { border-top: none; padding-top: 1px; padding-bottom: 1px; font-size: 12px; color: var(--muted); }
  .value td:nth-child(2) { padding-left: 14px; }
  .value td.bad { color: var(--warn); }
  .best { color: var(--ok, #5fce8b); font-weight: 600; }
  .mono { font: 12px var(--mono); }
  .note { font-size: 12px; white-space: normal; }
</style>
