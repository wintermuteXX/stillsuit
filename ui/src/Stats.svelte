<script lang="ts">
  import { scope, current, multi } from './scope.svelte';
  import Official from './Official.svelte';
  import Recorded from './Recorded.svelte';

  // What STILLSUIT records while it runs, all rooms together or each on its own, and what screeps.com keeps per room
  // (the game's Overview). The part last looked at is kept; profiles without the server's stats (local servers) open
  // on the recorded part.
  type Part = 'overview' | 'rooms' | 'official';
  const PARTS: Part[] = ['overview', 'rooms', 'official'];
  const KEY = 'stillsuit.stats.part';
  const mmo = $derived(current()?.kind === 'mmo');
  const season = $derived(/\/season\/?$/.test(current()?.url ?? ''));
  let picked = $state<Part>(PARTS.find((p) => p === localStorage.getItem(KEY)) ?? 'overview');
  const part = $derived<Part>(picked === 'official' && !mmo ? 'overview' : picked);
  function pick(p: Part) {
    picked = p;
    localStorage.setItem(KEY, p);
  }
</script>

<div class="stats">
  <div class="head">
    <h2>Stats</h2>
    <span class="muted small">{scope.profile}{multi() ? ` · ${scope.shard || 'all shards'}` : ''}</span>
    <div class="parts" role="tablist" aria-label="Kind of stats">
      <button role="tab" aria-selected={part === 'overview'} class:active={part === 'overview'} title="All rooms together, recorded by STILLSUIT" onclick={() => pick('overview')}>Overview</button>
      <button role="tab" aria-selected={part === 'rooms'} class:active={part === 'rooms'} title="Room by room, recorded by STILLSUIT" onclick={() => pick('rooms')}>Rooms</button>
      <button role="tab" aria-selected={part === 'official'} class:active={part === 'official'} disabled={!mmo}
        title={mmo ? 'What the official server keeps per room' : 'The official MMO only'} onclick={() => pick('official')}>{season ? 'Season' : 'Screeps.com'}</button>
    </div>
  </div>
  {#if part === 'official'}<Official />{:else}<Recorded {part} />{/if}
</div>

<style>
  .stats { display: flex; flex-direction: column; gap: 10px; }
  .head { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  h2 { font-size: 18px; margin: 0; }
  .small { font-size: 12.5px; }
  .parts { display: flex; gap: 4px; }
  .parts button { background: none; border: 1px solid var(--line); padding: 3px 10px; }
  .parts button.active { border-color: var(--accent); background: var(--panel-2); color: var(--accent); }
  .parts button:disabled { opacity: 0.5; cursor: default; }
</style>
