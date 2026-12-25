<script lang="ts" module>
  export type LevelLine = { id: string; label: string; version: string; levels: { rcl: number; tick: number }[]; note?: string };
</script>

<script lang="ts">
  // Speedruns side by side: the tick each room level was reached. A click on a level ranks by it.
  import { num } from './testRun.svelte';

  let { rows, noted = '' }: { rows: LevelLine[]; /** Heading of the notes; none: no such column. */ noted?: string } = $props();
  const at = (r: LevelLine, rcl: number) => r.levels.find((l) => l.rcl === rcl)?.tick;
  const top = $derived(Math.max(0, ...rows.flatMap((r) => r.levels.map((l) => l.rcl))));
  const levels = $derived([2, 3, 4, 5, 6, 7, 8].filter((l) => l <= Math.max(5, top)));
  const best = $derived(new Map(levels.map((l) => [l, Math.min(...rows.map((r) => at(r, l) ?? Infinity))])));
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
      <tr><td class="muted">{i + 1}</td><td>{r.label}</td><td class="mono">{r.version}</td>
        {#each levels as l (l)}{@const t = at(r, l)}<td class="num" class:best={t != null && rows.length > 1 && t === best.get(l)} class:muted={t == null}>{t != null ? num(t) : '—'}</td>{/each}
        {#if noted}<td class="muted note">{r.note ?? ''}</td>{/if}</tr>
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
  .best { color: var(--ok, #5fce8b); font-weight: 600; }
  .mono { font: 12px var(--mono); }
  .note { font-size: 12px; white-space: normal; }
</style>
