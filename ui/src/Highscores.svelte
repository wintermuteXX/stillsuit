<script lang="ts">
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { ago, bench, setup, type BenchServer, type BenchView, type BotView, type ProfileDetail, type Score } from './api';

  let benches = $state<BenchView[]>([]);
  let selected = $state('');
  let scores = $state<Score[]>([]);
  let server = $state<BenchServer | null>(null);
  let bots = $state<BotView[]>([]);
  let own = $state<ProfileDetail[]>([]);
  let chosen = $state<Record<string, boolean>>({});
  let log = $state<string[]>([]);
  let running = $state(false);
  let msg = $state<{ text: string; error: boolean } | null>(null);

  const spec = $derived(benches.find((b) => b.spec.name === selected)?.spec);
  const contenders = $derived([
    ...bots.filter((b) => b.installed).map((b) => ({ key: b.entry.id, label: `${b.entry.name} ${b.installed!.version}` })),
    ...own.filter((p) => p.profile.code_dir).map((p) => ({ key: `@profile:${p.name}`, label: `Own code (${p.name})` })),
  ]);

  async function load() {
    benches = await bench.list().catch(() => []);
    if (!benches.some((b) => b.spec.name === selected)) selected = benches[0]?.spec.name ?? '';
    server = await bench.server().catch(() => null);
    bots = await bench.bots().catch(() => []);
    own = await setup.details().catch(() => []);
    running = !!server?.running;
  }

  $effect(() => {
    const n = selected;
    if (n) bench.scores(n).then((s) => (scores = s)).catch(() => (scores = []));
  });

  async function run() {
    const list = Object.entries(chosen).filter(([, v]) => v).map(([k]) => k);
    if (!list.length) return;
    running = true;
    log = [];
    msg = null;
    try {
      const done = await bench.run(selected, list);
      msg = { text: `Done: ${done.map((s) => `${s.label} ${s.median ?? '—'}`).join(', ')}`, error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      running = false;
      scores = await bench.scores(selected).catch(() => scores);
      load();
    }
  }

  async function toggleServer(up: boolean) {
    msg = null;
    try {
      await bench.serverUp(up);
    } catch (e) {
      msg = { text: String(e), error: true };
    }
    load();
  }

  const perRun = (s: Score) => s.runs.map((r) => (r.reached ? String(r.ticks_to[String(s.target_rcl)] ?? '?') : r.error ? '✘' : `–`)).join(' · ');
  const levels = (s: Score) => {
    const best = s.runs.find((r) => r.reached) ?? s.runs[0];
    return best ? Object.entries(best.ticks_to).map(([l, t]) => `RCL ${l}: ${t}`).join(', ') : '';
  };

  const sub = listen<{ topic: string; line: string }>('bench-log', (e) => {
    log.push(`[${e.payload.topic}] ${e.payload.line}`);
    if (log.length > 14) log.splice(0, log.length - 14);
  });
  onDestroy(() => sub.then((u) => u()));
  load();
</script>

<div class="hs">
  <section>
    <div class="row">
      <label>Benchmark
        <select bind:value={selected}>{#each benches as b (b.spec.name)}<option value={b.spec.name}>{b.spec.name} · {b.spec.about}</option>{/each}</select>
      </label>
      {#if spec}<span class="muted small">to RCL {spec.target_rcl} · {spec.runs} run{spec.runs > 1 ? 's' : ''}, median counts · at most {spec.max_ticks} ticks · room {spec.room}</span>{/if}
    </div>

    <table>
      <thead><tr><th>#</th><th>Contender</th><th>Version</th><th class="num">Median ticks</th><th>Runs</th><th>Levels (best run)</th><th>When</th></tr></thead>
      <tbody>
        {#each scores as s, i (s.date + s.label)}
          <tr class:own={s.contender.kind === 'profile'}>
            <td>{s.median != null ? i + 1 : ''}</td>
            <td>{s.label}</td>
            <td class="mono">{s.version}</td>
            <td class="num">{s.median ?? '—'}</td>
            <td class="mono small">{perRun(s)}</td>
            <td class="small muted">{levels(s)}</td>
            <td class="small muted">{ago(s.date)}</td>
          </tr>
        {:else}
          <tr><td colspan="7" class="muted">No results yet.</td></tr>
        {/each}
      </tbody>
    </table>
    <p class="muted small">Ticks, not seconds: the tick speed of the server does not matter. "—": the target was not reached in most runs.
      Your own code is highlighted.</p>
  </section>

  <section>
    <h3>Run</h3>
    <p class="small">
      Benchmark server: {server?.up ? 'running' : 'stopped'} ({server?.url ?? ''})
      {#if server?.up}<button onclick={() => toggleServer(false)} disabled={running}>Stop</button>{:else}<button onclick={() => toggleServer(true)} disabled={running}>Start</button>{/if}
    </p>
    <p class="muted small">A separate server (the server "bench" in Settings → Servers, with its own world, where it is also updated), so your
      play server is never touched. Each run resets the start room; the contender plays alone.</p>
    {#if contenders.length}
      <div class="choices">
        {#each contenders as c (c.key)}<label><input type="checkbox" bind:checked={chosen[c.key]} /> {c.label}</label>{/each}
      </div>
      <button class="primary" onclick={run} disabled={running || !Object.values(chosen).some(Boolean)}>{running ? 'Running…' : 'Run benchmark'}</button>
    {:else}
      <p class="muted small">Get a bot in the Bots tab, or set a code folder for a profile, to have something to measure.</p>
    {/if}
    {#if log.length}<pre class="log">{log.join('\n')}</pre>{/if}
    {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</p>{/if}
  </section>
</div>

<style>
  .hs { display: flex; flex-direction: column; gap: 12px; max-width: 980px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { font-size: 13.5px; margin: 0 0 6px; }
  .row { display: flex; gap: 12px; align-items: flex-end; flex-wrap: wrap; }
  label { display: flex; flex-direction: column; gap: 3px; font-size: 12.5px; color: var(--muted); }
  .small { font-size: 12.5px; margin: 4px 0; }
  table { width: 100%; border-collapse: collapse; margin-top: 10px; font-size: 13px; }
  th { text-align: left; font-weight: 500; color: var(--muted); padding: 3px 6px; }
  td { padding: 4px 6px; border-top: 1px solid var(--line); }
  tr.own td { color: var(--accent); }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .mono { font-family: var(--mono); font-size: 12px; }
  .choices { display: flex; flex-wrap: wrap; gap: 6px 14px; margin: 6px 0 8px; }
  .choices label { flex-direction: row; align-items: center; gap: 6px; color: var(--text); }
  .log { font: 11.5px/1.4 var(--mono); color: var(--muted); background: var(--panel-2); border-radius: 6px; padding: 6px; margin: 8px 0 0; white-space: pre-wrap; max-height: 220px; overflow: auto; }
</style>
