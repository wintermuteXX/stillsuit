<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { RoomView } from './fishbowl/roomView';
  import { listen } from '@tauri-apps/api/event';
  import { api, ago, type UpdateInfo, type BotEventPayload, type DeployRecord, type ProfileView, type Status } from './api';
  import Console from './Console.svelte';
  import Doctor from './Doctor.svelte';
  import Voice from './Voice.svelte';

  let profiles = $state<ProfileView[]>([]);
  let selected = $state('');
  let status = $state<Status | null>(null);
  let deploys = $state<Record<string, DeployRecord>>({});
  let cpu = $state<{ used: number; memory: number } | null>(null);
  /** From the bot's structured `stats` events, if it sends them. */
  let bucket = $state<number | null>(null);
  let update = $state<UpdateInfo | null>(null);
  let updating = $state<string | null>(null);
  let busy = $state('');
  let message = $state<{ text: string; error: boolean } | null>(null);
  let deployStep = $state('');
  let loadError = $state('');

  const current = $derived(profiles.find((p) => p.name === selected));

  async function load() {
    try {
      profiles = await api.profiles();
      if (!profiles.some((p) => p.name === selected)) {
        selected = (profiles.find((p) => p.is_default) ?? profiles[0])?.name ?? '';
      }
      deploys = await api.deploys();
      loadError = '';
    } catch (e) {
      loadError = String(e);
    }
  }

  async function refresh() {
    if (!selected) return;
    const name = selected;
    try {
      const s = await api.status(name);
      if (name === selected) status = s;
    } catch (e) {
      if (name === selected) status = { reachable: false, error: String(e) } as Status;
    }
  }

  $effect(() => {
    selected;
    status = null;
    cpu = null;
    bucket = null;
    refresh();
  });

  load();
  const timer = setInterval(refresh, 10_000);
  const unlistenRefresh = listen('refresh', () => {
    refresh();
    load();
  });
  const unlistenStep = listen<{ profile: string; step: string }>('deploy-step', (e) => (deployStep = e.payload.step));
  const unlistenBot = listen<BotEventPayload>('bot-event', (e) => {
    const { profile, event } = e.payload;
    if (profile === selected && event.kind === 'stats' && event.fields.bucket != null) bucket = Number(event.fields.bucket);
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
  let view: RoomView | null = null;
  let viewLoading = false;
  let viewError = $state('');
  $effect(() => {
    const box = viewBox;
    const name = selected;
    const login = current?.login;
    if (!box || !name || !login) return;
    untrack(async () => {
      if (view) return view.setProfile(name);
      if (viewLoading) return;
      viewLoading = true;
      viewError = '';
      try {
        const { mountRoomView } = await import('./fishbowl/roomView');
        view = await mountRoomView(box, {
          embedded: true,
          profile: name,
          onPopOut: () => api.fishbowlOpen(selected).catch((e) => (message = { text: String(e), error: true })),
        });
        if (selected !== name) view.setProfile(selected);
      } catch (e) {
        box.replaceChildren();
        viewError = String(e instanceof Error ? e.message : e);
      } finally {
        viewLoading = false;
      }
    });
  });

  onDestroy(() => {
    view?.destroy();
    unlistenUpdate.then((u) => u());
    unlistenProgress.then((u) => u());
    clearInterval(timer);
    unlistenRefresh.then((u) => u());
    unlistenStep.then((u) => u());
    unlistenBot.then((u) => u());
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
      deployStep = '';
      refresh();
      deploys = await api.deploys().catch(() => deploys);
    }
  }

  const serverUp = () => act('up', () => api.serverUp(selected));
  const serverDown = () => act('down', () => api.serverDown(selected));
  const deploy = () =>
    act('deploy', async () => {
      const r = await api.deploy(selected);
      const commit = r.git ? ` at ${r.git.commit}${r.git.dirty ? ' (uncommitted changes)' : ''}` : '';
      return `Deployed ${r.modules.length} modules${commit}.`;
    });

  const fmtTick = (ms: number | null | undefined) => (ms == null ? '—' : ms >= 10_000 ? `${(ms / 1000).toFixed(1)} s` : `${Math.round(ms)} ms`);
</script>

<div class="app">
  <header class="top">
    <select bind:value={selected} aria-label="Profile">
      {#each profiles as p (p.name)}
        <option value={p.name}>{p.name} · {p.kind} · {p.url}{p.shard ? ` ${p.shard}` : ''}</option>
      {/each}
    </select>
    <span class="dot {status == null ? '' : status.reachable ? 'ok' : 'fail'}" title={status?.error ?? ''}>
      {status == null ? '…' : status.reachable ? 'up' : 'down'}
    </span>
    {#if loadError}<span class="fail">{loadError}</span>{/if}
    <span class="grow"></span>
    <button onclick={() => api.fishbowlOpen(selected).catch((e) => (message = { text: String(e), error: true }))} disabled={!selected}>
      Fishbowl
    </button>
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
      <div class="sub">{status?.reachable ? `protocol ${status.protocol ?? '?'} · ${status.users ?? '?'} users` : (status?.error ?? '')}</div>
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
    <div class="tile">
      <div class="label">Bucket</div>
      <div class="value">{bucket ?? '—'}</div>
      {#if bucket != null}
        <div class="bar" title="{Math.round(bucket / 100)} %"><div style="width: {Math.min(100, bucket / 100)}%"></div></div>
      {:else}<div class="sub" title={'Bots report it with: console.log(\'@stillsuit \' + JSON.stringify({type: \'stats\', bucket: Game.cpu.bucket}))'}>sent by the bot (stats event)</div>{/if}
    </div>
    <div class="tile">
      <div class="label">Deployed</div>
      {#if deploys[selected]}
        {@const d = deploys[selected]}
        <div class="value mono">{d.git ? d.git.commit : 'no git'}{d.git?.dirty ? '+' : ''}</div>
        <div class="sub">{d.git?.subject ?? ''} · {ago(d.at)}</div>
      {:else}
        <div class="value">—</div>
        <div class="sub">not deployed by STILLSUIT</div>
      {/if}
    </div>
  </div>

  <main>
    <div class="left">
      <div class="view" title="Click into the room view to use its keys (arrows, A, L, M, B)">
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
      {#if message}<p class="message {message.error ? 'fail' : 'ok'}">{message.text}</p>{/if}

      {#if current?.local}
        <section>
          <h2>Local server</h2>
          <div class="row">
            <button onclick={serverUp} disabled={!!busy || status?.reachable}>{busy === 'up' ? 'Starting…' : 'Start'}</button>
            <button onclick={serverDown} disabled={!!busy || !status?.reachable}>{busy === 'down' ? 'Stopping…' : 'Stop'}</button>
          </div>
        </section>
      {/if}

      <section>
        <h2>Deploy</h2>
        <div class="row">
          <button class="primary" onclick={deploy} disabled={!!busy || !current?.can_deploy}>
            {busy === 'deploy' ? 'Deploying…' : `Deploy to ${selected}`}
          </button>
        </div>
        {#if busy === 'deploy' && deployStep}<p class="muted small">{deployStep}</p>{/if}
        {#if current && !current.can_deploy}<p class="muted small">Needs a login and a code folder (Profiles tab).</p>{/if}
        <table>
          <tbody>
            {#each profiles as p (p.name)}
              <tr class:current={p.name === selected}>
                <td>{p.name}</td>
                {#if deploys[p.name]}
                  {@const d = deploys[p.name]}
                  <td class="mono">{d.git?.commit ?? '—'}{d.git?.dirty ? '+' : ''}</td>
                  <td class="muted">{d.branch} · {ago(d.at)}</td>
                {:else}
                  <td class="muted" colspan="2">—</td>
                {/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </section>

      {#if current}<Voice profile={selected} canLogin={current.login} />{/if}

      <Doctor profile={selected} />
    </aside>
  </main>
</div>

<style>
  .app { display: flex; flex-direction: column; height: 100%; gap: 12px; }
  .top { display: flex; align-items: center; gap: 12px; }
  .top select { max-width: 460px; flex: 1; }
  .grow { flex: 1; }
  .update { display: flex; align-items: center; gap: 10px; padding: 8px 12px; border: 1px solid var(--accent); border-radius: 8px; background: var(--panel); flex-wrap: wrap; }
  .update .notes { max-width: 40ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dot { font-size: 12px; color: var(--muted); }
  .dot::before { content: '●'; margin-right: 4px; }
  .dot.ok { color: var(--ok); }
  .dot.fail { color: var(--fail); }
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
  .console-box { flex: 1; min-height: 160px; display: flex; flex-direction: column; }
  .console-box > :global(*) { flex: 1; }
  aside { display: flex; flex-direction: column; gap: 12px; overflow: auto; min-height: 0; }
  aside :global(section) { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h2 { font-size: 14px; margin: 0 0 8px; }
  .row { display: flex; gap: 8px; flex-wrap: wrap; }
  .message { margin: 0; padding: 8px 12px; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; word-break: break-word; white-space: pre-wrap; }
  .small { font-size: 12px; margin: 6px 0 0; }
  table { width: 100%; border-collapse: collapse; margin-top: 10px; font-size: 12.5px; }
  td { padding: 3px 4px; border-top: 1px solid var(--line); }
  tr.current td:first-child { color: var(--accent); }
  .mono { font-family: var(--mono); }
  @media (max-width: 860px) {
    main { grid-template-columns: 1fr; grid-template-rows: minmax(300px, 1fr) auto; }
  }
</style>
