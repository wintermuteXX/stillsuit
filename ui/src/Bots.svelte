<script lang="ts">
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { ago, bench, openExternal, setup, type BotEntry, type BotView } from './api';
  import MyBots from './MyBots.svelte';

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

  async function forget(id: string) {
    confirmForget = null;
    await bench.forget(id).catch((e) => (msg = { text: String(e), error: true }));
    load();
  }

  function source(b: BotView): string {
    const s = b.entry.source;
    switch (s.kind) {
      case 'npm': return `npm ${s.package}@${s.version}`;
      case 'git': return `git ${s.repo.replace('https://github.com/', '')} @ ${b.version}${s.build ? ' (built)' : ''}`;
      case 'archive': return `archive ${s.url}`;
      case 'local': return `folder ${s.path}${s.modules === '.' ? '' : '/' + s.modules}`;
    }
  }

  function from(b: BotView): string {
    const s = b.entry.source;
    if (s.kind === 'npm') return 'the npm registry (checked against its SHA-512, no install scripts run)';
    if (s.kind === 'archive') return 'its web address (checked against the SHA-256 taken when it was added)';
    if (s.kind === 'local') return 'its folder on this computer (a snapshot; get it again after changes)';
    return s.build
      ? `GitHub and build it in a throwaway ${s.image} container (needs Docker; downloads the image and the bot's dependencies)`
      : 'GitHub, as it is in the repository (no build)';
  }

  // ---- adding a bot ----
  let adding = $state(false);
  let input = $state('');
  let detecting = $state(false);
  let draft = $state<BotEntry | null>(null);
  let addError = $state('');
  let confirmForget = $state<string | null>(null);

  async function pick() {
    const p = await setup.pickFolder('Folder with the bot (main.js in it, dist or src)').catch(() => null);
    if (p) {
      input = p;
      detect();
    }
  }

  async function detect() {
    if (!input.trim()) return;
    detecting = true;
    addError = '';
    draft = null;
    try {
      draft = await bench.detect(input.trim());
    } catch (e) {
      addError = String(e);
    } finally {
      detecting = false;
    }
  }

  async function save() {
    if (!draft) return;
    addError = '';
    try {
      const file = await bench.save($state.snapshot(draft));
      msg = { text: `Added ${draft.name}. Saved as ${file}.`, error: false };
      draft = null;
      input = '';
      adding = false;
      load();
    } catch (e) {
      addError = String(e);
    }
  }

  const sub = listen<{ topic: string; line: string }>('bot-log', (e) => {
    log.push(e.payload.line);
    if (log.length > 10) log.splice(0, log.length - 10);
  });
  onDestroy(() => sub.then((u) => u()));
  load();
</script>

<div class="bots">
  <MyBots />
  <section class="intro ghead" data-group="open">
    <div class="head">
      <div>
        <h2>Open-source bots</h2>
        <p class="muted small">
          Fetched on request from their original source, never shipped with STILLSUIT. Bot code only ever runs inside a
          Screeps server's sandbox; bots from Git are built in a throwaway Docker container, not on this computer.
          Fetched bots can play in scenarios (as the bot of a run, or <code>code = "@bot:&lt;id&gt;"</code>) and in benchmarks.
        </p>
      </div>
      <button onclick={() => (adding = true)} disabled={adding} title="Add a bot from a folder on this computer or a web address">Add…</button>
    </div>
    {#if adding}
      <div class="adding">
      <p class="small muted">
        A folder with the bot's <code>main.js</code> (in it, in <code>dist</code> or in <code>src</code>), an npm package page
        (<code>https://www.npmjs.com/package/…</code> or <code>npm:&lt;name&gt;</code>), a GitHub repository (optionally
        <code>/tree/&lt;branch&gt;</code>) or a <code>.tar.gz</code> link. Nothing runs yet; STILLSUIT only looks at it.
      </p>
      <div class="row">
        <input class="grow" bind:value={input} placeholder="/home/me/my-bot  or  https://github.com/owner/repo" aria-label="Folder or web address"
          onkeydown={(e) => e.key === 'Enter' && detect()} />
        <button onclick={pick}>Choose folder…</button>
        <button class="primary" onclick={detect} disabled={detecting || !input.trim()}>{detecting ? 'Looking…' : 'Look up'}</button>
      </div>
      {#if draft}
        <div class="form">
          <label>Id <input bind:value={draft.id} /></label>
          <label>Name <input bind:value={draft.name} /></label>
          <label>Author <input bind:value={draft.author} /></label>
          <label>Licence <input bind:value={draft.license} /></label>
          <label class="wide">About <input bind:value={draft.about} /></label>
          <label>Modules folder <input bind:value={draft.source.modules} /></label>
          {#if draft.source.kind === 'git'}
            <label>Commit <input value={draft.source.commit.slice(0, 12)} readonly /></label>
            <label>Build image <input value={draft.source.image ?? ''} oninput={(e) => draft && draft.source.kind === 'git' && (draft.source.image = e.currentTarget.value || undefined)} placeholder="none: no build" /></label>
            <label class="wide">Build command <input value={draft.source.build ?? ''} oninput={(e) => draft && draft.source.kind === 'git' && (draft.source.build = e.currentTarget.value || undefined)} placeholder="none: the repository has the modules" /></label>
          {:else if draft.source.kind === 'npm'}
            <label>Version <input bind:value={draft.source.version} /></label>
          {/if}
        </div>
        <p class="small muted mono">{draft.source.kind === 'local' ? draft.source.path : draft.source.kind === 'npm' ? `npm ${draft.source.package}` : draft.source.kind === 'git' ? draft.source.repo : draft.source.url}</p>
        {#if draft.license === 'unknown'}<p class="small warn">No licence found. Check that you may use this code before adding it.</p>{/if}
        {#if draft.source.kind === 'git' && draft.source.build}<p class="small muted">This bot is built with Docker when you fetch it. The build command was guessed from its package.json; check it.</p>{/if}
      {/if}
      {#if addError}<p class="small fail">{addError}</p>{/if}
      <div class="row">
        {#if draft}<button class="primary" onclick={save}>Add to the list</button>{/if}
        <button onclick={() => { adding = false; draft = null; addError = ''; }}>Cancel</button>
      </div>
      <p class="muted small">Entries you add are TOML files in the config folder under <code>bots/</code>, in the same format as the shipped ones; you can edit them there.</p>
      </div>
    {/if}
  </section>

  {#each bots as b (b.entry.id)}
    <section class="bot member" data-group="open">
      <div class="head">
        <div>
          <h3>{b.entry.name}{#if b.entry.author}{' '}<span class="muted small">by {b.entry.author}</span>{/if}</h3>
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
          <button onclick={() => remove(b.entry.id)} disabled={!!busy} title="Delete the fetched code">Remove</button>
        {:else}
          <span class="muted small">Not fetched</span>
          <span class="grow"></span>
          <button class="primary" onclick={() => (confirmId = b.entry.id)} disabled={!!busy}>{busy === b.entry.id ? 'Fetching…' : 'Get'}</button>
        {/if}
        {#if b.entry.homepage}<button class="link" onclick={() => openExternal(b.entry.homepage)}>Source</button>{/if}
        {#if b.user}<button class="link" onclick={() => (confirmForget = b.entry.id)} disabled={!!busy}>Remove from list</button>{/if}
      </div>
      {#if confirmForget === b.entry.id}
        <div class="confirm">
          <p class="small">Remove <b>{b.entry.name}</b> from the list? Its entry file and fetched code are deleted; your own folder is not touched.</p>
          <div class="row"><button class="primary" onclick={() => forget(b.entry.id)}>Remove</button><button onclick={() => (confirmForget = null)}>Cancel</button></div>
        </div>
      {/if}
      {#if confirmId === b.entry.id}
        <div class="confirm">
          <p class="small">
            Fetch <b>{b.entry.name}</b> ({b.entry.license}) from {from(b)}?
            {#if b.copyleft}<br />{b.entry.license}: if you change this bot and pass it on, you must share your source.{/if}
          </p>
          <div class="row"><button class="primary" onclick={() => get(b.entry.id)}>Fetch</button><button onclick={() => (confirmId = null)}>Cancel</button></div>
        </div>
      {/if}
      {#if busy === b.entry.id && log.length}<pre class="log">{log.join('\n')}</pre>{/if}
    </section>
  {/each}
  {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}" role="status">{msg.text}</p>{/if}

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
  .adding { border-top: 1px solid var(--line); margin-top: 8px; padding-top: 4px; }
  .adding input.grow { min-width: 240px; }
  .form { display: grid; grid-template-columns: 1fr 1fr; gap: 6px 12px; margin-top: 8px; }
  .form label { display: flex; flex-direction: column; gap: 2px; font-size: 12px; color: var(--muted); }
  .form .wide { grid-column: 1 / -1; }
  .warn { color: var(--warn); }
  @media (max-width: 640px) { .form { grid-template-columns: 1fr; } }
  .link { background: none; border: none; color: var(--accent); text-decoration: underline; padding: 0; }
</style>
