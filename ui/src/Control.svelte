<script lang="ts">
  import { ask } from './ask';
  import { onDestroy, untrack } from 'svelte';
  import { getVersion } from '@tauri-apps/api/app';
  import type { RoomView } from './fishbowl/roomView';
  import { listen } from '@tauri-apps/api/event';
  import { api, isNewer, type UpdateInfo, type ProfileView, type Status } from './api';
  import Console from './Console.svelte';
  import Fold from './Fold.svelte';
  import Voice from './Voice.svelte';
  import { scope, loadProfiles } from './scope.svelte';

  // The profile and shard are picked in the sidebar (scope).
  const profiles = $derived<ProfileView[]>(scope.profiles);
  const selected = $derived(scope.profile);
  let status = $state<Status | null>(null);
  let cpu = $state<{ used: number; memory: number } | null>(null);
  let update = $state<UpdateInfo | null>(null);
  let updating = $state<string | null>(null);
  let busy = $state('');
  let message = $state<{ text: string; error: boolean } | null>(null);
  const loadError = $derived(scope.error);

  const current = $derived(profiles.find((p) => p.name === selected));
  let version = $state('');
  getVersion().then((v) => (version = v)).catch(() => (version = 'dev'));

  const load = loadProfiles;

  async function refresh() {
    if (!selected) return;
    const name = selected;
    try {
      const s = await api.status(name);
      if (name === selected) status = s;
    } catch (e) {
      if (name === selected) status = { reachable: false, error: String(e) } as Status;
    }
    if (name === selected) scope.reachable = status?.reachable ?? null;
  }

  $effect(() => {
    selected;
    status = null;
    scope.reachable = null;
    cpu = null;
    refresh();
  });

  const timer = setInterval(refresh, 10_000);
  const unlistenRefresh = listen('refresh', () => {
    refresh();
    load();
  });
  const unlistenUpdate = listen<UpdateInfo>('update-available', (e) => (update = e.payload));
  const unlistenProgress = listen<[number, number | null]>('update-progress', (e) => {
    const [done, total] = e.payload;
    updating = total ? `${Math.round((done / total) * 100)} %` : `${Math.round(done / 1024)} KB`;
  });
  async function installUpdate() {
    updating = 'starting…';
    try {
      await api.updateInstall();
    } catch (e) {
      updating = null;
      message = { text: `Update failed: ${e}`, error: true };
    }
  }
  // The room view sits where the console was; it is loaded on first use (the renderer is large) and follows the
  // selected profile. ⛶ in it opens the separate room view window, which shows the same room.
  let viewBox = $state<HTMLDivElement>();
  let infoBox = $state<HTMLDivElement>();
  let menuBox = $state<HTMLDivElement>();
  let view: RoomView | null = null;
  // The menu section shows once the room view runs (it moves its menu in then).
  let viewUp = $state(false);
  let viewLoading = false;
  let viewError = $state('');
  $effect(() => {
    const box = viewBox;
    const name = selected;
    // A shard picked in the sidebar: the room view goes there; "All shards" keeps the one it shows.
    const shard = scope.shard || null;
    const login = current?.login;
    if (!box || !name || !login) return;
    untrack(async () => {
      if (view) return view.setProfile(name, shard);
      if (viewLoading) return;
      viewLoading = true;
      viewError = '';
      try {
        const { mountRoomView } = await import('./fishbowl/roomView');
        view = await mountRoomView(box, {
          embedded: true,
          profile: name,
          shard,
          infoHost: infoBox,
          menuHost: menuBox,
          onContext: (c) => (scope.view = c),
          onPopOut: () => api.fishbowlOpen(selected).catch((e) => (message = { text: String(e), error: true })),
        });
        viewUp = true;
        if (selected !== name || (scope.shard || null) !== shard) view.setProfile(selected, scope.shard || null);
      } catch (e) {
        box.replaceChildren();
        viewError = String(e instanceof Error ? e.message : e);
      } finally {
        viewLoading = false;
      }
    });
  });

  // An object to select from a console link: handed to the room view once it runs.
  $effect(() => {
    const s = scope.select;
    if (!s || !viewUp || !view) return;
    view.selectObject(s.room, s.id);
    scope.select = null;
  });

  onDestroy(() => {
    view?.destroy();
    scope.view = null;
    unlistenUpdate.then((u) => u());
    unlistenProgress.then((u) => u());
    clearInterval(timer);
    unlistenRefresh.then((u) => u());
    unlistenServerUpdate.then((u) => u());
  });

  async function act(label: string, fn: () => Promise<string>) {
    busy = label;
    message = null;
    try {
      message = { text: await fn(), error: false };
    } catch (e) {
      message = { text: String(e), error: true };
    } finally {
      busy = '';
      refresh();
    }
  }

  // The server package: which version runs (private servers report it) and the newest release (npm, once a day).
  let latest = $state<string | null>(null);
  // The engine (@screeps/engine) has its own versions; one newer than the newest server release has is no update yet.
  let serverEngine = $state<string | null>(null);
  let engineAhead = $state<string | null>(null);
  let latestError = $state('');
  async function checkLatest(force = false) {
    latestError = '';
    try {
      const l = await api.serverLatest(force);
      latest = l.server;
      serverEngine = l.server_engine;
      engineAhead = l.engine && l.server_engine && isNewer(l.engine, l.server_engine) ? l.engine : null;
    } catch (e) {
      latestError = String(e);
    }
  }
  $effect(() => {
    if (status?.package_version && current?.kind !== 'mmo' && latest == null) untrack(() => checkLatest());
  });
  const outdated = $derived(!!(latest && status?.package_version && current?.kind !== 'mmo' && isNewer(latest, status.package_version)));

  // Updating the server STILLSUIT runs: its output, line by line.
  let updateLog = $state<string[]>([]);
  let logBox = $state<HTMLPreElement>();
  const unlistenServerUpdate = listen<{ profile: string; line: string }>('server-update', (e) => {
    updateLog = [...updateLog.slice(-400), e.payload.line];
    requestAnimationFrame(() => logBox?.scrollTo(0, logBox.scrollHeight));
  });
  let copied = $state(false);
  async function copyLog() {
    try {
      await navigator.clipboard.writeText(updateLog.join('\n'));
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch (e) {
      message = { text: `Could not copy: ${e}`, error: true };
    }
  }
  async function serverUpdate() {
    const to = latest ? ` to ${latest}` : '';
    if (!(await ask(`Update the server of ${selected}${to}? It stops for a few minutes: the newest launcher image is fetched and the server package and mods are upgraded, then it starts again. The world, users and code are kept.`, 'Update'))) return;
    updateLog = [];
    act('update', () => api.serverUpdate(selected));
  }

  const serverUp = () => act('up', () => api.serverUp(selected));
  const serverDown = () => act('down', () => api.serverDown(selected));

  const fmtTick = (ms: number | null | undefined) => (ms == null ? '—' : ms >= 10_000 ? `${(ms / 1000).toFixed(1)} s` : `${Math.round(ms)} ms`);
</script>

<div class="app">
  <header class="top">
    <strong class="profile-name" title={current?.url ?? ''}>{selected || 'No profile'}</strong>
    <span class="dot {status == null ? '' : status.reachable ? 'ok' : 'fail'}" title={status?.error ?? ''}>
      {status == null ? '…' : status.reachable ? 'up' : 'down'}
    </span>
    {#if loadError}<span class="fail">{loadError}</span>{/if}
    <span class="grow"></span>
    {#if version}<span class="version" title="STILLSUIT version">v{version}</span>{/if}
  </header>

  {#if update}
    <div class="update" role="status">
      <span>STILLSUIT <b>{update.version}</b> is available (you have {update.current}).</span>
      {#if update.notes}<span class="muted notes" title={update.notes}>{update.notes.split('\n')[0]}</span>{/if}
      <span class="grow"></span>
      {#if updating}<span class="muted">Downloading {updating}</span>{:else}
        <button class="primary" onclick={installUpdate}>Install and restart</button>
        <button onclick={() => (update = null)}>Later</button>
      {/if}
    </div>
  {/if}

  <div class="tiles">
    <div class="tile">
      <div class="label">Server</div>
      <div class="value {status?.reachable ? 'ok' : status ? 'fail' : ''}">{status == null ? '…' : status.reachable ? 'Up' : 'Down'}</div>
      <div class="sub" title={status?.package_version ? `Server package screeps ${status.package_version}${latest ? `; newest release ${latest}` : ''}` : ''}>
        {#if status?.reachable}{#if status.package_version}<span class:warn={outdated}>v{status.package_version}</span>{' · '}{/if}protocol {status.protocol ?? '?'} · {status.users ?? '?'} users{:else}{status?.error ?? ''}{/if}</div>
      {#if outdated}<div class="sub warn">{latest} is out{current?.managed ? ' (Local server → Update)' : ''}</div>{/if}
    </div>
    <div class="tile">
      <div class="label">Tick</div>
      <div class="value">{fmtTick(status?.tick_ms)}</div>
      <div class="sub">{status?.mods.join(', ') ?? ''}</div>
    </div>
    <div class="tile">
      <div class="label">GCL</div>
      <div class="value">{status?.user?.gcl_level ?? '—'}</div>
      {#if status?.user?.gcl_progress != null}
        <div class="bar" title="{Math.round(status.user.gcl_progress * 100)} %"><div style="width: {status.user.gcl_progress * 100}%"></div></div>
      {:else}<div class="sub">{status?.login_error ?? (current?.login ? '' : 'no login')}</div>{/if}
    </div>
    <div class="tile">
      <div class="label">CPU</div>
      <div class="value">{cpu ? cpu.used.toFixed(1) : '—'}<span class="muted"> / {status?.user?.cpu ?? '—'}</span></div>
      <div class="sub">{cpu ? `memory ${(cpu.memory / 1024).toFixed(1)} KB` : 'from the live console'}</div>
    </div>
  </div>

  <main>
    <div class="left">
      <div class="view" title="The menu is in the sidebar on the right; click into the room view to use its keys (arrows, A, L, M, B, +, -)">
        <div class="view-root" bind:this={viewBox}></div>
        {#if current && !current.login}<p class="view-note muted">The room view needs a login for {selected} (Profiles tab).</p>
        {:else if viewError}<p class="view-note fail">The room view could not start: {viewError}</p>{/if}
      </div>
      {#if current}
        <div class="console-box">
          <Console profile={selected} canLogin={current.login} oncpu={(c, m) => (cpu = { used: c, memory: m })} />
        </div>
      {/if}
    </div>

    <aside>
      {#if message}
        <div class="message {message.error ? 'fail' : 'ok'}" role="status">
          <span>{message.text}</span>
          <button class="close" onclick={() => (message = null)} aria-label="Close this message" title="Close">✕</button>
        </div>
      {/if}

      {#if current?.local}
        <Fold id="control.server" title="Local server">
          <div class="row">
            <button onclick={serverUp} disabled={!!busy || status?.reachable}>{busy === 'up' ? 'Starting…' : 'Start'}</button>
            <button onclick={serverDown} disabled={!!busy || !status?.reachable}>{busy === 'down' ? 'Stopping…' : 'Stop'}</button>
            {#if current.managed}
              <button class:primary={outdated} onclick={serverUpdate} disabled={!!busy} title="Newest launcher image, server package and mods; the data stays">{busy === 'update' ? 'Updating…' : 'Update'}</button>
            {/if}
          </div>
          <p class="small muted version-line">
            {#if status?.package_version}Version {status.package_version}{:else if status?.reachable}Version not reported{:else}Version shown while it runs{/if}{#if latest}{` · newest ${latest}`}{/if}
            {#if outdated}<span class="warn"> · update available</span>{:else if latest && status?.package_version}<span class="ok"> · up to date</span>{/if}
            <button class="link" onclick={() => checkLatest(true)} title="Ask npm for the newest release now">check</button>
          </p>
          {#if engineAhead}<p class="small muted">The game engine has its own version numbers: engine {engineAhead} is published, but no server
            release has it yet ({latest} comes with engine {serverEngine}). An update brings it once a server release does.</p>{/if}
          {#if latestError}<p class="small fail">Could not check: {latestError}</p>{/if}
          {#if !current.managed}<p class="small muted">Your own compose file: update it there (in the launcher: <code>screeps-launcher upgrade</code>).</p>{/if}
          {#if updateLog.length}
            <div class="log-bar">
              <span class="small muted">Update output</span>
              <button class="small" onclick={copyLog} disabled={busy === 'update'} title="Copy the whole output, e.g. for a bug report">{copied ? 'Copied' : 'Copy'}</button>
              <button class="small" onclick={() => (updateLog = [])} disabled={busy === 'update'} title="Close the output">Close</button>
            </div>
            <pre class="update-log" bind:this={logBox}>{updateLog.join('\n')}</pre>
          {/if}
        </Fold>
      {/if}

      <!-- The room view's menu (moved here by the room view, so it never covers the room). -->
      <div class="menu-box" class:shown={viewUp}>
        <Fold id="control.room" title="Room view"><div bind:this={menuBox}></div></Fold>
      </div>

      <!-- What the room view shows about a clicked tile (filled by the room view). -->
      <div class="tile-info">
        <Fold id="control.tile" title="Room data"><div bind:this={infoBox}></div></Fold>
      </div>

      {#if current}<Voice profile={selected} canLogin={current.login} />{/if}
    </aside>
  </main>
</div>

<style>
  .app { display: flex; flex-direction: column; height: 100%; gap: 12px; }
  .top { display: flex; align-items: center; gap: 12px; }
  .profile-name { font-size: 15px; }
  .grow { flex: 1; }
  .version { font: 12px var(--mono); color: var(--muted); }
  .update { display: flex; align-items: center; gap: 10px; padding: 8px 12px; border: 1px solid var(--accent); border-radius: 8px; background: var(--panel); flex-wrap: wrap; }
  .update .notes { max-width: 40ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dot { font-size: 12px; color: var(--muted); }
  .dot::before { content: '●'; margin-right: 4px; }
  .dot.ok { color: var(--ok); }
  .dot.fail { color: var(--fail); }
  .warn { color: var(--warn); }
  .ok { color: var(--ok); }
  .small { font-size: 12px; }
  .version-line { margin: 6px 0 0; }
  .link { background: none; border: none; padding: 0 0 0 6px; color: var(--accent); cursor: pointer; text-decoration: underline; font: inherit; }
  .update-log { max-height: 220px; overflow: auto; margin: 4px 0 0; padding: 6px 8px; font: 11px/1.35 var(--mono); background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; white-space: pre-wrap; word-break: break-word; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; }
  .tile { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; min-width: 0; }
  .label { font-size: 11px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--muted); }
  .value { font-size: 22px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .value span { font-size: 14px; font-weight: 400; }
  .sub { font-size: 12px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bar { height: 6px; margin-top: 8px; background: var(--panel-2); border-radius: 3px; overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); }
  main { display: grid; grid-template-columns: minmax(0, 1fr) 320px; gap: 12px; min-height: 0; flex: 1; }
  .left { display: flex; flex-direction: column; gap: 12px; min-height: 0; min-width: 0; }
  /* The room view's height can be dragged at its lower edge; the console takes the rest. */
  .view { position: relative; flex: none; height: clamp(240px, 58vh, 1100px); min-height: 160px; max-height: calc(100% - 160px);
    resize: vertical; overflow: hidden; border: 1px solid var(--line); border-radius: 8px; background: #0d0e10; }
  .view-root { position: absolute; inset: 0; }
  .view-note { position: absolute; inset: 0; display: grid; place-items: center; margin: 0; font-size: 13px; }
  .tile-info:not(:has(.rv-info:not([hidden]))) { display: none; }
  .menu-box:not(.shown) { display: none; }
  /* The tile panel and the menu sit inside a sidebar section: no frame of their own. */
  .tile-info :global(.rv-info.docked) { background: none; border: none; padding: 0; }
  .console-box { flex: 1; min-height: 160px; display: flex; flex-direction: column; }
  .console-box > :global(*) { flex: 1; }
  aside { display: flex; flex-direction: column; gap: 12px; overflow: auto; min-height: 0; }
  aside :global(section) { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  .row { display: flex; gap: 8px; flex-wrap: wrap; }
  .message { display: flex; align-items: flex-start; gap: 8px; }
  .message span { flex: 1; }
  .message .close { flex: none; background: none; border: none; padding: 0 2px; color: var(--muted); cursor: pointer; line-height: 1.2; }
  .message .close:hover { color: var(--text); }
  .log-bar { display: flex; align-items: center; gap: 6px; margin-top: 8px; }
  .log-bar span { flex: 1; }
  .log-bar button { padding: 2px 8px; }
  .message { margin: 0; padding: 8px 12px; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; word-break: break-word; white-space: pre-wrap; }
  @media (max-width: 860px) {
    main { grid-template-columns: 1fr; grid-template-rows: minmax(300px, 1fr) auto; }
  }
</style>
