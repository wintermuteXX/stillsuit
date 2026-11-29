<script lang="ts">
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { ago, bench, openExternal, type BotView } from './api';

  let bots = $state<BotView[]>([]);
  let busy = $state('');
  let confirmId = $state<string | null>(null);
  let log = $state<string[]>([]);
  let msg = $state<{ text: string; error: boolean } | null>(null);

  async function load() {
    bots = await bench.bots().catch(() => []);
  }

  async function get(id: string) {
    confirmId = null;
    busy = id;
    log = [];
    msg = null;
    try {
      const i = await bench.get(id);
      msg = { text: `${id} ${i.version}: ${i.modules} modules, ${Math.round(i.bytes / 1024)} KB`, error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      busy = '';
      load();
    }
  }

  async function remove(id: string) {
    await bench.remove(id).catch((e) => (msg = { text: String(e), error: true }));
    load();
  }

  const source = (b: BotView) =>
    b.entry.source.kind === 'npm' ? `npm ${b.entry.source.package}@${b.entry.source.version}` : `git ${b.entry.source.repo.replace('https://github.com/', '')} @ ${b.version}`;

  const sub = listen<{ topic: string; line: string }>('bot-log', (e) => {
    log.push(e.payload.line);
    if (log.length > 10) log.splice(0, log.length - 10);
  });
  onDestroy(() => sub.then((u) => u()));
  load();
</script>

<div class="bots">
  <section class="intro">
    <h2>Open-source bots</h2>
    <p class="muted small">
      Fetched on request from their original source, never shipped with STILLSUIT. Bot code only ever runs inside a
      Screeps server's sandbox; bots from Git are built in a throwaway Docker container, not on this computer.
      Fetched bots can play in scenarios (<code>code = "@bot:&lt;id&gt;"</code>) and in benchmarks.
    </p>
  </section>

  {#each bots as b (b.entry.id)}
    <section class="bot">
      <div class="head">
        <div>
          <h3>{b.entry.name} <span class="muted small">by {b.entry.author}</span></h3>
          <p class="small">{b.entry.about}</p>
        </div>
        <span class="licence" class:copyleft={b.copyleft} title={b.copyleft ? 'If you change it and pass it on, you must share the source.' : ''}>{b.entry.license}</span>
      </div>
      <p class="small muted mono">{source(b)}</p>
      <div class="row">
        {#if b.installed}
          <span class="ok small">Fetched {b.installed.version} · {b.installed.modules} modules · {Math.round(b.installed.bytes / 1024)} KB · {ago(b.installed.fetched)}</span>
          <span class="grow"></span>
          <button onclick={() => (confirmId = b.entry.id)} disabled={!!busy}>Update</button>
          <button onclick={() => remove(b.entry.id)} disabled={!!busy}>Remove</button>
        {:else}
          <span class="muted small">Not fetched</span>
          <span class="grow"></span>
          <button class="primary" onclick={() => (confirmId = b.entry.id)} disabled={!!busy}>{busy === b.entry.id ? 'Fetching…' : 'Get'}</button>
        {/if}
        {#if b.entry.homepage}<button class="link" onclick={() => openExternal(b.entry.homepage)}>Source</button>{/if}
      </div>
      {#if confirmId === b.entry.id}
        <div class="confirm">
          <p class="small">
            Fetch <b>{b.entry.name}</b> ({b.entry.license}) from {b.entry.source.kind === 'npm' ? 'npm, without running its install scripts' : `GitHub and build it in a ${b.entry.source.kind === 'git' ? b.entry.source.image : ''} container (needs Docker; downloads the image and the bot's dependencies)`}?
            {#if b.copyleft}<br />{b.entry.license}: if you change this bot and pass it on, you must share your source.{/if}
          </p>
          <div class="row"><button class="primary" onclick={() => get(b.entry.id)}>Fetch</button><button onclick={() => (confirmId = null)}>Cancel</button></div>
        </div>
      {/if}
      {#if busy === b.entry.id && log.length}<pre class="log">{log.join('\n')}</pre>{/if}
    </section>
  {/each}
  {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}" role="status">{msg.text}</p>{/if}
  <p class="muted small">Add your own entries as TOML files in the config folder under <code>bots/</code> (same format as the shipped ones).</p>
</div>

<style>
  .bots { display: flex; flex-direction: column; gap: 10px; max-width: 760px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h2 { font-size: 14px; margin: 0 0 4px; }
  h3 { font-size: 14px; margin: 0; }
  .small { font-size: 12.5px; margin: 4px 0; }
  .mono, code { font-family: var(--mono); font-size: 12px; }
  .head { display: flex; justify-content: space-between; gap: 10px; align-items: flex-start; }
  .licence { font-size: 11px; border: 1px solid var(--line); border-radius: 10px; padding: 1px 8px; white-space: nowrap; }
  .licence.copyleft { border-color: var(--warn); color: var(--warn); }
  .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; margin-top: 6px; }
  .grow { flex: 1; }
  .confirm { margin-top: 8px; padding: 8px 10px; border: 1px solid var(--accent); border-radius: 6px; }
  .log { font: 11.5px/1.4 var(--mono); color: var(--muted); background: var(--panel-2); border-radius: 6px; padding: 6px; margin: 6px 0 0; white-space: pre-wrap; }
  .link { background: none; border: none; color: var(--accent); text-decoration: underline; padding: 0; }
</style>
