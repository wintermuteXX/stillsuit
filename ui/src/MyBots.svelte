<script lang="ts">
  import { ask } from './ask';
  import { listen } from '@tauri-apps/api/event';
  import { mybots, setup, type BuildResult, type MyBot } from './api';
  import { scope } from './scope.svelte';

  let list = $state<MyBot[]>([]);
  // The bot being edited: `original` null for a new one.
  let form = $state<{ original: string | null; name: string; dir: string; build: string } | null>(null);
  let busy = $state('');
  let msg = $state<{ text: string; error: boolean; bot?: string } | null>(null);
  let built = $state<{ bot: string; r: BuildResult } | null>(null);

  async function load() {
    list = await mybots.list().catch(() => []);
  }
  load();

  // ---- Deploy: uploads one of your bots to a profile's branch, only when asked ----
  // The bot whose deploy panel is open, the profile picked there and that deploy's log lines.
  let deploying = $state<{ bot: string; profile: string; log: string[] } | null>(null);

  function openDeploy(b: MyBot) {
    msg = null;
    // A profile that suggests this bot (`bot = …` in it, also `stillsuit deploy`'s default), else the sidebar's.
    const suggested = b.profiles.find((p) => scope.profiles.some((q) => q.name === p));
    deploying = { bot: b.name, profile: suggested ?? scope.profile, log: [] };
  }

  /** Uploads the bot to the picked profile's branch, after a question that says what gets replaced. */
  async function deploy(b: MyBot) {
    const d = deploying;
    const p = scope.profiles.find((x) => x.name === d?.profile);
    if (!d || !p) return;
    const where = p.kind === 'mmo' ? `the ${p.url.includes('/season') ? 'seasonal server' : 'MMO'}${p.shard ? ` (${p.shard})` : ''}` : p.url;
    const ok = await ask(
      `Upload ${b.name}${b.git ? ` (${b.git.commit}${b.git.dirty ? ' with uncommitted changes' : ''})` : ''} to ${p.name} on ${where}, branch "${p.branch}"?\n\n` +
        `The code in that branch is replaced${b.build ? `; "${b.build}" runs first` : ''}.` +
        (p.kind === 'mmo' ? ' If it is your active branch, your rooms run it from the next tick.' : ''),
      'Deploy',
      'Cancel',
    );
    if (!ok) return;
    d.log = [];
    busy = `deploy:${b.name}`;
    msg = null;
    const un = await listen<{ profile: string; line: string }>('deploy-log', (e) => {
      if (e.payload.profile === p.name && deploying) deploying.log = [...deploying.log, e.payload.line];
    });
    try {
      const r = await mybots.deploy(`mine:${b.name}`, p.name);
      msg = { text: `Deployed: ${r.modules.length} modules, ${Math.round(r.bytes / 1024)} KB to ${p.name}, branch ${r.branch}`, error: false, bot: b.name };
    } catch (e) {
      msg = { text: String(e), error: true, bot: b.name };
    } finally {
      un();
      busy = '';
    }
  }

  async function pick() {
    const p = await setup.pickFolder('Folder with your built bot code (main.js)');
    if (p && form) {
      form.dir = p;
      // A name from the folder: the one above a build folder (…/mybot/dist → mybot).
      if (!form.name) {
        const parts = p.split(/[\\/]/).filter(Boolean);
        const last = parts.at(-1) ?? '';
        const base = ['dist', 'build', 'out', 'lib', 'bundle'].includes(last) ? parts.at(-2) ?? last : last;
        form.name = base.replace(/[^A-Za-z0-9_-]/g, '-');
      }
    }
  }

  async function save() {
    if (!form) return;
    const f = form;
    busy = 'save';
    msg = null;
    try {
      await mybots.save(f.original, { name: f.name, dir: f.dir, build: f.build || null });
      form = null;
      await load();
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      busy = '';
    }
  }

  async function remove(b: MyBot) {
    const used = b.profiles.length ? `\n\nProfiles ${b.profiles.join(', ')} suggest it for deploy; they then suggest none.` : '';
    if (!(await ask(`Remove ${b.name} from your bots? Its folder ${b.dir} stays as it is.${used}`, 'Remove', 'Keep'))) return;
    await mybots.remove(b.name).catch((e) => (msg = { text: String(e), error: true }));
    load();
  }

  async function build(b: MyBot) {
    busy = b.name;
    msg = null;
    built = null;
    try {
      built = { bot: b.name, r: await mybots.build(b.name) };
    } catch (e) {
      msg = { text: String(e), error: true, bot: b.name };
    } finally {
      busy = '';
    }
  }
</script>

<section class="ghead" data-group="mine">
  <div class="head">
    <div>
      <h2>My bots</h2>
      <p class="muted small">Your own bots: the folder with the built code (<code>main.js</code> and other modules) and the command
        that builds it. Scenarios and benchmarks let you pick one; <b>Deploy to…</b> uploads one to a server.</p>
    </div>
    <button onclick={() => (form = { original: null, name: '', dir: '', build: '' })} disabled={!!form}>Add…</button>
  </div>

  {#if !list.length && !form}<p class="small muted">None yet.</p>{/if}

  {#if form}
    <div class="form">
      <label class="wide">Code folder (built code with main.js)
        <span class="row"><input bind:value={form.dir} placeholder="/path/to/bot/dist" /><button onclick={pick}>Choose…</button></span></label>
      <label>Name<input bind:value={form.name} placeholder="my-bot" /></label>
      <label>Build command (runs in the folder's git repository; optional)<input bind:value={form.build} placeholder="npm run build" /></label>
      <div class="row wide">
        <button onclick={save} disabled={!!busy || !form.name.trim() || !form.dir.trim()}>Save</button>
        <button onclick={() => { form = null; msg = null; }}>Cancel</button>
      </div>
    </div>
  {/if}
  {#if msg && !msg.bot}<p class="small fail">{msg.text}</p>{/if}
</section>
  {#each list as b (b.name)}
    <section class="member" data-group="mine">
      <div class="row">
        <strong>{b.name}</strong>
        {#if b.git}<span class="small muted mono">{b.git.commit}{b.git.dirty ? '+' : ''} {b.git.subject}</span>{/if}
        <span class="grow"></span>
        <button onclick={() => build(b)} disabled={!!busy || !b.found}>{busy === b.name ? 'Building…' : b.build ? 'Test build' : 'Check'}</button>
        <button onclick={() => (deploying?.bot === b.name ? (deploying = null) : openDeploy(b))} disabled={!!busy || !b.found}
          aria-expanded={deploying?.bot === b.name}>Deploy to…</button>
        <button onclick={() => (form = { original: b.name, name: b.name, dir: b.dir, build: b.build ?? '' })} disabled={!!form}>Edit</button>
        <button class="danger" onclick={() => remove(b)}>Remove</button>
      </div>
      <p class="small mono" class:warn={!b.found}>{b.dir}{b.found ? '' : ' (folder not found)'}{b.build ? ` · build: ${b.build}` : ''}</p>
      {#if b.profiles.length}<p class="small muted">Deploy suggestion of {b.profiles.join(', ')}</p>{/if}
      {#if deploying?.bot === b.name}
        {@const p = scope.profiles.find((x) => x.name === deploying?.profile)}
        <div class="deploy">
          <div class="row">
            <span class="small">Upload to</span>
            <select bind:value={deploying.profile} aria-label="Profile to deploy to">
              {#each scope.profiles as q (q.name)}<option value={q.name}>{q.name}{q.login ? '' : ' (no login)'}</option>{/each}
            </select>
            {#if p}<span class="small muted">{p.url.replace(/^https?:\/\//, '')} · branch {p.branch}</span>{/if}
            <span class="grow"></span>
            <button class="primary" onclick={() => deploy(b)} disabled={!!busy || !p?.login} title={p?.login ? '' : 'Log in first (Settings → Profiles)'}>
              {busy === `deploy:${b.name}` ? 'Deploying…' : 'Deploy…'}</button>
            <button onclick={() => (deploying = null)} disabled={busy === `deploy:${b.name}`}>Cancel</button>
          </div>
          <p class="small muted">Replaces the code in that branch, only when you press Deploy. Scenarios and benchmarks upload their bot themselves.</p>
          {#if deploying.log.length}<pre class="log small">{deploying.log.join('\n')}</pre>{/if}
        </div>
      {/if}
      {#if built?.bot === b.name}<p class="small ok">{built.r.modules.length} modules ({built.r.modules.join(', ')}), {Math.round(built.r.bytes / 1024)} KB</p>{/if}
      {#if msg?.bot === b.name}<p class="small fail">{msg.text}</p>{/if}
    </section>
  {/each}

<style>
  .deploy { margin-top: 8px; padding: 8px 10px; border: 1px solid var(--line); border-radius: 6px; background: var(--panel-2); }
  .deploy .log { font: 11.5px/1.4 var(--mono); color: var(--muted); background: var(--panel); border-radius: 6px; padding: 6px; margin: 6px 0 0; white-space: pre-wrap; max-height: 160px; overflow: auto; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h2 { font-size: 14px; margin: 0 0 4px; }
  .head { display: flex; justify-content: space-between; gap: 10px; align-items: flex-start; }
  .small { font-size: 12.5px; margin: 4px 0; }
  .mono, code { font-family: var(--mono); font-size: 12px; }
  .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .grow { flex: 1; }
  .form { display: grid; grid-template-columns: 1fr 1fr; gap: 6px 12px; margin-top: 8px; border-top: 1px solid var(--line); padding-top: 8px; }
  .form label { display: flex; flex-direction: column; gap: 2px; font-size: 12px; color: var(--muted); }
  .form .wide { grid-column: 1 / -1; }
  .form .row input { flex: 1; }
  .warn { color: var(--warn); }
  .fail { color: var(--fail); }
  .danger { color: #ef8a80; }
  @media (max-width: 640px) { .form { grid-template-columns: 1fr; } }
</style>
