<script lang="ts">
  // The Room View tab's top row: the widgets the user chose (WidgetEditor.svelte). Pointing at one (or focusing it) shows
  // the rest.
  import { onDestroy, untrack } from 'svelte';
  import { api, type ProfileView, type RequestUsage, type Status, type Widget } from './api';
  import { target } from './scope.svelte';
  import { average, barOf, bars, eta, fmtBig, fmtKb, fmtSpan, fmtTick, lastMinute, line as linePoints, MAX_TICKS, shortEndpoint } from './statusTiles';

  let { widgets, status, current, cpu, latest, outdated }: {
    widgets: Widget[];
    status: Status | null;
    current: ProfileView | undefined;
    cpu: { used: number; memory: number } | null;
    latest: string | null;
    outdated: boolean;
  } = $props();

  const BARS = 40;
  const name = $derived(current?.name ?? '');

  // Counted in the app: asking for it costs the server nothing.
  let usage = $state<RequestUsage | null>(null);
  let now = $state(Date.now());
  async function count() {
    if (!name || document.hidden) return;
    const asked = name;
    const u = await api.requestUsage(asked).catch(() => null);
    if (asked !== name) return;
    usage = u;
    now = Date.now();
  }
  const timer = setInterval(count, 2000);
  onDestroy(() => clearInterval(timer));

  // Every tick since the profile was picked, at most as many as a widget may look back.
  let cpus = $state<number[]>([]);
  let mems = $state<number[]>([]);
  let ticks = $state<number[]>([]);
  let first = $state<{ at: number; points: number } | null>(null);
  let credits0 = $state<{ at: number; credits: number } | null>(null);
  $effect(() => {
    name;
    target();
    untrack(() => {
      usage = null;
      cpus = [];
      mems = [];
      credits0 = null;
      ticks = [];
      first = null;
      count();
    });
  });
  $effect(() => {
    const c = cpu;
    if (!c) return;
    untrack(() => {
      cpus = [...cpus, c.used].slice(-MAX_TICKS);
      mems = [...mems, c.memory].slice(-MAX_TICKS);
    });
  });
  $effect(() => {
    const s = status;
    untrack(() => {
      if (s?.tick_ms != null) ticks = [...ticks, s.tick_ms].slice(-60);
      if (s?.user?.gcl_points != null && !first) first = { at: Date.now(), points: s.user.gcl_points };
      if (s?.user?.credits != null && !credits0) credits0 = { at: Date.now(), credits: s.user.credits };
    });
  });

  const user = $derived(status?.user);
  const bar = $derived(barOf(status?.tick_ms));
  const graph = $derived(bars(usage?.ages ?? [], bar.ms, BARS, now));
  // A quiet server does not fill the graph with a single request.
  const top = $derived(Math.max(5, ...graph));
  const minute = $derived(lastMinute(usage?.ages ?? []));
  const barText = $derived(bar.ticks == null ? `${bar.ms / 1000} s` : bar.ticks === 1 ? '1 tick' : `${bar.ticks} ticks`);
  const limits = $derived((usage?.limits ?? []).filter((l) => l.limit != null && l.remaining != null));
  const tightest = $derived(limits[0]);
  const low = $derived(!!tightest && tightest.remaining! <= tightest.limit! * 0.25);
  const others = $derived(limits.filter((l) => l.others > 0));
  // On the MMO each shard has its share of the CPU.
  const cpuLimit = $derived(user?.cpu_shards[target() ?? ''] ?? user?.cpu);
  const next = $derived(eta(first, now, user?.gcl_points, user?.gcl_missing));
  const gained = $derived(credits0 && user?.credits != null ? user.credits - credits0.credits : 0);
  const ITEMS = [['pixel', 'Pixels'], ['cpuUnlock', 'CPU unlocks'], ['accessKey', 'Access keys']];
  const MEMORY_MAX = 2_097_152;
  /** The box with the rest opens towards the middle of the window, so it is never cut off. */
  function side(e: Event) {
    const t = e.currentTarget as HTMLElement;
    const r = t.getBoundingClientRect();
    t.classList.toggle('to-left', r.left + r.width / 2 > innerWidth / 2 + 105); // the sidebar is 210 wide
  }
  const clock = (t: number) => new Date(t * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
</script>

{#snippet line(k: string, v: string, cls = '')}
  <div class="line"><span class="muted">{k}</span><span class={cls}>{v}</span></div>
{/snippet}

{#snippet needsLogin()}<div class="sub">{status?.login_error ?? (current?.login ? '' : 'no login')}</div>{/snippet}

<!-- CPU or memory over the last ticks, as the widget says. -->
{#snippet series(w: Widget, label: string, all: number[], fmt: (v: number) => string, limit: number | null | undefined)}
  {@const l = all.slice(-w.ticks)}
  {@const last = all.at(-1)}
  {@const max = Math.max(...l)}
  {@const min = Math.min(...l)}
  <div class="head">
    <span class="label">{label}{#if w.view === 'graph'} <b>{last == null ? '—' : fmt(last)}</b>{/if}</span>
    {#if w.view === 'graph' && l.length > 1}<span class="sub">avg {fmt(average(l))}</span>{/if}
  </div>
  {#if w.view === 'graph'}
    <!-- CPU from 0; memory hardly moves against its size, so between its lowest and highest. -->
    {@const low = w.kind === 'cpu' ? 0 : min - (max - min || 1) * 0.1}
    {@const high = w.kind === 'cpu' ? max * 1.1 || 1 : max + (max - min || 1) * 0.1}
    <div class="graph" role="img" aria-label="{label} of the last {l.length} ticks">
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        {#if limit && limit < high}<line class="limit" x1="0" x2="100" y1={100 - (limit / high) * 100} y2={100 - (limit / high) * 100} />{/if}
        {#if l.length > 1}<polyline points={linePoints(l, w.ticks, low, high)} />{/if}
      </svg>
    </div>
  {:else}
    {@const v = w.view === 'average' ? (l.length ? average(l) : null) : last}
    <div class="value">{v == null ? '—' : fmt(v)}{#if limit}<span class="muted"> / {limit}</span>{/if}</div>
    <div class="sub">{#if v == null}from the live console{:else if w.view === 'average'}average of {l.length} ticks{:else if l.length > 1}avg {fmt(average(l))}{/if}</div>
  {/if}
{/snippet}
{#snippet seriesMore(w: Widget, l: number[], fmt: (v: number) => string, limit: number | null | undefined)}
  {#if l.length}
    {@render line('Now', fmt(l.at(-1)!))}
    {@render line(`Average of ${l.length} ticks`, fmt(average(l)))}
    {@render line('Highest', fmt(Math.max(...l)), limit != null && Math.max(...l) > limit ? 'warn' : '')}
    {@render line('Lowest', fmt(Math.min(...l)))}
    {#if l.length < w.ticks && w.view !== 'now'}<p class="muted">Looks back {w.ticks} ticks; counted since this profile was picked.</p>{/if}
  {:else}<p class="muted">Comes with the live console, once a tick.</p>{/if}
{/snippet}

<div class="tiles">
  {#each widgets as w, i (i)}
    {#if w.kind === 'server'}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="tile" tabindex="0" onpointerenter={side} onfocusin={side} role="group" aria-label="Server">
      <div class="label">Server</div>
      <div class="value {status?.reachable ? 'ok' : status ? 'fail' : ''}">{status == null ? '…' : status.reachable ? 'Up' : 'Down'}</div>
      <div class="sub">
        {#if status?.reachable}Tick <b>{fmtTick(status.tick_ms)}</b>{#if outdated}{' · '}<span class="warn">{latest} is out</span>{/if}{:else}{status?.error ?? ''}{/if}
      </div>
      <div class="more">
        {#if status?.error}<p class="fail">{status.error}</p>{/if}
        {@render line('Address', current?.url ?? '—')}
        {@render line('Users', status?.users?.toLocaleString('en') ?? '—')}
        {#if ticks.length > 1}{@render line('Tick, average', fmtTick(average(ticks)))}{@render line('Tick, shortest to longest', `${fmtTick(Math.min(...ticks))} to ${fmtTick(Math.max(...ticks))}`)}{/if}
        {#if status?.package_version}{@render line('Server package', `v${status.package_version}`, outdated ? 'warn' : '')}{/if}
        {#if outdated}<p class="warn">{latest} is out{current?.managed ? ' (Local server → Update)' : ''}</p>{/if}
        {#if status?.mods.length}{@render line('Mods', status.mods.map((m) => m.replace('screepsmod-', '')).join(', '))}{/if}
      </div>
    </div>
    {:else if w.kind === 'requests'}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="tile wide" tabindex="0" onpointerenter={side} onfocusin={side} role="group" aria-label="Requests to the server">
      <div class="head">
        <span class="label">Requests <b>{minute} / min</b></span>
        {#if tightest}<span class="sub" class:warn={low}>{shortEndpoint(tightest.endpoint)} {tightest.remaining}/{tightest.limit} left</span>{/if}
      </div>
      <div class="graph" role="img" aria-label="{minute} requests in the last minute">
        {#each graph as n}<i class:none={n === 0} style:height="{(n / top) * 100}%"></i>{/each}
      </div>
      <div class="more">
        {@render line('Last minute', usage?.pace ? `${minute} (STILLSUIT stops at ${usage.pace})` : String(minute))}
        {@render line('Last 10 minutes', String(usage?.ages.length ?? 0))}
        {#if usage?.refused}{@render line('Turned down by the server', String(usage.refused), 'fail')}{/if}
        {@render line('One bar', `${barText}, the highest ${Math.max(...graph)}`)}
        {#if usage?.endpoints.length}
          <h4>Last minute, by what was asked</h4>
          {#each usage.endpoints.slice(0, 6) as [e, n]}{@render line(shortEndpoint(e), String(n))}{/each}
        {/if}
        {#if limits.length}
          <h4>The server's limits</h4>
          {#each limits.slice(0, 6) as l}{@render line(shortEndpoint(l.endpoint), `${l.remaining} of ${l.limit} left until ${clock(l.reset!)}`, l.remaining! <= l.limit! * 0.25 ? 'warn' : '')}{/each}
        {/if}
        {#each others as l}<p class="warn">{l.others} of the {shortEndpoint(l.endpoint)} requests came from another program with the same login.</p>{/each}
      </div>
    </div>
    {:else if w.kind === 'gcl'}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="tile" tabindex="0" onpointerenter={side} onfocusin={side} role="group" aria-label="GCL">
      <div class="label">GCL</div>
      <div class="value">{user?.gcl_level ?? '—'}{#if user?.gcl_progress != null}<span class="muted"> {Math.floor(user.gcl_progress * 100)} %</span>{/if}</div>
      {#if user?.gcl_progress != null}<div class="bar"><div style="width: {user.gcl_progress * 100}%"></div></div>
      {:else}<div class="sub">{status?.login_error ?? (current?.login ? '' : 'no login')}</div>{/if}
      <div class="more">
        {#if status?.login_error}<p class="fail">{status.login_error}</p>{/if}
        {#if user}
          {@render line('Player', user.username)}
          {#if user.gcl_missing != null}{@render line(`To level ${user.gcl_level! + 1}`, `${fmtBig(user.gcl_missing)} points`)}{/if}
          {@render line('At the present speed', next == null ? 'known after 10 minutes' : `in about ${fmtSpan(next)}`)}
        {:else}<p class="muted">Needs a login.</p>{/if}
      </div>
    </div>
    {:else if w.kind === 'gpl'}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="tile" tabindex="0" onpointerenter={side} onfocusin={side} role="group" aria-label="GPL">
        <div class="label">GPL</div>
        <div class="value">{user?.gpl_level ?? '—'}{#if user?.gpl_progress != null}<span class="muted"> {Math.floor(user.gpl_progress * 100)} %</span>{/if}</div>
        {#if user?.gpl_progress != null}<div class="bar"><div style="width: {user.gpl_progress * 100}%"></div></div>
        {:else if !user}{@render needsLogin()}{/if}
        <div class="more">
          {#if user?.gpl_level != null}
            {@render line('Global power level', String(user.gpl_level))}
            {@render line(`To level ${user.gpl_level + 1}`, `${fmtBig(1000 * (2 * user.gpl_level + 1) * (1 - (user.gpl_progress ?? 0)))} power`)}
          {:else}<p class="muted">{user ? 'This server does not tell.' : 'Needs a login.'}</p>{/if}
        </div>
      </div>
    {:else if w.kind === 'credits'}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="tile" tabindex="0" onpointerenter={side} onfocusin={side} role="group" aria-label="Credits">
        <div class="label">Credits</div>
        <div class="value">{user?.credits != null ? fmtBig(user.credits) : '—'}</div>
        {#if user && credits0}<div class="sub"><b class={gained > 0 ? 'ok' : gained < 0 ? 'warn' : ''}>{gained > 0 ? '+' : gained < 0 ? '−' : '±'}{fmtBig(Math.abs(gained))}</b> since {clock(credits0.at / 1000)}</div>
        {:else if !user}{@render needsLogin()}{/if}
        <div class="more">
          {#if user?.credits != null}{@render line('Credits', user.credits.toLocaleString('en', { maximumFractionDigits: 0 }))}
          {:else}<p class="muted">{user ? 'This server does not tell.' : 'Needs a login.'}</p>{/if}
        </div>
      </div>
    {:else if w.kind === 'items'}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="tile items" tabindex="0" onpointerenter={side} onfocusin={side} role="group" aria-label="Pixels, CPU unlocks and access keys">
        {#each ITEMS as [k, label]}<div class="line"><span class="muted">{label}</span><b>{current?.kind === 'mmo' && user ? fmtBig(user.resources[k] ?? 0) : '—'}</b></div>{/each}
        <div class="more">
          {#if current?.kind !== 'mmo'}<p class="muted">Only on the official server.</p>
          {:else if !user}<p class="muted">Needs a login.</p>
          {:else}{#each ITEMS as [k, label]}{@render line(label, (user.resources[k] ?? 0).toLocaleString('en'))}{/each}{/if}
        </div>
      </div>
    {:else if w.kind === 'cpu'}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="tile" class:wide={w.view === 'graph'} tabindex="0" onpointerenter={side} onfocusin={side} role="group" aria-label="CPU">
        {@render series(w, 'CPU', cpus, (v) => v.toFixed(1), cpuLimit)}
        <div class="more">
          {@render seriesMore(w, cpus.slice(-w.ticks), (v) => v.toFixed(1), cpuLimit)}
          {#if cpuLimit != null}{@render line('Limit', String(cpuLimit))}{/if}
          {#if user && Object.keys(user.cpu_shards).length}
            <h4>CPU limit per shard</h4>
            {#each Object.entries(user.cpu_shards) as [s, n]}{@render line(s, String(n))}{/each}
          {/if}
        </div>
      </div>
    {:else if w.kind === 'memory'}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="tile" class:wide={w.view === 'graph'} tabindex="0" onpointerenter={side} onfocusin={side} role="group" aria-label="Memory">
        {@render series(w, 'Memory', mems, fmtKb, null)}
        <div class="more">
          {@render seriesMore(w, mems.slice(-w.ticks), fmtKb, 0.9 * MEMORY_MAX)}
          {#if mems.length}{@render line('Of 2,048 KB', `${((mems.at(-1)! / MEMORY_MAX) * 100).toFixed(1)} %`, mems.at(-1)! > 0.9 * MEMORY_MAX ? 'warn' : '')}{/if}
        </div>
      </div>
    {/if}
  {/each}
</div>

<style>
  /* As many columns as fit; the usual widgets fill one row of the smallest window. A graph takes two. */
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(114px, 1fr)); gap: 8px; }
  .tile { position: relative; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 7px 11px 8px; min-width: 0; }
  .tile.wide { grid-column: span 2; display: flex; flex-direction: column; gap: 6px; }
  .tile:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .label { font-size: 11px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--muted); white-space: nowrap; }
  .label b { margin-left: 4px; font-size: 13px; letter-spacing: 0; text-transform: none; color: var(--text); font-variant-numeric: tabular-nums; }
  .value { font-size: 20px; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .value span { margin-left: 4px; font-size: 13px; font-weight: 400; }
  .sub { font-size: 12px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub b { font-weight: 600; color: var(--text); font-variant-numeric: tabular-nums; }
  .ok { color: var(--ok); }
  .warn, .sub.warn { color: var(--warn); }
  .fail { color: var(--fail); }
  .bar { height: 6px; margin-top: 8px; background: var(--panel-2); border-radius: 3px; overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); }
  .items { display: flex; flex-direction: column; justify-content: center; font-size: 12px; white-space: nowrap; }
  .items b { font-variant-numeric: tabular-nums; }
  .head { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; }
  .graph { flex: 1; min-height: 30px; display: flex; align-items: flex-end; gap: 2px; }
  .graph svg { width: 100%; height: 100%; min-height: 30px; max-height: 44px; overflow: visible; }
  .graph polyline { fill: none; stroke: var(--accent); stroke-width: 1.5; vector-effect: non-scaling-stroke; stroke-linejoin: round; }
  .graph .limit { stroke: var(--fail); stroke-width: 1; stroke-dasharray: 4 3; vector-effect: non-scaling-stroke; }
  .graph i { flex: 1; min-height: 2px; background: var(--accent); border-radius: 1px 1px 0 0; }
  .graph i.none { background: var(--line); }
  .more { display: none; position: absolute; z-index: 30; top: calc(100% + 4px); left: -1px; min-width: max(100%, 270px); width: max-content; max-width: 420px;
    padding: 10px 12px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; font-size: 12px; pointer-events: none; }
  .tile:global(.to-left) > .more { left: auto; right: -1px; }
  .tile:hover > .more, .tile:focus-visible > .more { display: block; }
  .line { display: flex; justify-content: space-between; gap: 18px; padding: 1px 0; }
  .line > span:first-child { flex: none; }
  .line > span:last-child { text-align: right; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  .more h4 { margin: 8px 0 2px; font-size: 11px; font-weight: 600; color: var(--text); }
  .more p { margin: 4px 0; overflow-wrap: anywhere; }
</style>
