<script lang="ts">
  import { api, setup, mybots, openExternal, type BuildResult, type Check, type Kind } from './api';

  let { onclose }: { onclose: () => void } = $props();

  type Step = 'kind' | 'server' | 'login' | 'code' | 'done';
  const STEPS: Step[] = ['kind', 'server', 'login', 'code', 'done'];
  const TITLES: Record<Step, string> = {
    kind: 'What do you want to connect?', server: 'Server', login: 'Login', code: 'Your code', done: 'Ready',
  };

  let step = $state<Step>('kind');
  let kind = $state<Kind>('local');
  let name = $state('local');
  let url = $state('http://127.0.0.1:21025');
  let shard = $state('');
  let ownServer = $state(false);
  let composeFile = $state('');
  let steamKey = $state('');
  let steamStored = $state(false);
  let docker = $state<Check[]>([]);
  let loginMode = $state<'existing' | 'create'>('existing');
  let username = $state('');
  let secret = $state('');
  let loggedIn = $state('');
  let codeDir = $state('');
  let buildCommand = $state('');
  let build = $state<BuildResult | null>(null);
  let busy = $state('');
  let error = $state('');
  let info = $state('');
  // The profiles this wizard made: saving one again changes it; any other name that is taken is refused.
  const made = new Set<string>();
  let checks = $state<Check[]>([]);

  const index = $derived(STEPS.indexOf(step));

  /** `season`: the official seasonal server, an MMO profile at screeps.com/season with its one shard. */
  function choose(k: Kind, season = false) {
    kind = k;
    name = season ? 'season' : k === 'local' ? 'local' : k === 'mmo' ? 'mmo' : 'private';
    url = season ? 'https://screeps.com/season' : k === 'local' ? 'http://127.0.0.1:21025' : k === 'mmo' ? 'https://screeps.com' : 'http://';
    shard = season ? 'shardSeason' : '';
    loginMode = 'existing';
    step = 'server';
    if (k === 'local') {
      setup.dockerChecks().then((c) => (docker = c)).catch(() => {});
      setup.localStatus().then((s) => (steamStored = s.steam_key)).catch(() => {});
    }
  }

  async function run<T>(label: string, fn: () => Promise<T>): Promise<T | undefined> {
    busy = label;
    error = '';
    try {
      return await fn();
    } catch (e) {
      error = String(e);
    } finally {
      busy = '';
    }
  }

  /** Saves the profile with what we know so far (the login step needs it saved). */
  async function saveProfile(auth: 'none' | 'password' | 'token') {
    await setup.save(made.has(name.trim()) ? name.trim() : null, name, {
      kind, url, shard: kind === 'mmo' ? shard : null, branch: 'default', auth,
      username: auth === 'password' ? username : null, compose_file: kind === 'local' && ownServer ? composeFile : null,
      code_dir: codeDir || null, build_command: buildCommand || null,
    });
    made.add(name.trim());
  }

  async function waitForServer(seconds: number) {
    for (let i = 0; i < seconds / 3; i++) {
      const s = await api.status(name).catch(() => null);
      if (s?.reachable) return true;
      info = `Waiting for the server… ${i * 3} s`;
      await new Promise((r) => setTimeout(r, 3000));
    }
    return false;
  }

  const serverNext = () => run('server', async () => {
    if (kind === 'local' && ownServer && !composeFile) throw new Error('choose your docker-compose.yml');
    if (kind === 'local' && !ownServer) {
      const r = await setup.localSetup(steamKey || null);
      steamKey = '';
      steamStored = r.steam_key;
      if (!r.steam_key) throw new Error('the server needs a Steam Web API key');
    }
    await saveProfile('none');
    if (kind !== 'mmo') {
      const s = await api.status(name);
      if (!s.reachable) {
        if (kind !== 'local') throw new Error(`no answer from ${url}: ${s.error ?? ''}`);
        info = 'Starting the server (the first start downloads the server, a few minutes)…';
        await api.serverUp(name);
        if (!(await waitForServer(300))) throw new Error('the server did not answer within 5 minutes; check Doctor in Settings → Diagnostics');
      }
      info = 'The server answers.';
    }
    step = 'login';
  });

  const loginNext = () => run('login', async () => {
    if (kind === 'mmo') {
      await saveProfile('token');
      loggedIn = await setup.login(name, secret);
    } else if (loginMode === 'create') {
      loggedIn = await setup.createAccount(name, username, secret);
      info = 'Account created. It has no room yet: place your spawn in the game client.';
    } else {
      await saveProfile('password');
      loggedIn = await setup.login(name, secret);
    }
    secret = '';
    step = 'code';
  });

  async function pickCode() {
    const p = await setup.pickFolder('Folder with your built bot code (main.js)');
    if (p) codeDir = p;
  }
  async function pickCompose() {
    const p = await setup.pickFile('docker-compose.yml of your server');
    if (p) composeFile = p;
  }

  const testBuild = () => run('build', async () => {
    await saveProfile(loggedIn ? (kind === 'mmo' ? 'token' : 'password') : 'none');
    const bot = (await setup.details()).find((p) => p.name === name)?.profile.bot;
    if (!bot) throw new Error('no code folder set');
    build = await mybots.build(bot);
  });

  const codeNext = () => run('code', async () => {
    if (codeDir || buildCommand) await saveProfile(loggedIn ? (kind === 'mmo' ? 'token' : 'password') : 'none');
    step = 'done';
    checks = await api.doctor(name);
  });

  const auth = $derived(kind === 'mmo' ? 'token' : 'password');
</script>

<div class="backdrop" role="dialog" aria-modal="true" aria-labelledby="wizard-title">
  <div class="card">
    <header>
      <h2 id="wizard-title">{TITLES[step]}</h2>
      <ol aria-label="Progress">
        {#each STEPS as s, i (s)}<li class:on={i <= index}></li>{/each}
      </ol>
      <button class="close" onclick={onclose} aria-label="Close the wizard">✕</button>
    </header>

    {#if step === 'kind'}
      <p class="muted">STILLSUIT keeps one profile per server. You can add more later in the Profiles tab.</p>
      <div class="choices">
        <button onclick={() => choose('local')}><b>Local test server</b><span>Runs on this computer in Docker. For testing code and scenarios.</span></button>
        <button onclick={() => choose('private')}><b>Other private server</b><span>A server someone else runs, e.g. a community server.</span></button>
        <button onclick={() => choose('mmo')}><b>Official MMO</b><span>screeps.com, with an API token.</span></button>
        <button onclick={() => choose('mmo', true)}><b>Seasonal server</b><span>screeps.com/season, the current season: your screeps.com account, with an API token.</span></button>
      </div>
    {:else if step === 'server'}
      <div class="grid">
        <label>Profile name <input bind:value={name} /></label>
        {#if kind !== 'local'}<label class="wide">Server URL <input bind:value={url} /></label>{/if}
        {#if kind === 'mmo'}<label>Start shard <input bind:value={shard} placeholder="most rooms (found on its own)" /></label>{/if}
      </div>
      {#if kind === 'local'}
        <ul class="checks">
          {#each docker as c (c.id)}<li class={c.level}>{c.name}: {c.detail}{#if c.fix && c.level !== 'ok'}<div class="fix">→ {c.fix}</div>{/if}</li>{/each}
        </ul>
        <label class="radio"><input type="radio" bind:group={ownServer} value={false} /> STILLSUIT sets up and runs the server</label>
        <label class="radio"><input type="radio" bind:group={ownServer} value={true} /> I already have a server (docker-compose.yml)</label>
        {#if ownServer}
          <div class="row"><input bind:value={composeFile} placeholder="/path/to/docker-compose.yml" /><button onclick={pickCompose}>Choose…</button></div>
        {:else}
          <p class="small">The server needs a Steam Web API key (free, for your Steam account).
            <button class="link" onclick={() => openExternal('https://steamcommunity.com/dev/apikey')}>Get one</button></p>
          {#if steamStored}<p class="small ok">A key is already stored in the keychain.</p>{/if}
          <input type="password" bind:value={steamKey} placeholder={steamStored ? 'Leave empty to keep the stored key' : 'Steam Web API key (32 characters)'} autocomplete="off" />
        {/if}
      {/if}
      <footer>
        <button onclick={() => (step = 'kind')}>Back</button>
        <button class="primary" onclick={serverNext} disabled={!!busy || !name.trim()}>{busy ? 'Working…' : 'Next'}</button>
      </footer>
    {:else if step === 'login'}
      {#if kind === 'mmo'}
        <p class="small">Create an API token on screeps.com (Account → Auth tokens, full access) and paste it here. It is stored in the system keychain.
          <button class="link" onclick={() => openExternal('https://screeps.com/a/#!/account/auth-tokens')}>Open the page</button></p>
        <input type="password" bind:value={secret} placeholder="API token" autocomplete="off" />
      {:else}
        <label class="radio"><input type="radio" bind:group={loginMode} value="existing" /> I have an account on this server</label>
        <label class="radio"><input type="radio" bind:group={loginMode} value="create" /> Create a new account</label>
        <div class="row">
          <input bind:value={username} placeholder="Username" autocomplete="username" />
          <input type="password" bind:value={secret} placeholder={loginMode === 'create' ? 'New password (8+ characters)' : 'Password'}
            autocomplete={loginMode === 'create' ? 'new-password' : 'current-password'} />
        </div>
      {/if}
      <footer>
        <button onclick={() => (step = 'code')}>Skip (read-only)</button>
        <button class="primary" onclick={loginNext} disabled={!!busy || !secret || (kind !== 'mmo' && !username)}>{busy ? 'Checking…' : 'Log in'}</button>
      </footer>
    {:else if step === 'code'}
      {#if loggedIn}<p class="small ok">Logged in as {loggedIn}.</p>{/if}
      <p class="small muted">Where is your bot's code? Point to the built folder with <code>main.js</code>; it becomes one of your bots (Bots → My bots), which scenarios and benchmarks can pick. A build command runs first. You can skip this.</p>
      <div class="row"><input bind:value={codeDir} placeholder="/path/to/bot/dist" /><button onclick={pickCode}>Choose…</button></div>
      <input bind:value={buildCommand} placeholder="Build command, e.g. npm run build (optional)" />
      {#if codeDir}<div class="row"><button onclick={testBuild} disabled={!!busy}>{busy === 'build' ? 'Building…' : 'Test build'}</button></div>{/if}
      {#if build}<p class="small ok">{build.modules.length} modules, {Math.round(build.bytes / 1024)} KB{build.git ? ` · ${build.git.commit}` : ''}</p>{/if}
      <footer>
        <button onclick={() => (step = 'login')}>Back</button>
        <button class="primary" onclick={codeNext} disabled={!!busy}>{codeDir ? 'Next' : 'Skip'}</button>
      </footer>
    {:else}
      <p>Profile <b>{name}</b> is set up{auth === 'token' && loggedIn ? ' with a token' : loggedIn ? ` as ${loggedIn}` : ''}.</p>
      <ul class="checks">
        {#each checks.filter((c) => c.level !== 'skip') as c (c.id)}<li class={c.level}>{c.name}: {c.detail}{#if c.fix && c.level !== 'ok'}<div class="fix">→ {c.fix}</div>{/if}</li>{/each}
      </ul>
      {#if busy}<p class="muted small">Checking…</p>{/if}
      <footer><span></span><button class="primary" onclick={onclose}>Open STILLSUIT</button></footer>
    {/if}

    {#if info && step !== 'done'}<p class="small muted">{info}</p>{/if}
    {#if error}<p class="small fail" role="alert">{error}</p>{/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.55); display: grid; place-items: center; z-index: 10; padding: 16px; }
  .card { width: min(620px, 100%); max-height: calc(100vh - 32px); overflow: auto; background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 16px 18px; display: flex; flex-direction: column; gap: 10px; }
  header { display: flex; align-items: center; gap: 12px; }
  h2 { font-size: 16px; margin: 0; flex: 1; }
  ol { display: flex; gap: 4px; list-style: none; margin: 0; padding: 0; }
  ol li { width: 18px; height: 4px; border-radius: 2px; background: var(--line); }
  ol li.on { background: var(--accent); }
  .close { background: none; border: none; font-size: 16px; }
  .choices { display: grid; gap: 8px; }
  .choices button { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; text-align: left; padding: 10px 12px; }
  .choices span { color: var(--muted); font-size: 12.5px; }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px 12px; }
  .wide { grid-column: 1 / -1; }
  label { display: flex; flex-direction: column; gap: 3px; font-size: 12.5px; color: var(--muted); }
  .radio { flex-direction: row; align-items: center; gap: 6px; color: var(--text); }
  .row { display: flex; gap: 8px; }
  .row input { flex: 1; }
  input:not([type='radio']) { width: 100%; }
  footer { display: flex; justify-content: space-between; margin-top: 6px; }
  .small { font-size: 12.5px; margin: 0; }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; text-decoration: underline; }
  .checks { list-style: none; padding: 0; margin: 0; font-size: 12.5px; display: grid; gap: 2px; }
  .checks li.ok { color: var(--ok); }
  .checks li.fail { color: var(--fail); }
  .checks li.warn { color: var(--warn); }
  .fix { font-family: var(--mono); font-size: 12px; color: var(--warn); }
  code { font-family: var(--mono); }
</style>
