<script lang="ts">
  // The app's version; pointing at it (or focusing it) shows what is new in it. The text ships with the app.
  import changelog from '../../CHANGELOG.md?raw';
  import { releaseNotes } from './releaseNotes';

  let { version }: { version: string } = $props();
  const notes = $derived(releaseNotes(changelog, version));
</script>

{#if notes}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <span class="version has" tabindex="0" role="group" aria-label="STILLSUIT version {version}, what is new">
    v{version}
    <div class="notes">
      <h3>STILLSUIT {version} <span class="muted">{notes.date}</span></h3>
      {#each notes.lines as l}
        <p class={l.kind}>{#each l.pieces as p}{#if p.as === 'b'}<b>{p.text}</b>{:else if p.as === 'code'}<code>{p.text}</code>{:else}{p.text}{/if}{/each}</p>
      {/each}
    </div>
  </span>
{:else}
  <span class="version" title="STILLSUIT version">v{version}</span>
{/if}

<style>
  .version { font: 12px var(--mono); color: var(--muted); }
  .has { position: relative; padding: 4px 0; cursor: help; text-decoration: underline dotted; text-underline-offset: 3px; }
  .has:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: 3px; }
  /* Begins right at the version, so the pointer can go in to scroll. */
  .notes { display: none; position: absolute; z-index: 40; top: 100%; right: 0; width: min(560px, 60vw); max-height: 70vh; overflow-y: auto; padding: 12px 16px;
    background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35); font: 13px/1.45 var(--sans, system-ui, sans-serif); color: var(--text); cursor: auto; }
  .has:hover > .notes, .has:focus-visible > .notes, .has:focus-within > .notes { display: block; }
  h3 { margin: 0 0 8px; font-size: 14px; }
  h3 span { margin-left: 6px; font-weight: 400; font-size: 12px; }
  p { margin: 4px 0; overflow-wrap: anywhere; }
  .title { margin-top: 10px; font-weight: 600; color: var(--accent); }
  .item, .sub { position: relative; padding-left: 14px; }
  .sub { margin-left: 14px; }
  .item::before, .sub::before { content: '•'; position: absolute; left: 2px; color: var(--muted); }
  code { font: 12px var(--mono); }
</style>
