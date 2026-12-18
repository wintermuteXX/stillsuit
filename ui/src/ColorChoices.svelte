<script lang="ts">
  // One colour group in Settings → Appearance (the room data cards, the tags in Tests): grey like the rest, the
  // colours STILLSUIT picks, or your own per item, with a preview. Takes effect at once, in every window.
  import { untrack } from 'svelte';
  import { setColors, storedColors, type ColorGroup, type ColorMode } from './theme';

  let { group, title, intro, colourful, labels, look }: {
    group: ColorGroup;
    title: string;
    intro: string;
    /** What "Colourful" means, e.g. "Tools brown, Memory green". */
    colourful: string;
    /** Item name → what it is called in the app. */
    labels: Record<string, string>;
    /** The preview: a card with a heading, or a small tag. */
    look: 'card' | 'tag';
  } = $props();

  // The group never changes for a section; read its stored state once.
  const now = untrack(() => storedColors(group));
  let mode = $state<ColorMode>(now.mode);
  let own = $state<Record<string, string>>({ ...now.colors });
  const shown = $derived(mode === 'grey' ? null : mode === 'colourful' ? group.defaults : own);
  const changed = $derived(Object.entries(group.defaults).some(([k, v]) => own[k] !== v));

  function pick(m: ColorMode) {
    mode = m;
    setColors(group, m);
  }
  function ownColor(name: string, c: string) {
    own[name] = c.toLowerCase();
    mode = 'custom';
    setColors(group, 'custom', { [name]: c });
  }
  function reset() {
    own = { ...group.defaults };
    setColors(group, 'custom', group.defaults);
  }
</script>

<section>
  <h3>{title}</h3>
  <p class="small muted">{intro}</p>
  <div class="choices" role="radiogroup" aria-label={title}>
    {#each [['grey', 'Grey', 'like the rest (default)'], ['colourful', 'Colourful', colourful], ['custom', 'Own colours', '']] as [id, label, hint] (id)}
      <label class="check">
        <input type="radio" name={group.modeKey} checked={mode === id} onchange={() => pick(id as ColorMode)} />
        {label}{#if hint}<span class="small muted"> — {hint}</span>{/if}
      </label>
    {/each}
  </div>
  {#if mode === 'custom'}
    <div class="row own-row">
      {#each Object.keys(group.defaults) as name (name)}
        <label class="own">{labels[name] ?? name} <input type="color" value={own[name]} oninput={(e) => ownColor(name, (e.target as HTMLInputElement).value)} /></label>
      {/each}
      <button onclick={reset} disabled={!changed}>Reset</button>
    </div>
  {/if}
  <div class="row sample">
    {#each Object.keys(group.defaults) as name (name)}
      <span class={look} class:tinted={!!shown} style:--c={shown?.[name]}>{labels[name] ?? name}</span>
    {/each}
  </div>
</section>

<style>
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { margin: 0 0 6px; font-size: 14px; }
  .choices { display: flex; flex-direction: column; gap: 4px; }
  .check { display: flex; align-items: center; gap: 6px; margin: 2px 0; }
  .row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .own-row { margin-top: 6px; gap: 12px; }
  .own { display: inline-flex; align-items: center; gap: 6px; }
  .own input { width: 36px; height: 26px; padding: 0; border: 1px solid var(--line); background: none; }
  .sample { margin-top: 10px; }
  .small { font-size: 12.5px; }
  .card { flex: 1; max-width: 180px; padding: 6px 10px; border: 1px solid var(--line); border-radius: 6px; font-weight: 600; font-size: 13px; }
  .card.tinted { border-color: color-mix(in srgb, var(--c) 75%, transparent); background: color-mix(in srgb, var(--c) 12%, transparent);
    color: color-mix(in srgb, var(--c) 70%, var(--text)); }
  .tag { font-size: 11px; color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 0 5px; }
  .tag.tinted { border-color: color-mix(in srgb, var(--c) 70%, transparent); background: color-mix(in srgb, var(--c) 14%, transparent);
    color: color-mix(in srgb, var(--c) 75%, var(--text)); }
</style>
