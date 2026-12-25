<script lang="ts">
  // The log of the run going on, and the way to end it.
  import { series, stopRun, testRun } from './testRun.svelte';
  const waiting = $derived(series.active && series.turns.some((t) => t.state === 'waiting'));
</script>

<div class="run">
  <pre class="log">{testRun.log.join('\n') || 'Starting…'}</pre>
  <div class="row">
    {#if testRun.stopping}<span class="muted">Stopping…</span>
    {:else}
      {#if waiting}<button onclick={() => stopRun(false)} title="Ends this run and goes on with the next bot; what it reached is kept">Skip to the next bot</button>{/if}
      <button onclick={() => stopRun(true)} title="What the run reached is kept">{waiting ? 'Stop all' : 'Stop'}</button>
    {/if}
  </div>
</div>

<style>
  .run { margin: 8px 0; }
  .log { font: 11.5px/1.4 var(--mono); color: var(--muted); background: var(--panel-2); border-radius: 6px; padding: 6px; margin: 0; white-space: pre-wrap; max-height: 200px; overflow: auto; }
  .row { display: flex; gap: 6px; justify-content: end; margin-top: 6px; font-size: 12.5px; }
</style>
