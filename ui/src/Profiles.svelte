<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { api, setup, openExternal, type Auth, type BuildResult, type Check, type Kind, type ProfileDetail, type ShardUse } from './api';
  import Doctor from './Doctor.svelte';

  let { onchange }: { onchange: () => void } = $props();

  type Form = {
    name: string;
    kind: Kind;
    url: string;
    shard: string;
    branch: string;
    auth: Auth;
    username: string;
    compose_file: string;
    code_dir: string;
    build_command: string;
  };

  const DEFAULT_URL: Record<Kind, string> = { local: 'http://127.0.0.1:21025', private: 'http://', mmo: 'https://screeps.com' };
  const blank = (): Form => ({
    name: '', kind: 'local', url: DEFAULT_URL.local, shard: '', branch: 'default', auth: 'password', username: '',
    compose_file: '', code_dir: '', build_command: '',
  });

  let list = $state<ProfileDetail[]>([]);
  let original = $state<string | null>(null);
  let form = $state<Form>(blank());
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let secret = $state('');
  let account = $state({ username: '', password: '', open: false });
  let steamKey = $state('');
  let steamStored = $state(false);
  let docker = $state<Check[]>([]);
  let build = $state<BuildResult | null>(null);
  let busy = $state('');

  const current = $derived(list.find((p) => p.name === original));

  // MMO: the shards found for this profile, with their colours (shown wherever shards are told apart).
  const PALETTE = ['#f0b43c', '#5aa9e6', '#b18cf0', '#3fc1b0', '#f07aa8', '#a7b4c2'];
  let shards = $state<ShardUse[] | null>(null);
  let shardsError = $state('');
  async function loadShards() {
    const name = original;
    shards = null;
    shardsError = '';
    if (!name || current?.profile.kind !== 'mmo' || !current.has_login) return;
    try {
      const v = await api.shards(name);
      if (name === original) shards = v.shards;
    } catch (e) {
      shardsError = String(e);
    }
  }
  $effect(() => {
    original;
    current?.has_login;
    loadShards();
  });
  async function setColor(shard: string, color: string | null) {
    try {
      await api.shardColor(original!, shard, color);
      await loadShards();
      onchange();
    } catch (e) {
      say(String(e), true);
    }
  }
  const say = (text: string, error = false) => (msg = { text, error });

  async function reload(select?: string) {
    list = await setup.details();
    const name = select ?? original ?? list.find((p) => p.is_default)?.name ?? list[0]?.name ?? null;
    edit(list.find((p) => p.name === name) ?? null);
  }

  function edit(p: ProfileDetail | null) {
    msg = null;
    secret = '';
    build = null;
    account = { username: '', password: '', open: false };
    if (!p) {
      original = null;
      form = blank();
      return;
    }
    original = p.name;
    const q = p.profile;
    form = {
      name: p.name, kind: q.kind, url: q.url, shard: q.shard ?? '', branch: q.branch, auth: q.auth,
      username: q.username ?? '', compose_file: q.compose_file ?? '', code_dir: q.code_dir ?? '', build_command: q.build_command ?? '',
    };
  }

  function setKind(k: Kind) {
    if (form.url === DEFAULT_URL[form.kind] || !form.url) form.url = DEFAULT_URL[k];
    form.kind = k;
    if (k === 'mmo') {
      form.auth = 'token';
    }
  }

  // Respawn: everything of the player goes (rooms, creeps, structures, on every shard); typed to confirm.
  let respawn = $state<string | null>(null);
  async function doRespawn() {
    if (respawn?.trim().toUpperCase() !== 'RESPAWN') return;
    await act('respawn', () => invoke('room_action', { name: original!, shard: null, action: { kind: 'respawn' } }), 'Respawned: pick a room on the world map and place your first spawn from the room view');
    respawn = null;
  }

  async function act(label: string, fn: () => Promise<unknown>, ok?: string) {
    busy = label;
    try {
      const r = await fn();
      if (ok) say(typeof r === 'string' && r ? `${ok}: ${r}` : ok);
      return r;
    } catch (e) {
      say(String(e), true);
    } finally {
      busy = '';
    }
  }

  async function save() {
    const f = form;
    await act('save', async () => {
      await setup.save(original, f.name, {
        kind: f.kind, url: f.url, shard: f.kind === 'mmo' ? f.shard : null, branch: f.branch, auth: f.auth,
        username: f.auth === 'password' ? f.username : null, compose_file: f.compose_file || null,
        code_dir: f.code_dir || null, build_command: f.build_command || null,
      });
      await reload(f.name.trim());
      onchange();
    }, 'Saved');
  }

  async function remove() {
    if (!original || !confirm(`Delete profile ${original} and its stored login? The server itself is not touched.`)) return;
    await act('delete', async () => {
      await setup.remove(original!);
      original = null;
      await reload();
      onchange();
    }, 'Deleted');
  }

  const login = () => act('login', async () => {
    const user = await setup.login(original!, secret);
    secret = '';
    await reload();
    onchange();
    return user;
  }, 'Logged in as');

  const createAccount = () => act('account', async () => {
    const user = await setup.createAccount(original!, account.username, account.password);
    account = { username: '', password: '', open: false };
    await reload();
    onchange();
    return user;
  }, 'Account created, logged in as');

  async function pick(field: 'code_dir' | 'compose_file') {
    const p = field === 'code_dir' ? await setup.pickFolder('Folder with your built bot code (main.js)') : await setup.pickFile('docker-compose.yml of your server');
    if (p) form[field] = p;
  }

  const writeServer = () => act('server-files', async () => {
    const r = await setup.localSetup(steamKey || null);
    steamKey = '';
    steamStored = r.steam_key;
    return r.written.length ? `wrote ${r.written.length} files to ${r.dir}` : `files already in ${r.dir}`;
  }, 'Server files');

  $effect(() => {
    if (form.kind === 'local') {
      setup.localStatus().then((s) => (steamStored = s.steam_key)).catch(() => {});
      setup.dockerChecks().then((c) => (docker = c)).catch(() => {});
    }
  });

  reload();
</script>

<div class="layout">
  <aside>
    <div class="head">
      <h2>Profiles</h2>
      <button onclick={() => edit(null)}>New</button>
    </div>
    <ul>
      {#each list as p (p.name)}
        <li>
          <button class="item" class:sel={p.name === original} onclick={() => edit(p)}>
            <span><b>{p.name}</b>{p.is_default ? ' ★' : ''}</span>
            <span class="muted small">{p.profile.kind} · {p.profile.url}{p.profile.shard ? ` ${p.profile.shard}` : ''}</span>
            <span class="small {p.has_login ? 'ok' : 'muted'}">{p.profile.auth === 'none' ? 'no login' : p.has_login ? `logged in${p.profile.username ? ` as ${p.profile.username}` : ''}` : 'not logged in'}</span>
          </button>
        </li>
      {:else}
        <li class="muted small">No profiles yet.</li>
      {/each}
    </ul>
  </aside>

  <div class="editor">
    <section>
      <h3>{original ? `Profile ${original}` : 'New profile'}</h3>
      <div class="grid">
        <label>Name <input bind:value={form.name} placeholder="local" /></label>
        <label>Kind
          <select value={form.kind} onchange={(e) => setKind((e.target as HTMLSelectElement).value as Kind)}>
            <option value="local">Local test server (Docker)</option>
            <option value="private">Other private server</option>
            <option value="mmo">Official MMO</option>
          </select>
        </label>
        <label class="wide">Server URL <input bind:value={form.url} /></label>
        {#if form.kind === 'mmo'}<label title="Where the room view, Memory and the console start. Empty: the shard with the most rooms.">Start shard <input bind:value={form.shard} placeholder="most rooms" /></label>{/if}
        <label>Code branch <input bind:value={form.branch} /></label>
        <label>Login
          <select bind:value={form.auth}>
            <option value="password">Username and password</option>
            <option value="token">API token</option>
            <option value="none">None (read-only on private servers)</option>
          </select>
        </label>
        {#if form.auth === 'password'}<label>Username <input bind:value={form.username} autocomplete="username" /></label>{/if}
      </div>
      <div class="row">
        <button class="primary" onclick={save} disabled={!!busy || !form.name.trim()}>{original ? 'Save' : 'Create'}</button>
        {#if current && !current.is_default}<button onclick={() => act('default', async () => { await setup.makeDefault(original!); await reload(); onchange(); }, 'Default profile')}>Make default</button>{/if}
        {#if original}<button class="danger" onclick={remove}>Delete</button>{/if}
      </div>
      {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</p>{/if}
    </section>

    {#if current}
      {#if current.profile.auth !== 'none'}
        <section>
          <h3>Login</h3>
          <p class="small {current.has_login ? 'ok' : 'muted'}">{current.has_login ? 'A login is stored in the system keychain.' : 'Not logged in.'}</p>
          <div class="row">
            <input type="password" bind:value={secret} autocomplete="current-password"
              placeholder={current.profile.auth === 'token' ? 'API token' : `Password for ${current.profile.username ?? ''}`} />
            <button onclick={login} disabled={!!busy || !secret}>{busy === 'login' ? 'Checking…' : 'Log in'}</button>
            {#if current.has_login}<button onclick={() => act('logout', async () => { await setup.logout(original!); await reload(); onchange(); }, 'Logged out')}>Log out</button>{/if}
          </div>
          {#if current.profile.kind === 'mmo'}
            <p class="small muted">Create a token on screeps.com under Account → Auth tokens (full access, needed for the console).
              <button class="link" onclick={() => openExternal('https://screeps.com/a/#!/account/auth-tokens')}>Open the page</button></p>
          {:else}
            <button class="link small" onclick={() => (account.open = !account.open)}>No account on this server yet? Create one</button>
            {#if account.open}
              <div class="row">
                <input bind:value={account.username} placeholder="Username" autocomplete="off" />
                <input type="password" bind:value={account.password} placeholder="Password (8+ characters)" autocomplete="new-password" />
                <button onclick={createAccount} disabled={!!busy || !account.username || account.password.length < 8}>Create</button>
              </div>
              <p class="small muted">Works on servers with screepsmod-auth. The account starts without a room; place your spawn in the game client.</p>
            {/if}
          {/if}
        </section>
      {/if}

      {#if current.profile.kind === 'mmo' && current.has_login}
        <section>
          <h3>Shards</h3>
          <p class="small muted">Found on their own: a shard is in use when you own or reserve rooms there or gave it CPU. Each shard in use
            has a colour, shown wherever shards are told apart (sidebar, console, Empire, Market, room view, History).</p>
          {#if shardsError}<p class="small fail">{shardsError}</p>{/if}
          {#if shards}
            <table class="shards">
              <thead><tr><th>Shard</th><th class="num">Rooms</th><th class="num">CPU</th><th>Colour</th></tr></thead>
              <tbody>
                {#each shards as sh (sh.name)}
                  <tr class:unused={!sh.in_use}>
                    <td>{sh.name}{sh.name === (form.shard || null) ? ' · start' : ''}</td>
                    <td class="num">{sh.rooms}{sh.reserved ? ` + ${sh.reserved} reserved` : ''}</td>
                    <td class="num">{sh.cpu ?? '—'}</td>
                    <td>
                      {#if sh.in_use}
                        <span class="swatches">
                          {#each PALETTE as c (c)}
                            <button class="swatch" class:on={sh.color.toLowerCase() === c} style:background={c} aria-label="Colour {c} for {sh.name}" aria-pressed={sh.color.toLowerCase() === c} onclick={() => setColor(sh.name, c)}></button>
                          {/each}
                          <input type="color" value={sh.color} aria-label="Own colour for {sh.name}" onchange={(e) => setColor(sh.name, (e.target as HTMLInputElement).value)} />
                        </span>
                      {:else}<span class="muted small">not in use</span>{/if}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
            <button class="small" onclick={loadShards}>Check again</button>
          {:else if !shardsError}<p class="small muted">Asking the server…</p>{/if}
        </section>
      {/if}

      <section>
        <h3>Your code (for scenarios and benchmarks)</h3>
        <div class="grid">
          <label class="wide">Code folder (built code with main.js)
            <span class="row"><input bind:value={form.code_dir} placeholder="/path/to/bot/dist" /><button onclick={() => pick('code_dir')}>Choose…</button></span>
          </label>
          <label class="wide">Build command (runs in the folder's git repository; optional)
            <input bind:value={form.build_command} placeholder="npm run build" /></label>
        </div>
        <div class="row">
          <button onclick={save} disabled={!!busy}>Save</button>
          <button onclick={() => act('build', async () => (build = await setup.buildTest(original!)))} disabled={!!busy || !current.profile.code_dir}>
            {busy === 'build' ? 'Building…' : 'Test build'}</button>
        </div>
        {#if build}<p class="small ok">{build.modules.length} modules ({build.modules.join(', ')}), {Math.round(build.bytes / 1024)} KB{build.git ? ` · ${build.git.commit}${build.git.dirty ? '+' : ''} ${build.git.subject}` : ''}</p>{/if}
      </section>

      {#if current.profile.kind === 'local'}
        <section>
          <h3>Local server</h3>
          <ul class="checks small">
            {#each docker as c (c.id)}<li class={c.level}>{c.name}: {c.detail}{#if c.fix && c.level !== 'ok'}<div class="fix">→ {c.fix}</div>{/if}</li>{/each}
          </ul>
          <label class="radio"><input type="radio" checked={!form.compose_file} onchange={() => (form.compose_file = '')} /> STILLSUIT runs the server (files in its data folder)</label>
          <label class="radio"><input type="radio" checked={!!form.compose_file} onchange={() => pick('compose_file')} /> Use my own docker-compose.yml</label>
          {#if form.compose_file}<p class="small mono">{form.compose_file} <button class="link" onclick={() => pick('compose_file')}>change</button></p>{/if}
          {#if !form.compose_file}
            <p class="small {steamStored ? 'ok' : 'muted'}">Steam Web API key: {steamStored ? 'stored in the keychain' : 'not set (the server needs it)'}
              <button class="link" onclick={() => openExternal('https://steamcommunity.com/dev/apikey')}>get one</button></p>
            <div class="row">
              <input type="password" bind:value={steamKey} placeholder="Steam Web API key (32 characters)" autocomplete="off" />
              <button onclick={writeServer} disabled={!!busy}>Write server files{steamKey ? ' and store key' : ''}</button>
            </div>
          {/if}
          <div class="row">
            <button onclick={save} disabled={!!busy}>Save</button>
            <button onclick={() => act('up', () => api.serverUp(original!), 'Server')} disabled={!!busy}>Start server</button>
            <button onclick={() => act('down', () => api.serverDown(original!), 'Server')} disabled={!!busy}>Stop server</button>
          </div>
        </section>
      {/if}

      {#if current.has_login}
        <section>
          <h3>Start over</h3>
          <p class="small muted">Respawning removes all your rooms, creeps and structures{current.profile.kind === 'mmo' ? ' on every shard' : ''}; your code,
            memory and credits stay. Afterwards you place a new first spawn from the room view (click a free spot in a room nobody owns).</p>
          {#if respawn === null}
            <button class="danger" onclick={() => (respawn = '')} disabled={!!busy}>Respawn…</button>
          {:else}
            <div class="row">
              <input bind:value={respawn} placeholder="Type RESPAWN" aria-label="Type RESPAWN to confirm" autocomplete="off" />
              <button class="danger" onclick={doRespawn} disabled={!!busy || respawn.trim().toUpperCase() !== 'RESPAWN'}>{busy === 'respawn' ? 'Respawning…' : 'Respawn now'}</button>
              <button onclick={() => (respawn = null)}>Cancel</button>
            </div>
          {/if}
        </section>
      {/if}

      <Doctor profile={current.name} />
    {/if}
  </div>
</div>

<style>
  .danger { color: #ef8a80; border-color: rgba(239, 138, 128, 0.5); }
  .shards { border-collapse: collapse; font-size: 13px; margin-bottom: 8px; }
  .shards th, .shards td { padding: 4px 10px 4px 0; text-align: left; }
  .shards th { font-weight: 500; color: var(--muted); font-size: 12px; }
  .shards .num { text-align: right; }
  .shards tr.unused { color: var(--muted); }
  .swatches { display: inline-flex; align-items: center; gap: 4px; }
  .swatch { width: 20px; height: 20px; padding: 0; border-radius: 5px; border: 2px solid transparent; }
  .swatch.on { border-color: var(--text); }
  .swatches input[type='color'] { width: 28px; height: 22px; padding: 0; border: none; background: none; }
  .layout { display: grid; grid-template-columns: 260px minmax(0, 720px); gap: 16px; align-items: start; }
  aside, section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  :global(.editor > section), .editor :global(> section) { margin-bottom: 12px; }
  .editor { display: flex; flex-direction: column; gap: 12px; }
  .head { display: flex; align-items: center; justify-content: space-between; }
  h2 { font-size: 14px; margin: 0; }
  h3 { font-size: 13.5px; margin: 0 0 8px; }
  ul { list-style: none; margin: 8px 0 0; padding: 0; display: grid; gap: 4px; }
  .item { display: flex; flex-direction: column; align-items: flex-start; width: 100%; text-align: left; gap: 1px; }
  .item.sel { border-color: var(--accent); }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px 12px; }
  .wide { grid-column: 1 / -1; }
  label { display: flex; flex-direction: column; gap: 3px; font-size: 12.5px; color: var(--muted); }
  label input, label select { color: var(--text); }
  .radio { flex-direction: row; align-items: center; gap: 6px; color: var(--text); margin: 4px 0; }
  .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; margin-top: 8px; }
  .row input { flex: 1; min-width: 180px; }
  .small { font-size: 12.5px; margin: 4px 0; }
  .mono { font-family: var(--mono); word-break: break-all; }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; text-decoration: underline; }
  .danger { border-color: var(--fail); color: var(--fail); }
  .checks li.ok { color: var(--ok); }
  .checks li.fail { color: var(--fail); }
  .checks li.warn { color: var(--warn); }
  .fix { font-family: var(--mono); font-size: 12px; color: var(--warn); }
  @media (max-width: 900px) { .layout { grid-template-columns: 1fr; } }
</style>
