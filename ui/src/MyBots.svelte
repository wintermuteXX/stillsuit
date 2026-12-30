<script lang="ts">
  import { ask } from './ask';
  import { listen } from '@tauri-apps/api/event';
  import { ago, mybots, setup, type BuildResult, type MyBot } from './api';
  import type { PastDeploy_Serialize as PastDeploy } from './bindings';
  import { scope } from './scope.svelte';

  let list = $state<MyBot[]>([]);
  // The bot being edited: `original` null for a new one.
  let form = $state<{ original: string | null; name: string; dir: string; build: string } | null>(null);
  let busy = $state('');
  let msg = $state<{ text: string; error: boolean; bot?: string } | null>(null);
  let built = $state<{ bot: string; r: BuildResult } | null>(null);

  async function load() {
    try {
      list = await mybots.list();
    } catch (e) {
      // E.g. a mistake in mybots.toml: say so instead of showing no bots.
      list = [];
      msg = { text: String(e), error: true };
    }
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

  // What went up to the picked profile before, whichever bot it was.
  let past = $state<PastDeploy[]>([]);
  let allPast = $state(false);
  const target = $derived(deploying?.profile);
  async function loadPast() {
    const name = target;
    const h = name ? await mybots.history(name).catch(() => []) : [];
    if (name === target) past = h;
  }
  $effect(() => {
    void target;
    past = [];
    loadPast();
  });
  const label = (d: PastDeploy) => d.record.bot ?? 'unknown code';

  /** Uploads an earlier deploy again, after the same question as Deploy. */
  async function back(b: MyBot, d: PastDeploy) {
    const p = scope.profiles.find((x) => x.name === target);
    if (!p) return;
    const ok = await ask(
      `Upload ${label(d)} again, as it went up ${ago(d.record.at)}, to ${p.name} on ${whereOf(p)}, branch "${p.branch}"?\n\n` +
        `The code in that branch is replaced. Your bot's folder stays as it is.` + liveNote(p),
      'Back to this one',
      'Cancel',
    );
    if (!ok) return;
    busy = `deploy:${b.name}`;
    msg = null;
    try {
      const r = await mybots.back(p.name, d.record.at);
      msg = { text: `Back to ${label(d)} on ${p.name}, branch ${r.branch}`, error: false, bot: b.name };
    } catch (e) {
      msg = { text: String(e), error: true, bot: b.name };
    } finally {
      busy = '';
      loadPast();
    }
  }

  type Target = (typeof scope.profiles)[number];
  const whereOf = (p: Target) => (p.kind === 'mmo' ? `the ${p.url.includes('/season') ? 'seasonal server' : 'MMO'}${p.shard ? ` (${p.shard})` : ''}` : p.url);
  const liveNote = (p: Target) => (p.kind === 'mmo' ? ' If it is your active branch, your rooms run it from the next tick.' : '');

  /** Uploads the bot to the picked profile's branch, after a question that says what gets replaced. */
  async function deploy(b: MyBot) {
    const d = deploying;
    const p = scope.profiles.find((x) => x.name === d?.profile);
    if (!d || !p) return;
    const ok = await ask(
      `Upload ${b.name}${b.git ? ` (${b.git.commit}${b.git.dirty ? ' with uncommitted changes' : ''})` : ''} to ${p.name} on ${whereOf(p)}, branch "${p.branch}"?\n\n` +
        `The code in that branch is replaced${b.build ? `; "${b.build}" runs first` : ''}.` +
        liveNote(p),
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
      loadPast();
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
          {#if past.length}
            <h3>What went up to {deploying.profile}</h3>
            <table>
              <tbody>
                {#each allPast ? past : past.slice(0, 5) as d, i (d.record.at)}
                  <tr>
                    <td class="muted nowrap" title={new Date(d.record.at * 1000).toLocaleString()}>{ago(d.record.at)}</td>
                    <td>{label(d)}{#if d.record.git}{' '}<span class="muted">{d.record.git.subject}</span>{/if}
                      {#if d.record.back_to}{' '}<span class="muted">· went back to the one of {new Date(d.record.back_to * 1000).toLocaleString()}</span>{/if}</td>
                    <td class="muted nowrap">{d.record.branch}</td>
                    <td class="nowrap">{#if i === 0}<span class="muted">newest</span>
                      {:else if d.kept}<button onclick={() => back(b, d)} disabled={!!busy || !p?.login}>Back to this one…</button>
                      {:else}<span class="muted" title="The code of the ten newest uploads is kept">code not kept</span>{/if}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
            {#if past.length > 5}<button class="more small" onclick={() => (allPast = !allPast)}>{allPast ? 'Fewer' : `All ${past.length}`}</button>{/if}
          {/if}
          {#if deploying.log.length}<pre class="log small">{deploying.log.join('\n')}</pre>{/if}
        </div>
      {/if}
      {#if built?.bot === b.name}<p class="small ok">{built.r.modules.length} modules ({built.r.modules.join(', ')}), {Math.round(built.r.bytes / 1024)} KB</p>{/if}
      {#if msg?.bot === b.name}<p class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</p>{/if}
    </section>
  {/each}

<style>
  .deploy { margin-top: 8px; padding: 8px 10px; border: 1px solid var(--line); border-radius: 6px; background: var(--panel-2); }
  .deploy h3 { font-size: 12.5px; margin: 10px 0 2px; }
  .deploy table { width: 100%; border-collapse: collapse; font-size: 12px; }
  .deploy td { padding: 3px 10px 3px 0; border-top: 1px solid var(--line); vertical-align: top; }
  .nowrap { white-space: nowrap; }
  .deploy td button { font-size: 12px; padding: 1px 8px; }
  .more { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; }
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
