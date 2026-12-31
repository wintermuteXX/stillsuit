<script lang="ts">
  // The Room View tab's top row: server, requests, GCL, CPU. Pointing at a tile (or focusing it) shows the rest.
  import { onDestroy, untrack } from 'svelte';
  import { api, type ProfileView, type RequestUsage, type Status } from './api';
  import { target } from './scope.svelte';
  import { barOf, bars, eta, fmtBig, fmtKb, fmtSpan, fmtTick, lastMinute, shortEndpoint } from './statusTiles';

  let { status, current, cpu, latest, outdated }: {
    status: Status | null;
    current: ProfileView | undefined;
    cpu: { used: number; memory: number } | null;
    latest: string | null;
    outdated: boolean;
  } = $props();

  const BARS = 40;
  const CPU_KEEP = 100;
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

  let cpus = $state<number[]>([]);
  let ticks = $state<number[]>([]);
  let first = $state<{ at: number; points: number } | null>(null);
  $effect(() => {
    name;
    target();
    untrack(() => {
      usage = null;
      cpus = [];
      ticks = [];
      first = null;
      count();
    });
  });
  $effect(() => {
    const c = cpu;
    if (c) untrack(() => (cpus = [...cpus, c.used].slice(-CPU_KEEP)));
  });
  $effect(() => {
    const s = status;
    untrack(() => {
      if (s?.tick_ms != null) ticks = [...ticks, s.tick_ms].slice(-60);
      if (s?.user?.gcl_points != null && !first) first = { at: Date.now(), points: s.user.gcl_points };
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
  const avg = (l: number[]) => l.reduce((a, b) => a + b, 0) / l.length;
  const clock = (t: number) => new Date(t * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
</script>

{#snippet line(k: string, v: string, cls = '')}
  <div class="line"><span class="muted">{k}</span><span class={cls}>{v}</span></div>
{/snippet}

<div class="tiles">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="tile" tabindex="0" role="group" aria-label="Server">
    <div class="label">Server</div>
    <div class="value {status?.reachable ? 'ok' : status ? 'fail' : ''}">{status == null ? '…' : status.reachable ? 'Up' : 'Down'}</div>
    <div class="sub">
      {#if status?.reachable}Tick <b>{fmtTick(status.tick_ms)}</b>{#if outdated}{' · '}<span class="warn">{latest} is out</span>{/if}{:else}{status?.error ?? ''}{/if}
    </div>
    <div class="more">
      {#if status?.error}<p class="fail">{status.error}</p>{/if}
      {@render line('Address', current?.url ?? '—')}
      {@render line('Users', status?.users?.toLocaleString('en') ?? '—')}
      {#if ticks.length > 1}{@render line('Tick, average', fmtTick(avg(ticks)))}{@render line('Tick, shortest to longest', `${fmtTick(Math.min(...ticks))} to ${fmtTick(Math.max(...ticks))}`)}{/if}
      {#if status?.package_version}{@render line('Server package', `v${status.package_version}`, outdated ? 'warn' : '')}{/if}
      {#if outdated}<p class="warn">{latest} is out{current?.managed ? ' (Local server → Update)' : ''}</p>{/if}
      {#if status?.mods.length}{@render line('Mods', status.mods.map((m) => m.replace('screepsmod-', '')).join(', '))}{/if}
    </div>
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="tile requests" tabindex="0" role="group" aria-label="Requests to the server">
    <div class="head">
      <span class="label">Requests <b>{minute} / min</b></span>
      {#if tightest}<span class="sub" class:warn={low}>{shortEndpoint(tightest.endpoint)} {tightest.remaining} of {tightest.limit} left</span>{/if}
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

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="tile" tabindex="0" role="group" aria-label="GCL">
    <div class="label">GCL</div>
    <div class="value">{user?.gcl_level ?? '—'}{#if user?.gcl_progress != null}<span class="muted"> {Math.floor(user.gcl_progress * 100)} %</span>{/if}</div>
    {#if user?.gcl_progress != null}<div class="bar"><div style="width: {user.gcl_progress * 100}%"></div></div>
    {:else}<div class="sub">{status?.login_error ?? (current?.login ? '' : 'no login')}</div>{/if}
    <div class="more right">
      {#if status?.login_error}<p class="fail">{status.login_error}</p>{/if}
      {#if user}
        {@render line('Player', user.username)}
        {#if user.gcl_missing != null}{@render line(`To level ${user.gcl_level! + 1}`, `${fmtBig(user.gcl_missing)} points`)}{/if}
        {@render line('At the present speed', next == null ? 'known after 10 minutes' : `in about ${fmtSpan(next)}`)}
        {#if user.gpl_level != null}{@render line('GPL (power)', `${user.gpl_level}, ${Math.floor((user.gpl_progress ?? 0) * 100)} %`)}{/if}
        {#if user.credits != null}{@render line('Credits', fmtBig(user.credits))}{/if}
      {:else}<p class="muted">Needs a login.</p>{/if}
    </div>
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="tile" tabindex="0" role="group" aria-label="CPU and memory">
    <div class="label">CPU</div>
    <div class="value">{cpu ? cpu.used.toFixed(1) : '—'}<span class="muted"> / {cpuLimit ?? '—'}</span></div>
    <div class="sub">{#if cpu}Memory <b>{fmtKb(cpu.memory)}</b>{:else}from the live console{/if}</div>
    <div class="more right">
      {#if cpus.length}
        {@render line(`Average of ${cpus.length} ticks`, avg(cpus).toFixed(1))}
        {@render line('Highest', Math.max(...cpus).toFixed(1), cpuLimit != null && Math.max(...cpus) > cpuLimit ? 'warn' : '')}
      {/if}
      {#if cpu}{@render line('Memory', `${fmtKb(cpu.memory)} of 2,048 KB (${((cpu.memory / 2_097_152) * 100).toFixed(1)} %)`, cpu.memory > 0.9 * 2_097_152 ? 'warn' : '')}{:else}<p class="muted">Comes with the live console, once a tick.</p>{/if}
      {#if user && Object.keys(user.cpu_shards).length}
        <h4>CPU limit per shard</h4>
        {#each Object.entries(user.cpu_shards) as [s, n]}{@render line(s, String(n))}{/each}
      {/if}
    </div>
  </div>
</div>

<style>
  .tiles { display: grid; grid-template-columns: 1fr 2fr 1fr 1fr; gap: 10px; }
  .tile { position: relative; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; min-width: 0; }
  .tile:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .label { font-size: 11px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--muted); white-space: nowrap; }
  .label b { margin-left: 4px; font-size: 13px; letter-spacing: 0; text-transform: none; color: var(--text); font-variant-numeric: tabular-nums; }
  .value { font-size: 22px; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .value span { margin-left: 6px; font-size: 14px; font-weight: 400; }
  .sub { font-size: 12px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub b { font-weight: 600; color: var(--text); font-variant-numeric: tabular-nums; }
  .ok { color: var(--ok); }
  .warn, .sub.warn { color: var(--warn); }
  .fail { color: var(--fail); }
  .bar { height: 6px; margin-top: 8px; background: var(--panel-2); border-radius: 3px; overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); }
  .requests { display: flex; flex-direction: column; gap: 6px; }
  .head { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; }
  .graph { flex: 1; min-height: 30px; display: flex; align-items: flex-end; gap: 2px; }
  .graph i { flex: 1; min-height: 2px; background: var(--accent); border-radius: 1px 1px 0 0; }
  .graph i.none { background: var(--line); }
  .more { display: none; position: absolute; z-index: 30; top: calc(100% + 4px); left: -1px; min-width: max(100%, 270px); width: max-content; max-width: 420px;
    padding: 10px 12px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; font-size: 12px; pointer-events: none; }
  .more.right { left: auto; right: -1px; }
  .tile:hover > .more, .tile:focus-visible > .more { display: block; }
  .line { display: flex; justify-content: space-between; gap: 18px; padding: 1px 0; }
  .line > span:first-child { flex: none; }
  .line > span:last-child { text-align: right; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  .more h4 { margin: 8px 0 2px; font-size: 11px; font-weight: 600; color: var(--text); }
  .more p { margin: 4px 0; overflow-wrap: anywhere; }
  @media (max-width: 860px) {
    .tiles { grid-template-columns: 1fr 1fr; }
    .tiles > :nth-child(3) > .more { left: -1px; right: auto; }
    .tiles > :nth-child(2) > .more { left: auto; right: -1px; }
  }
</style>
