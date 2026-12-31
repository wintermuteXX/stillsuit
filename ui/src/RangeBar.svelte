<script lang="ts">
  // The time range of the recorded stats, the way back from a zoom, and the switch for the events in the charts.
  import { MARKS } from './chart';
  import { pickRange, RANGES, showEvents, view } from './statsView.svelte';
  const kinds = $derived(Object.entries(MARKS).filter(([k]) => view.markers.some((m) => m.kind === k)));
</script>

<div class="bar">
  <div class="ranges" role="radiogroup" aria-label="Range">
    {#each RANGES as r (r.id)}
      <button role="radio" aria-checked={view.range.id === r.id} class:on={view.range.id === r.id} onclick={() => pickRange(r)}>{r.label}</button>
    {/each}
  </div>
  {#if view.zoom}<button onclick={() => (view.zoom = null)}>Reset zoom</button>{:else}<span class="muted small">Drag in a chart to zoom, double-click to go back.</span>{/if}
  <label class="small"><input type="checkbox" checked={view.events} onchange={(e) => showEvents(e.currentTarget.checked)} /> Events</label>
  {#if view.events}{#each kinds as [k, m] (k)}<span class="muted small"><span style:color={m.color}>{m.sign}</span> {m.label}</span>{/each}{/if}
</div>

<style>
  .bar { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .ranges { display: flex; gap: 4px; }
  button { padding: 3px 10px; }
  .on { border-color: var(--accent); color: var(--accent); }
  .small { font-size: 12.5px; }
  label { display: inline-flex; align-items: center; gap: 5px; }
</style>
