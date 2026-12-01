<script lang="ts">
  import { openExternal, ui, type CustomTab } from './api';

  // An own tab: the page embedded. Many sites forbid being embedded (the frame then stays empty or shows an
  // error, which the app cannot detect), so the page can always be opened in a window of its own instead.
  // The frame is sandboxed without top navigation: the page cannot move the app away.
  let { tab }: { tab: CustomTab } = $props();
  let key = $state(0);
  let msg = $state('');
</script>

<div class="web">
  <div class="bar">
    <b>{tab.name}</b>
    <span class="url muted" title={tab.url}>{tab.url}</span>
    <span class="grow"></span>
    <button onclick={() => key++} title="Load the page again">Reload</button>
    <button onclick={() => ui.openWindow(tab.name, tab.url).catch((e) => (msg = String(e)))} title="For pages that do not show here">Open in window</button>
    <button onclick={() => openExternal(tab.url)}>Open in browser</button>
  </div>
  {#if msg}<p class="fail small">{msg}</p>{/if}
  <p class="hint muted small">Empty below? Some sites do not allow being shown inside other apps; use "Open in window".</p>
  {#key key}
    <iframe title={tab.name} src={tab.url} sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox" referrerpolicy="no-referrer"></iframe>
  {/key}
</div>

<style>
  .web { display: flex; flex-direction: column; height: 100%; gap: 6px; }
  .bar { display: flex; align-items: center; gap: 8px; }
  .url { font: 12px var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .grow { flex: 1; }
  .hint { margin: 0; }
  .small { font-size: 12px; }
  iframe { flex: 1; width: 100%; border: 1px solid var(--line); border-radius: 8px; background: #fff; }
</style>
