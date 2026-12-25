<script lang="ts">
  // Speedrun, Scenario, Duel: a page with two parts, the test itself and its highscores.
  import type { Snippet } from 'svelte';
  import { syncRun } from './testRun.svelte';

  let { label, children, scores }: { label: string; children: Snippet; scores: Snippet } = $props();
  const key = (() => `stillsuit.page.${label}`)();
  let part = $state<'run' | 'scores'>(localStorage.getItem(key) === 'scores' ? 'scores' : 'run');
  $effect(() => localStorage.setItem(key, part));
  syncRun();
</script>

<div class="parts" role="tablist" aria-label={label}>
  <button role="tab" aria-selected={part === 'run'} class:active={part === 'run'} onclick={() => (part = 'run')}>{label}</button>
  <button role="tab" aria-selected={part === 'scores'} class:active={part === 'scores'} onclick={() => (part = 'scores')}>Highscores</button>
</div>
{#if part === 'run'}<div class="narrow">{@render children()}</div>{:else}{@render scores()}{/if}

<style>
  .narrow { max-width: 760px; }
  .parts { display: flex; gap: 4px; margin-bottom: 12px; }
  .parts button { background: none; border: 1px solid var(--line); padding: 3px 10px; }
  .parts button.active { border-color: var(--accent); background: var(--panel-2); color: var(--accent); }
</style>
