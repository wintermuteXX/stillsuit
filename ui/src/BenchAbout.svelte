<script lang="ts">
  // The line below the picks of Speedrun and Duel: what the test is, where it plays, and its file.
  import { ask } from './ask';
  import { api, type ScenarioItem } from './api';
  import NewTest from './NewTest.svelte';
  import ScenarioEditor from './ScenarioEditor.svelte';
  import { isSpeedrunMod, realRoom, shortMod } from './testRun.svelte';

  let { item, items, ticks = item.ticks, onroom, onchanged }: {
    item: ScenarioItem;
    items: ScenarioItem[];
    ticks?: number;
    onroom: (profile: string, room: string) => void;
    /** A file was made (its path), changed or deleted. */
    onchanged: (made?: string) => void;
  } = $props();
  let editing = $state<string | null>(null);
  let copying = $state(false);
  let error = $state('');
  async function remove() {
    if (!(await ask(`Delete ${item.name} (${item.path})? Its reports stay.`, 'Delete'))) return;
    await api.scenarioDelete(item.path.split(/[\\/]/).pop()!).catch((e) => (error = String(e)));
    onchanged();
  }
</script>

<div class="about">
  <span class="muted">{item.about} · at most {ticks.toLocaleString()} ticks{item.runs > 1 ? ` · ${item.runs} runs${item.kind === 'duel' ? ', sides swap' : ''}` : ''}</span>
  {#if item.rooms_chosen}
    {#each item.rooms.filter(realRoom) as r (r)}<button class="room" title="Open {r} in the room view (profile bench)" onclick={() => onroom('bench', r)}>{r}</button>{/each}
  {:else}<span class="muted" title="Free rooms with a controller and two sources; kept from then on, so every bot plays on the same map">rooms chosen at the first run</span>{/if}
  {#each (item.mods ?? []).filter((m) => item.kind === 'duel' || !isSpeedrunMod(m)) as m (m)}<span class="room" title="Server mod: the benchmark server gets it for this run">{shortMod(m)}</span>{/each}
  <span class="spacer"></span>
  <button class="text" onclick={() => (editing = item.path)}>{item.editable ? 'Edit' : 'View'}</button>
  <button class="text" onclick={() => (copying = true)} title="One of yours from this, e.g. with another room or number of runs">Duplicate</button>
  {#if item.editable}<button class="text" onclick={remove}>Delete</button>{/if}
</div>
{#if error}<p class="fail">{error}</p>{/if}
{#if copying}
  {#key item.path}
    <NewTest {items} from={`copy:${item.path}`} name={`${item.name}-copy`} oncancel={() => (copying = false)}
      onmade={(path) => { copying = false; editing = path; onchanged(path); }} />
  {/key}
{/if}
{#if editing}
  {#key editing}
    <ScenarioEditor path={editing} oncopy={() => { editing = null; copying = true; }} onclose={(changed) => { editing = null; if (changed) onchanged(); }} />
  {/key}
{/if}

<style>
  .about { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; font-size: 12px; margin: 2px 0 0; }
  .spacer { flex: 1; }
  .fail { font-size: 12px; margin: 2px 0 0; }
  .room { font: 11.5px var(--mono); padding: 0 6px; border: 1px solid var(--line); border-radius: 4px; background: none; color: var(--text); }
  button.room:hover { border-color: var(--accent); color: var(--accent); }
  .text { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; }
</style>
