<script lang="ts">
  import { untrack, type Snippet } from 'svelte';

  // A sidebar section that folds away at its title; whether it is open is remembered (`stillsuit.fold.<id>`, so it
  // is part of the exported view choices). The body stays in the page while folded: parts that other code fills in
  // (the room view's menu and tile panel) keep working.
  let { id, title, extra, children }: { id: string; title: string; extra?: Snippet; children: Snippet } = $props();
  const key = () => `stillsuit.fold.${id}`;
  let open = $state(localStorage.getItem(untrack(() => `stillsuit.fold.${id}`)) !== '0');

  function toggle() {
    open = !open;
    localStorage.setItem(key(), open ? '1' : '0');
  }
</script>

<section class="fold" class:closed={!open}>
  <header>
    <button class="title" onclick={toggle} aria-expanded={open} title={open ? 'Fold away' : 'Show'}>
      <span class="chev" aria-hidden="true">▸</span>
      <h2>{title}</h2>
    </button>
    {#if extra}{@render extra()}{/if}
  </header>
  <div class="body" hidden={!open}>{@render children()}</div>
</section>

<style>
  header { display: flex; align-items: center; gap: 8px; }
  .title { display: flex; align-items: center; gap: 6px; background: none; border: none; padding: 0; color: inherit; cursor: pointer; min-width: 0; }
  .title:hover h2 { color: var(--accent); }
  h2 { font-size: 14px; margin: 0; }
  .chev { color: var(--muted); font-size: 11px; transition: transform 120ms ease; transform: rotate(90deg); }
  .closed .chev { transform: none; }
  .body { margin-top: 8px; }
  .body[hidden] { display: none; }
</style>
