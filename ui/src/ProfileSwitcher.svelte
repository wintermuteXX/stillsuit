<script lang="ts">
  // The sidebar's profile: a card with the profile, whether its server answers and where it is; a click opens the
  // list of profiles to switch to, and "Add profile". Keys: Enter/↓ open, ↑↓ move, Enter picks, Esc closes.
  import { scope } from './scope.svelte';

  let { onpick, onadd }: { onpick: (name: string) => void; onadd: () => void } = $props();

  const current = $derived(scope.profiles.find((p) => p.name === scope.profile));
  const host = (url: string) => url.replace(/^https?:\/\//, '').replace(/\/$/, '');
  const health = $derived(scope.reachable == null ? 'unknown' : scope.reachable ? 'up' : 'down');

  let open = $state(false);
  let active = $state(0);
  let card: HTMLButtonElement | undefined = $state();
  let list: HTMLDivElement | undefined = $state();

  function toggle() {
    open = !open;
    if (open) active = Math.max(0, scope.profiles.findIndex((p) => p.name === scope.profile));
  }
  function pick(name: string) {
    open = false;
    if (name !== scope.profile) onpick(name);
    card?.focus();
  }
  function onKey(e: KeyboardEvent) {
    const n = scope.profiles.length + 1; // the profiles and "Add profile"
    if (!open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        toggle();
      }
      return;
    }
    if (e.key === 'ArrowDown') active = (active + 1) % n;
    else if (e.key === 'ArrowUp') active = (active - 1 + n) % n;
    else if (e.key === 'Escape') open = false;
    else if (e.key === 'Enter' || e.key === ' ') {
      if (active < scope.profiles.length) pick(scope.profiles[active].name);
      else {
        open = false;
        onadd();
      }
    } else if (e.key === 'Tab') {
      open = false;
      return;
    } else return;
    e.preventDefault();
  }
  function outside(e: MouseEvent) {
    if (open && !card?.contains(e.target as Node) && !list?.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onmousedown={outside} />

<div class="switcher">
  <button class="card" class:open bind:this={card} onclick={toggle} onkeydown={onKey} aria-haspopup="listbox" aria-expanded={open}
    title={current ? `${current.name} · ${current.url}` : 'Pick a profile'}>
    <span class="row">
      <span class="dot {health}" title={health === 'up' ? 'The server answers' : health === 'down' ? 'The server does not answer' : ''}></span>
      <b>{current?.name ?? 'No profile'}</b>
      <span class="caret" aria-hidden="true">⇅</span>
    </span>
    {#if current}<span class="sub">{host(current.url)} · {current.kind}{current.login ? '' : ' · no login'}</span>{/if}
  </button>
  {#if open}
    <div class="list" role="listbox" aria-label="Profiles" bind:this={list}>
      {#each scope.profiles as p, i (p.name)}
        <div class="item" class:active={i === active} role="option" aria-selected={p.name === scope.profile} tabindex="-1"
          onmousemove={() => (active = i)} onmousedown={(e) => e.preventDefault()} onclick={() => pick(p.name)} onkeydown={() => {}}>
          <span class="name">{p.name}</span>
          <span class="where">{host(p.url)}{p.login ? '' : ' · no login'}</span>
          <span class="kind">{p.kind}</span>
        </div>
      {/each}
      <div class="item add" class:active={active === scope.profiles.length} role="option" aria-selected="false" tabindex="-1"
        onmousemove={() => (active = scope.profiles.length)} onmousedown={(e) => e.preventDefault()} onclick={() => { open = false; onadd(); }} onkeydown={() => {}}>
        + Add profile
      </div>
    </div>
  {/if}
</div>

<style>
  .switcher { position: relative; margin: 0 4px; }
  .card { display: flex; flex-direction: column; gap: 1px; width: 100%; padding: 6px 9px; text-align: left; border: 1px solid var(--line); border-radius: 8px; background: var(--panel); }
  .card:hover, .card.open { border-color: var(--accent); }
  .row { display: flex; align-items: center; gap: 7px; min-width: 0; }
  .row b { font-weight: 600; font-size: 13.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .caret { margin-left: auto; color: var(--muted); font-size: 12px; }
  .sub { font-size: 11.5px; color: var(--muted); padding-left: 15px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; background: var(--muted); opacity: 0.6; }
  .dot.up { background: var(--ok); opacity: 1; }
  .dot.down { background: var(--fail); opacity: 1; }
  .list { position: absolute; z-index: 50; top: calc(100% + 4px); left: 0; right: 0; max-height: 60vh; overflow: auto; padding: 4px;
    background: var(--panel); border: 1px solid var(--line); border-radius: 8px; box-shadow: 0 6px 20px rgba(0, 0, 0, 0.35); }
  .item { display: grid; grid-template-columns: 1fr auto; column-gap: 8px; padding: 5px 8px; border-radius: 6px; cursor: pointer; font-size: 12.5px; }
  .item.active { background: color-mix(in srgb, var(--accent) 14%, transparent); }
  .item[aria-selected='true'] .name { color: var(--accent); }
  .name { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kind { grid-row: 1 / span 2; grid-column: 2; align-self: center; font-size: 10.5px; color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 0 4px; }
  .where { font-size: 11px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .add { display: block; color: var(--muted); border-top: 1px solid var(--line); border-radius: 0 0 6px 6px; margin-top: 2px; }
</style>
