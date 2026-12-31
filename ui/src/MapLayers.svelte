<script lang="ts">
  // The menu that switches the parts of the world map on and off.
  import { DEFAULT_SHOWS, GROUPS, isDefault, type Shows } from './mapLayers';

  let { shows, onchange }: { shows: Shows; onchange: (shows: Shows) => void } = $props();
  let open = $state(false);
  /** The menu opens to the left when there is no room to the right. */
  let left = $state(false);
  let root: HTMLDivElement;
  function toggle() {
    left = root.getBoundingClientRect().left + 440 > innerWidth;
    open = !open;
  }
</script>

<svelte:window onpointerdown={(e) => { if (open && !root.contains(e.target as Node)) open = false; }} onkeydown={(e) => { if (e.key === 'Escape') open = false; }} />

<div class="layers" bind:this={root}>
  <button class:on={open} aria-expanded={open} aria-controls="map-layers" onclick={toggle} title="Choose what the map shows">Layers ▾</button>
  {#if open}
    <div class="menu" class:left id="map-layers">
      {#each GROUPS as g (g.title)}
        <fieldset>
          <legend>{g.title}</legend>
          {#each g.parts as p (p.part)}
            <label title={p.hint}><input type="checkbox" checked={shows[p.part]} onchange={(e) => onchange({ ...shows, [p.part]: e.currentTarget.checked })} />{p.label}</label>
          {/each}
        </fieldset>
      {/each}
      <button class="reset" disabled={isDefault(shows)} onclick={() => onchange({ ...DEFAULT_SHOWS })}>Reset</button>
    </div>
  {/if}
</div>

<style>
  .layers { position: relative; }
  .layers > button.on { border-color: var(--accent); color: var(--accent); }
  .menu { position: absolute; z-index: 20; top: calc(100% + 4px); left: 0; display: grid; grid-template-columns: repeat(2, max-content); gap: 10px 22px; padding: 12px 14px;
    background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35); font-size: 13px; }
  .menu.left { left: auto; right: 0; }
  fieldset { display: flex; flex-direction: column; gap: 5px; margin: 0; padding: 0; border: 0; min-width: 0; }
  legend { padding: 0 0 5px; font-size: 11.5px; letter-spacing: 0.05em; text-transform: uppercase; color: var(--muted); }
  label { display: flex; align-items: center; gap: 7px; cursor: pointer; white-space: nowrap; }
  label input { margin: 0; }
  .reset { grid-column: 1 / -1; justify-self: end; }
</style>
