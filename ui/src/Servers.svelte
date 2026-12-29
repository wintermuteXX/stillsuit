<script lang="ts">
  // Settings → Servers: the local servers STILLSUIT runs, new ones, and taking in an existing one.
  import { ask } from './ask';
  import { onDestroy, tick } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { api, openExternal, servers, setup, type ExistingServer, type LocalServer, type ModChoice, type TakenOverServer } from './api';

  let { onprofiles, onopenprofile }: { onprofiles: () => void; onopenprofile: (name: string) => void } = $props();

  let list = $state<LocalServer[] | null>(null);
  let taken = $state<TakenOverServer[]>([]);
  let busy = $state('');
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let steamStored = $state<boolean | null>(null);
  let log = $state<string[]>([]);

  // While a server starts (the first start installs for minutes), the list follows it on its own.
  let timer: ReturnType<typeof setTimeout> | undefined;
  async function load() {
    clearTimeout(timer);
    try {
      [list, taken] = await Promise.all([servers.list(), servers.takenOver()]);
    } catch (e) {
      msg = { text: String(e), error: true };
    }
    if (list?.some((s) => s.state === 'starting') || taken.some((t) => t.state === 'starting')) timer = setTimeout(load, 4000);
  }
  load();
  onDestroy(() => clearTimeout(timer));
  setup.localStatus().then((s) => (steamStored = s.steam_key)).catch(() => {});

  const unlisten = [
    listen<{ line: string }>('server-update', (e) => (log = [...log.slice(-400), e.payload.line])),
    listen<string>('server-import', (e) => (log = [...log.slice(-400), e.payload])),
  ];
  onDestroy(() => unlisten.forEach((u) => u.then((f) => f())));

  async function act(label: string, fn: () => Promise<string>, changesProfiles = false) {
    busy = label;
    msg = null;
    moved = null;
    try {
      msg = { text: await fn(), error: false };
      if (changesProfiles) onprofiles();
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      busy = '';
      load();
    }
  }

  // ---- a new server ----
  let newName = $state('');
  let choices = $state<ModChoice[]>([]);
  let chosen = $state<string[]>([]);
  let showOlder = $state(false);
  let otherMods = $state('');
  servers.modChoices().then((c) => (choices = c)).catch(() => {});
  const shownMods = $derived(choices.filter((c) => c.base || c.active || showOlder || chosen.includes(c.name)));
  const newMods = $derived([...chosen, ...otherMods.split(/[\s,]+/).filter(Boolean)]);
  const short = (m: string) => m.replace(/^screepsmod-/, '');
  const create = () =>
    act('create', async () => {
      const r = await servers.create(newName.trim(), newMods);
      newName = '';
      chosen = [];
      otherMods = '';
      return `Server ${r.server.name} made (port ${r.server.port}) with profile ${r.profile}. Start it, then create an account on it (Profiles → ${r.profile} → Login).`;
    }, true);

  async function update(s: LocalServer) {
    if (!(await ask(`Update server ${s.name}? It stops for a few minutes: the newest launcher image, server package and mods, then it starts again. Its world is kept.`, 'Update'))) return;
    log = [];
    act(`update ${s.name}`, () => servers.update(s.name));
  }
  async function remove(s: LocalServer) {
    const profiles = s.profiles.length
      ? `\n\nThe profile${s.profiles.length > 1 ? 's' : ''} ${s.profiles.join(', ')} ${s.profiles.length > 1 ? 'use' : 'uses'} it and ${s.profiles.length > 1 ? 'are' : 'is'} deleted too, with ${s.profiles.length > 1 ? 'their' : 'its'} stored login.`
      : '';
    if (!(await ask(`Remove server ${s.name}? It is stopped and its folder removed.${profiles}\n\nIts world stays in the Docker volume ${s.volume} unless you choose to delete it next.`, 'Remove'))) return;
    const world = await ask(`Also delete the world of ${s.name} (Docker volume ${s.volume})? This cannot be undone.`, 'Delete the world', 'Keep the world');
    act(`remove ${s.name}`, () => servers.remove(s.name, world, true), s.profiles.length > 0);
  }

  // ---- snapshots of a server's world ----
  type Snaps = Awaited<ReturnType<typeof servers.snapshots>>;
  /** The server whose snapshots are open, and them. */
  let snapsOf = $state<string | null>(null);
  let snaps = $state<Snaps | null>(null);
  let snapName = $state('');
  const size = (b: number) => (b >= 1 << 20 ? `${(b / (1 << 20)).toFixed(1)} MB` : `${Math.ceil(b / 1024)} KB`);
  const when = (t: number) => new Date(t * 1000).toLocaleString();
  async function loadSnaps(name: string) {
    try {
      snaps = await servers.snapshots(name);
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }
  function toggleSnaps(name: string) {
    snapsOf = snapsOf === name ? null : name;
    snaps = null;
    if (snapsOf) loadSnaps(snapsOf);
  }
  const snapshotNow = (s: LocalServer) =>
    act(`snapshot ${s.name}`, async () => {
      const r = await servers.snapshot(s.name, snapName.trim() || null);
      snapName = '';
      await loadSnaps(s.name);
      return `Snapshot ${r.name} of ${s.name} taken (${size(r.bytes)}).`;
    });
  async function restore(s: LocalServer, snap: string) {
    const running = s.state === 'running' || s.state === 'starting';
    if (!(await ask(`Put snapshot ${snap} back on server ${s.name}? Its world now is replaced by the snapshot (take a snapshot first to keep it).${running ? ' The server is stopped for it and started again.' : ''}`, 'Put back'))) return;
    log = [];
    act(`restore ${s.name}`, () => servers.restore(s.name, snap));
  }
  async function deleteSnap(s: LocalServer, snap: string) {
    if (!(await ask(`Delete snapshot ${snap} of server ${s.name}? This cannot be undone.`, 'Delete'))) return;
    act(`delsnap ${s.name}`, async () => {
      await servers.deleteSnapshot(s.name, snap);
      await loadSnaps(s.name);
      return `Snapshot ${snap} deleted.`;
    });
  }

  // ---- taking in an existing server ----
  let existing = $state<ExistingServer | null>(null);
  /** The profile of the server just moved in: offered to open for its login. */
  let moved = $state<string | null>(null);
  let importName = $state('');
  let importSection = $state<HTMLElement>();
  async function pick(given?: string) {
    msg = null;
    existing = null;
    const file = given ?? (await setup.pickFile('docker-compose.yml of the existing server'));
    if (!file) return;
    busy = 'inspect';
    try {
      existing = await servers.inspect(file);
      importName = existing.project.replace(/[^A-Za-z0-9_-]/g, '-') || 'imported';
      // The details appear below; bring them into view once they are drawn.
      if (given) tick().then(() => importSection?.scrollIntoView({ behavior: 'smooth', block: 'end' }));
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      busy = '';
    }
  }
  const takeOver = () =>
    act('takeover', async () => {
      const t = await servers.takeOver(existing!.compose_file, importName);
      existing = null;
      return t;
    }, true);
  function moveIn() {
    if (!existing) return;
    log = [];
    act('movein', async () => {
      const r = await servers.moveIn(existing!.compose_file, importName.trim());
      existing = null;
      moved = r.profile;
      return `Moved in as server ${r.server.name} (port ${r.server.port}) with profile ${r.profile}. Its old setup is untouched. Start it, then log in with the player you had there.`;
    }, true);
  }

  // A taken-over server is only a profile pointing at its compose file: removing it deletes that profile and its stored
  // login; the server, its folder and its world stay as they are.
  async function release(t: TakenOverServer) {
    if (!(await ask(`Remove ${t.profile} from STILLSUIT? This deletes the profile ${t.profile} and its stored login. The server itself, ${t.compose_file} and its world stay as they are.`, 'Remove'))) return;
    act(`release ${t.profile}`, async () => {
      await setup.remove(t.profile);
      return `Profile ${t.profile} deleted; the server and its files are untouched.`;
    }, true);
  }

  async function copyLog() {
    await navigator.clipboard.writeText(log.join('\n')).catch(() => {});
  }
</script>

{#snippet modList(mods: string[])}
  {#if mods.length}<div class="mods" title="Server mods: {mods.join(', ')}">{#each mods as m (m)}<span class="mod">{short(m)}</span>{/each}</div>{/if}
{/snippet}

<div class="servers">
  {#if msg}
    <div class="message {msg.error ? 'fail' : 'ok'}" role="status"><span>{msg.text}</span>
      {#if moved && !msg.error}<button class="primary" onclick={() => onopenprofile(moved!)}>Log in to {moved}</button>{/if}
      <button class="close" onclick={() => (msg = null)} aria-label="Close this message">✕</button></div>
  {/if}

  <section>
    <h3>Servers STILLSUIT runs</h3>
    <p class="small muted">Each has its own world and port, so several can run at once. A local profile picks one (Profiles → Local server).
      {#if steamStored === false}<span class="fail">They need a Steam Web API key: Profiles → a local profile → Local server.</span>{/if}</p>
    {#if list == null}<p class="small muted">Asking Docker…</p>
    {:else if !list.length}<p class="small muted">None yet: make one below, or take in an existing one.</p>
    {:else}
      <table>
        <thead><tr><th>Server</th><th>Address</th><th>State</th><th>Profiles</th><th></th></tr></thead>
        <tbody>
          {#each list as s (s.name)}
            <tr>
              <td><b>{s.name}</b>{#if s.imported_from}<div class="small muted">moved in from {s.imported_from}</div>{/if}
                {@render modList(s.mods)}</td>
              <td class="mono small">{s.url}</td>
              <td class={s.state === 'running' ? 'ok' : s.state === 'starting' ? 'warn' : 'muted'}>{s.state ?? 'stopped'}
                {#if s.state === 'starting'}<div class="small muted activity" title={s.activity ?? ''}>{s.activity ?? 'loading…'}</div>
                  <div class="small muted">The first start installs the server and mods, a few minutes.</div>{/if}</td>
              <td class="small">{s.profiles.join(', ') || '—'}</td>
              <td class="actions">
                {#if s.state === 'running' || s.state === 'starting'}
                  <button onclick={() => act(`stop ${s.name}`, () => servers.stop(s.name))} disabled={!!busy}>{busy === `stop ${s.name}` ? 'Stopping…' : 'Stop'}</button>
                {:else}
                  <button onclick={() => act(`start ${s.name}`, () => servers.start(s.name))} disabled={!!busy}>{busy === `start ${s.name}` ? 'Starting…' : 'Start'}</button>
                {/if}
                <button onclick={() => update(s)} disabled={!!busy}>{busy === `update ${s.name}` ? 'Updating…' : 'Update'}</button>
                <button onclick={() => toggleSnaps(s.name)} aria-expanded={snapsOf === s.name} title="Copies of its world to put back later">Snapshots</button>
                {#if s.name !== 'default'}<button class="danger" onclick={() => remove(s)} disabled={!!busy}
                  title={s.profiles.length ? `Remove this server and its profile ${s.profiles.join(', ')}` : 'Remove this server'}>Remove</button>{/if}
              </td>
            </tr>
            {#if snapsOf === s.name}
              <tr class="snaps">
                <td colspan="5">
                  <p class="small muted">A snapshot is a copy of the world (rooms, players, their code and memory; not the installed server), kept in
                    <span class="mono">{snaps?.folder ?? '…'}</span>. Taking one works while the server runs (up to 13 seconds, until it has written its world); putting one back stops and starts it.
                    Scenarios can put the world back after each run (Scenario → World after a run).</p>
                  {#if snaps?.list.length}
                    <table>
                      <tbody>
                        {#each snaps.list as n (n.name)}
                          <tr>
                            <td class="mono">{n.name}</td><td class="small">{size(n.bytes)}</td><td class="small muted">{when(n.created)}</td>
                            <td class="actions">
                              <button onclick={() => restore(s, n.name)} disabled={!!busy}>{busy === `restore ${s.name}` ? 'Putting back…' : 'Put back'}</button>
                              <button class="danger" onclick={() => deleteSnap(s, n.name)} disabled={!!busy}>Delete</button>
                            </td>
                          </tr>
                        {/each}
                      </tbody>
                    </table>
                    <p class="small muted">{snaps.list.length} snapshot{snaps.list.length > 1 ? 's' : ''}, {size(snaps.bytes)} on disk.</p>
                  {:else if snaps}<p class="small muted">No snapshots yet.</p>{/if}
                  <div class="row">
                    <input bind:value={snapName} placeholder="name (default: date and time)" aria-label="Snapshot name" />
                    <button class="primary" onclick={() => snapshotNow(s)} disabled={!!busy}>{busy === `snapshot ${s.name}` ? 'Taking…' : 'Snapshot now'}</button>
                  </div>
                </td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>
      <button class="small" onclick={load} disabled={!!busy}>Refresh</button>
    {/if}
  </section>

  {#if taken.length}
    <section>
      <h3>Taken over</h3>
      <p class="small muted">Servers you set up yourself that a profile uses as they are (their own docker-compose.yml). Update them
        there; <b>Move in…</b> copies one's world into a server of STILLSUIT's. <b>Remove</b> deletes only the profile; the server, its files
        and its world stay.</p>
      <table>
        <thead><tr><th>Profile</th><th>Compose file</th><th>Address</th><th>State</th><th></th></tr></thead>
        <tbody>
          {#each taken as t (t.profile)}
            <tr>
              <td><b>{t.profile}</b>{@render modList(t.mods)}</td>
              <td class="mono small path" title={t.compose_file}>{t.compose_file}{#if !t.exists}<div class="fail">missing</div>{/if}</td>
              <td class="mono small">{t.url}</td>
              <td class={t.state === 'running' ? 'ok' : t.state === 'starting' ? 'warn' : 'muted'}>{t.state ?? 'stopped'}
                {#if t.state === 'starting'}<div class="small muted activity" title={t.activity ?? ''}>{t.activity ?? 'loading…'}</div>{/if}</td>
              <td class="actions">
                {#if t.state === 'running' || t.state === 'starting'}
                  <button onclick={() => act(`stop ${t.profile}`, () => api.serverDown(t.profile))} disabled={!!busy || !t.exists}>{busy === `stop ${t.profile}` ? 'Stopping…' : 'Stop'}</button>
                {:else}
                  <button onclick={() => act(`start ${t.profile}`, () => api.serverUp(t.profile))} disabled={!!busy || !t.exists}>{busy === `start ${t.profile}` ? 'Starting…' : 'Start'}</button>
                {/if}
                <button onclick={() => pick(t.compose_file)} disabled={!!busy || !t.exists}>Move in…</button>
                <button class="danger" onclick={() => release(t)} disabled={!!busy} title="Delete the profile; the server, its files and its world stay">Remove</button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  <section>
    <h3>New server</h3>
    <p class="small muted">An empty world, e.g. for scenarios, with a profile of the same name.</p>
    <div class="row">
      <input bind:value={newName} placeholder="Name, e.g. scratch" aria-label="Name of the new server" onkeydown={(e) => e.key === 'Enter' && newName.trim() && create()} />
      <button class="primary" onclick={create} disabled={!!busy || !newName.trim()}>{busy === 'create' ? 'Making…' : 'Make server'}</button>
    </div>
    {#if choices.length}
      <details class="choose">
        <summary>Server mods: {['auth', 'admin-utils', ...newMods.map(short)].join(', ')}</summary>
        <p class="small muted">Packages from npm by other authors that change how the server works; they are installed at its first start. STILLSUIT
          has not checked them, and not every mod gets along with every other: add one at a time when in doubt.</p>
        <ul>
          {#each shownMods as m (m.name)}
            <li>
              <label><input type="checkbox" checked={m.base || chosen.includes(m.name)} disabled={m.base}
                  onchange={(e) => (chosen = e.currentTarget.checked ? [...chosen, m.name] : chosen.filter((x) => x !== m.name))} />
                <span class="mono">{m.name}</span></label>
              <span class="small muted">{m.about}{#if m.base}{' '}Always installed.{/if}{#if !m.active}{' '}<i>Older.</i>{/if}
                {#if m.needs}<span class="warn">Note: {m.needs}.</span>{/if}
                <button class="page" onclick={() => openExternal(m.url)} title={m.url}>npm ↗</button></span>
            </li>
          {/each}
        </ul>
        <div class="row">
          <label class="small"><input type="checkbox" bind:checked={showOlder} /> older mods too</label>
          <input class="other" bind:value={otherMods} placeholder="others by npm name, e.g. screepsmod-xyz" aria-label="Other mods by npm name" />
        </div>
      </details>
    {/if}
  </section>

  <section bind:this={importSection}>
    <h3>Import server</h3>
    <p class="small muted">A screeps-launcher server you set up before (its docker-compose.yml). STILLSUIT only reads it.</p>
    <button onclick={() => pick()} disabled={!!busy}>{busy === 'inspect' ? 'Reading…' : 'Choose its docker-compose.yml…'}</button>
    {#if existing}
      <dl class="small">
        <dt>File</dt><dd class="mono">{existing.compose_file}</dd>
        <dt>Project</dt><dd>{existing.project}{existing.running ? ' · running' : ' · stopped'}</dd>
        <dt>World</dt><dd class="mono">{existing.volume ?? '—'}</dd>
        <dt>Config</dt><dd class="mono">{existing.config ?? '— (the launcher’s default)'}</dd>
        <dt>Port</dt><dd>{existing.port ?? '—'}</dd>
      </dl>
      <label class="name">Name <input bind:value={importName} aria-label="Name for the profile or server" /></label>
      <div class="choice">
        <div>
          <button onclick={takeOver} disabled={!!busy || !importName.trim()}>Take over</button>
          <span class="small muted">A profile keeps using this compose file and its folder as they are. Start, stop and the version
            work; updates you do there.</span>
        </div>
        <div>
          <button class="primary" onclick={moveIn} disabled={!!busy || !importName.trim() || !!existing.problem || existing.running}>
            {busy === 'movein' ? 'Moving in…' : 'Move in'}</button>
          <span class="small muted">Copies its world and launcher config (without a Steam key) into a new server of STILLSUIT's, with
            its own port, Update and the rest. The old volume stays untouched as a backup.</span>
          {#if existing.problem}<p class="small fail">Cannot move in: {existing.problem}. Take it over instead.</p>
          {:else if existing.running}<p class="small warn">Stop it first, so its world is not copied while it changes (in its folder: <code>docker compose down</code>).</p>{/if}
        </div>
      </div>
    {/if}
  </section>

  {#if log.length}
    <section>
      <div class="log-bar"><h3>Output</h3><span class="grow"></span>
        <button class="small" onclick={copyLog} disabled={!!busy}>Copy</button>
        <button class="small" onclick={() => (log = [])} disabled={!!busy}>Close</button></div>
      <pre class="log">{log.join('\n')}</pre>
    </section>
  {/if}
</div>

<style>
  .servers { display: flex; flex-direction: column; gap: 12px; max-width: 900px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { margin: 0 0 6px; font-size: 14px; }
  table { border-collapse: collapse; width: 100%; font-size: 13px; margin-bottom: 8px; }
  th, td { padding: 5px 10px 5px 0; text-align: left; vertical-align: top; }
  th { font-weight: 500; color: var(--muted); font-size: 12px; }
  .activity { font-family: var(--mono); max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .path { max-width: 320px; word-break: break-all; }
  .actions button { white-space: nowrap; }
  .actions { display: flex; gap: 6px; justify-content: flex-end; }
  .row { display: flex; gap: 8px; align-items: center; }
  .small { font-size: 12.5px; }
  .mono { font-family: var(--mono); }
  .mods { display: flex; flex-wrap: wrap; gap: 3px; margin-top: 3px; max-width: 260px; }
  .mod { font: 11px var(--mono); color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 0 4px; word-break: break-all; }
  .choose { margin-top: 8px; font-size: 13px; }
  .choose summary { cursor: pointer; }
  .choose ul { list-style: none; margin: 0 0 8px; padding: 0; max-height: 320px; overflow: auto; }
  .choose li { display: grid; grid-template-columns: 300px 1fr; gap: 10px; padding: 4px 0; border-top: 1px solid var(--line); }
  .choose li label { display: flex; gap: 6px; align-items: flex-start; word-break: break-all; font-size: 12px; }
  .page { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; font-size: 12px; }
  .other { flex: 1; }
  .ok { color: var(--ok); }
  .warn { color: var(--warn); }
  .fail { color: var(--fail); }
  .danger { color: #ef8a80; border-color: rgba(239, 138, 128, 0.5); }
  dl { display: grid; grid-template-columns: 70px 1fr; gap: 2px 10px; margin: 10px 0; }
  dt { color: var(--muted); }
  dd { margin: 0; word-break: break-all; }
  .name { display: inline-flex; gap: 6px; align-items: center; margin-bottom: 8px; }
  .choice { display: flex; flex-direction: column; gap: 8px; }
  .choice > div { display: flex; gap: 10px; align-items: baseline; flex-wrap: wrap; }
  .choice button { min-width: 100px; }
  .choice span { flex: 1; min-width: 240px; }
  .message { display: flex; gap: 8px; align-items: flex-start; padding: 8px 12px; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; white-space: pre-wrap; }
  .message span { flex: 1; }
  .close { background: none; border: none; padding: 0 2px; color: var(--muted); cursor: pointer; }
  .log-bar { display: flex; align-items: center; gap: 6px; }
  .grow { flex: 1; }
  .log { max-height: 280px; overflow: auto; margin: 6px 0 0; padding: 6px 8px; font: 11px/1.35 var(--mono); background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; white-space: pre-wrap; word-break: break-word; }
</style>
