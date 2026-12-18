<script lang="ts">
  import { commands as ipc } from './bindings';
  import { ask } from './ask';
  import { untrack } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { api, setup, openExternal, mybots, type Auth, type Check, type Kind, type LocalServer, type MyBot, type ProfileDetail, servers } from './api';
  import ShardColors from './ShardColors.svelte';
  import Doctor from './Doctor.svelte';

  // `select`: the profile to open (e.g. right after a server was moved in).
  // `onbots`: opens Bots → My bots.
  let { onchange, select = null, onbots }: { onchange: () => void; select?: string | null; onbots?: () => void } = $props();

  type Form = {
    name: string;
    kind: Kind;
    url: string;
    shard: string;
    branch: string;
    auth: Auth;
    username: string;
    compose_file: string;
    server: string;
    bot: string;
  };

  const DEFAULT_URL: Record<Kind, string> = { local: 'http://127.0.0.1:21025', private: 'http://', mmo: 'https://screeps.com' };
  const blank = (): Form => ({
    name: '', kind: 'local', url: DEFAULT_URL.local, shard: '', branch: 'default', auth: 'password', username: '',
    compose_file: '', server: 'default', bot: '',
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
  let bots = $state<MyBot[]>([]);
  mybots.list().then((l) => (bots = l)).catch(() => {});
  let deployLog = $state<string[]>([]);
  let busy = $state('');
  let ours = $state<LocalServer[]>([]);
  servers.list().then((l) => (ours = l)).catch(() => {});

  function pickServer(name: string) {
    form.server = name;
    const s = ours.find((o) => o.name === name);
    if (s) form.url = s.url;
  }

  const current = $derived(list.find((p) => p.name === original));

  const say = (text: string, error = false) => (msg = { text, error });

  async function reload(select?: string) {
    list = await setup.details();
    const name = select ?? original ?? list.find((p) => p.is_default)?.name ?? list[0]?.name ?? null;
    edit(list.find((p) => p.name === name) ?? null);
  }

  function edit(p: ProfileDetail | null) {
    msg = null;
    secret = '';
    deployLog = [];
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
      username: q.username ?? '', compose_file: q.compose_file ?? '', server: q.server ?? 'default', bot: q.bot ?? '',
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
    await act('respawn', () => ipc.roomAction(original!, null, { kind: 'respawn' }), 'Respawned: pick a room on the world map and place your first spawn from the room view');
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
        username: f.auth === 'password' ? f.username : null, compose_file: f.compose_file || null, server: f.kind === 'local' && !f.compose_file ? f.server : null,
        bot: f.bot || null,
      });
      await reload(f.name.trim());
      onchange();
    }, 'Saved');
  }

  async function remove() {
    if (!original || !(await ask(`Delete profile ${original} and its stored login? The server itself is not touched.`, 'Delete'))) return;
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

  // Local servers: log in with a player's username and password, or set a new password for a player.
  let loginUser = $state('');
  let reset = $state<{ open: boolean; players: string[] | null; user: string; password: string }>({ open: false, players: null, user: '', password: '' });
  const loginAs = () => act('login', async () => {
    const user = await setup.loginAs(original!, loginUser, secret);
    secret = '';
    await reload();
    onchange();
    return user;
  }, 'Logged in as');
  async function openReset() {
    reset = { open: !reset.open, players: null, user: current?.profile.username ?? '', password: '' };
    if (!reset.open) return;
    try {
      reset.players = await setup.localPlayers(original!);
      if (!reset.user && reset.players.length) reset.user = reset.players[0];
    } catch (e) {
      say(String(e), true);
      reset.open = false;
    }
  }
  const setPassword = () => act('reset', async () => {
    const user = await setup.setPassword(original!, reset.user, reset.password);
    reset = { open: false, players: null, user: '', password: '' };
    await reload();
    onchange();
    return user;
  }, 'New password set, logged in as');

  const createAccount = () => act('account', async () => {
    const user = await setup.createAccount(original!, account.username, account.password);
    account = { username: '', password: '', open: false };
    await reload();
    onchange();
    return user;
  }, 'Account created, logged in as');

  async function pick(field: 'compose_file') {
    const p = await setup.pickFile('docker-compose.yml of your server');
    if (p) form[field] = p;
  }

  /** Local: STILLSUIT logs in on its own, after a question. */
  async function autoLogin() {
    const p = current;
    if (!p) return;
    const user = p.profile.username || 'player';
    if (!(await ask(`Log ${p.name} in as "${user}" on its local server? STILLSUIT sets a random password for that player through the server's console (making the player if there is none) and keeps it in the keychain.`, 'Log in', 'Cancel'))) return;
    await act('login', async () => {
      const u = await setup.autoLogin(p.name);
      await reload();
      onchange();
      return u;
    }, 'Logged in as');
  }

  /** Uploads the chosen bot to this profile's branch, after a question that says what gets replaced. */
  async function deploy() {
    const p = current;
    const bot = bots.find((b) => b.name === form.bot);
    if (!p || !bot) return;
    const where = p.profile.kind === 'mmo' ? `the ${p.profile.url.includes('/season') ? 'seasonal server' : 'MMO'}${p.profile.shard ? ` (${p.profile.shard})` : ''}` : p.profile.url;
    const ok = await ask(
      `Upload ${bot.name}${bot.git ? ` (${bot.git.commit}${bot.git.dirty ? ' with uncommitted changes' : ''})` : ''} to ${p.name} on ${where}, branch "${p.profile.branch}"?\n\n` +
        `The code in that branch is replaced${bot.build ? `; "${bot.build}" runs first` : ''}.` +
        (p.profile.kind === 'mmo' ? ' If it is your active branch, your rooms run it from the next tick.' : ''),
      'Deploy',
      'Cancel',
    );
    if (!ok) return;
    deployLog = [];
    const un = await listen<{ profile: string; line: string }>('deploy-log', (e) => {
      if (e.payload.profile === p.name) deployLog = [...deployLog, e.payload.line];
    });
    try {
      await act('deploy', async () => {
        const r = await mybots.deploy(`mine:${bot.name}`, p.name);
        return `${r.modules.length} modules, ${Math.round(r.bytes / 1024)} KB to branch ${r.branch}`;
      }, 'Deployed');
    } finally {
      un();
    }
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

  // Only the profile asked for when opened (Settings makes a new Profiles when it changes).
  reload(untrack(() => select) ?? undefined);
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
      {#if current.profile.auth !== 'none' || current.profile.kind === 'local'}
        <section>
          <h3>Login</h3>
          <p class="small {current.has_login ? 'ok' : 'muted'}">{current.has_login ? 'A login is stored in the system keychain.' : 'Not logged in.'}</p>
          {#if current.profile.auth === 'none'}
            <p class="small muted">Log in with a player on this server (the room view, console and upload need one).</p>
            <div class="row">
              <input bind:value={loginUser} placeholder="Username" autocomplete="username" aria-label="Username" />
              <input type="password" bind:value={secret} placeholder="Password" autocomplete="current-password" aria-label="Password" />
              <button onclick={loginAs} disabled={!!busy || !loginUser.trim() || !secret}>{busy === 'login' ? 'Checking…' : 'Log in'}</button>
            </div>
          {:else}
          <div class="row">
            <input type="password" bind:value={secret} autocomplete="current-password"
              placeholder={current.profile.auth === 'token' ? 'API token' : `Password for ${current.profile.username ?? ''}`} />
            <button onclick={login} disabled={!!busy || !secret}>{busy === 'login' ? 'Checking…' : 'Log in'}</button>
            {#if current.has_login}<button onclick={() => act('logout', async () => { await setup.logout(original!); await reload(); onchange(); }, 'Logged out')}>Log out</button>{/if}
          </div>
          {/if}
          {#if current.profile.kind === 'local'}
            {#if !current.has_login}<button class="link small" onclick={autoLogin} disabled={!!busy}>Log in automatically</button> ·{/if}
            <button class="link small" onclick={openReset}>Forgot the password? Set a new one</button>
            {#if reset.open}
              {#if reset.players == null}<p class="small muted">Asking the server…</p>
              {:else if !reset.players.length}<p class="small muted">No players on this server yet; create an account below.</p>
              {:else}
                <div class="row">
                  <select bind:value={reset.user} aria-label="Player">{#each reset.players as u (u)}<option value={u}>{u}</option>{/each}</select>
                  <input type="password" bind:value={reset.password} placeholder="New password (8+ characters)" autocomplete="new-password" aria-label="New password" />
                  <button onclick={setPassword} disabled={!!busy || !reset.user || reset.password.length < 8}>{busy === 'reset' ? 'Setting…' : 'Set and log in'}</button>
                </div>
                <p class="small muted">Changes the password on this local server only (through its own CLI; it must be running). Other tools that
                  log in to it with the old password need the new one.</p>
              {/if}
            {/if}
          {/if}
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
            has a colour, shown wherever shards are told apart (sidebar, console, Empire, Market, room view, History); also in
            Settings → Appearance.</p>
          <ShardColors profile={original!} start={form.shard || null} {onchange} />
        </section>
      {/if}

      <section>
        <h3>Deploy</h3>
        <p class="small muted">Uploads one of your bots to this profile's branch ({current.profile.branch}), only when you press Deploy.
          Scenarios and benchmarks pick their bot themselves.</p>
        <div class="row">
          <select bind:value={form.bot} aria-label="Bot to deploy">
            <option value="">— pick a bot —</option>
            {#each bots as b (b.name)}<option value={b.name}>{b.name}{b.found ? '' : ' (folder missing)'}</option>{/each}
          </select>
          <button onclick={deploy} disabled={!!busy || !form.bot || !current.has_login} title={current.has_login ? '' : 'Log in first'}>
            {busy === 'deploy' ? 'Deploying…' : 'Deploy…'}</button>
          {#if form.bot !== (current.profile.bot ?? '')}<button onclick={save} disabled={!!busy}>Remember for this profile</button>{/if}
          {#if onbots}<button class="link" onclick={onbots}>{bots.length ? 'My bots' : 'Add your bot under Bots → My bots'}</button>{/if}
        </div>
        {#if deployLog.length}<pre class="log small">{deployLog.join('\n')}</pre>{/if}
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
          {#if !form.compose_file && ours.length > 1}
            <label class="radio">Server
              <select value={form.server} onchange={(e) => pickServer(e.currentTarget.value)}>
                {#each ours as o (o.name)}<option value={o.name}>{o.name} (port {o.port})</option>{/each}
              </select>
              <span class="small muted">more under Settings → Servers</span></label>
          {/if}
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
  .log { font: 11.5px/1.4 var(--mono); color: var(--muted); background: var(--panel-2); border-radius: 6px; padding: 6px; margin: 6px 0 0; white-space: pre-wrap; }
  .danger { color: #ef8a80; border-color: rgba(239, 138, 128, 0.5); }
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
