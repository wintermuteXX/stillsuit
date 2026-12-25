<script lang="ts">
  // A new test of yours: a name and what it starts from (a template, or a copy of one in the list).
  import { api, type ScenarioItem } from './api';

  let { items, from = 'template:empty', name = '', skip = [], onmade, oncancel }: {
    items: ScenarioItem[];
    from?: string;
    name?: string;
    /** Templates that belong to another part (benchmarks and duels in Scenario). */
    skip?: string[];
    onmade: (path: string) => void;
    oncancel: () => void;
  } = $props();
  let start = $state((() => from)());
  let called = $state((() => name)());
  let templates = $state<string[]>([]);
  let error = $state('');
  api.scenarioTemplates().then((t) => (templates = t.names)).catch((e) => (error = String(e)));

  async function make() {
    error = '';
    try {
      onmade(await api.scenarioCreate(called.trim(), start.startsWith('template:') ? start.slice(9) : null, start.startsWith('copy:') ? start.slice(5) : null));
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="make">
  <input bind:value={called} placeholder="Name, e.g. raid-drain" aria-label="Name of the new test" onkeydown={(e) => e.key === 'Enter' && called.trim() && make()} />
  <select bind:value={start} aria-label="Start from">
    <optgroup label="Template">
      {#each templates.filter((t) => !skip.includes(t)) as t (t)}<option value="template:{t}">{t === 'empty' ? 'Empty (with hints)' : t}</option>{/each}
    </optgroup>
    {#if items.some((i) => !i.error)}
      <optgroup label="Copy of">
        {#each items.filter((i) => !i.error) as i (i.path)}<option value="copy:{i.path}">{i.name}</option>{/each}
      </optgroup>
    {/if}
  </select>
  <button class="primary" onclick={make} disabled={!called.trim()}>Make</button>
  <button onclick={oncancel}>Cancel</button>
  {#if error}<p class="fail">{error}</p>{/if}
</div>

<style>
  .make { display: flex; gap: 6px; flex-wrap: wrap; margin: 8px 0; }
  .make input { flex: 1; min-width: 140px; }
  .fail { flex-basis: 100%; font-size: 12px; margin: 0; }
</style>
