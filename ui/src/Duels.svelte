<script lang="ts">
  // Tests → Duels: two bots on the benchmark server until one has no spawn left (else the higher GCL); they swap
  // start rooms every run. Results also go to Tests → Results.
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { ago, bench, mybots } from './api';
  import { commands as ipc, type DuelResult_Serialize, type DuelSpec_Serialize } from './bindings';

  let duels = $state<DuelSpec_Serialize[]>([]);
  let selected = $state('');
  let results = $state<DuelResult_Serialize[]>([]);
  let choices = $state<{ key: string; label: string }[]>([]);
  let a = $state(localStorage.getItem('stillsuit.duelA') ?? '');
  let b = $state(localStorage.getItem('stillsuit.duelB') ?? '');
  let running = $state(false);
  let busyElsewhere = $state<string | null>(null);
  let log = $state<string[]>([]);
  let msg = $state<{ text: string; error: boolean } | null>(null);

  const spec = $derived(duels.find((d) => d.name === selected));

  async function load() {
    duels = await ipc.duelList().catch(() => []);
    if (!duels.some((d) => d.name === selected)) selected = duels[0]?.name ?? '';
    const [catalogue, own, server] = await Promise.all([bench.bots().catch(() => []), mybots.list().catch(() => []), bench.server().catch(() => null)]);
    choices = [
      ...own.map((x) => ({ key: `mine:${x.name}`, label: `${x.name} (yours${x.git ? `, ${x.git.commit}${x.git.dirty ? '+' : ''}` : ''})` })),
      ...catalogue.filter((x) => x.installed).map((x) => ({ key: `bot:${x.entry.id}`, label: `${x.entry.name} ${x.installed!.version}` })),
    ];
    if (!choices.some((c) => c.key === a)) a = choices[0]?.key ?? '';
    if (!choices.some((c) => c.key === b) || b === a) b = choices.find((c) => c.key !== a)?.key ?? '';
    busyElsewhere = running ? null : (server?.running ?? null);
  }
  load();

  $effect(() => {
    const n = selected;
    if (n) ipc.duelResults(n).then((r) => (results = r)).catch(() => (results = []));
  });
  $effect(() => {
    if (a) localStorage.setItem('stillsuit.duelA', a);
    if (b) localStorage.setItem('stillsuit.duelB', b);
  });

  async function run() {
    if (!selected || !a || !b || a === b) return;
    running = true;
    log = [];
    msg = null;
    try {
      const r = await ipc.duelRun(selected, a, b);
      const head = r.wins_a > r.wins_b ? `${r.a.label} won` : r.wins_b > r.wins_a ? `${r.b.label} won` : 'A draw';
      msg = { text: `${head}: ${r.wins_a}–${r.wins_b}${r.draws ? ` (${r.draws} drawn)` : ''}.`, error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      running = false;
      results = await ipc.duelResults(selected).catch(() => results);
      load();
    }
  }

  const sub = listen<{ topic: string; line: string }>('bench-log', (e) => {
    if (e.payload.topic !== 'duel') return;
    log.push(e.payload.line);
    if (log.length > 16) log.splice(0, log.length - 16);
  });
  onDestroy(() => sub.then((u) => u()));

  const score = (r: DuelResult_Serialize) => `${r.wins_a}–${r.wins_b}${r.draws ? ` · ${r.draws} drawn` : ''}`;
  const runText = (r: DuelResult_Serialize) =>
    r.runs.map((x) => (x.error ? '✘' : x.winner === 'a' ? `A (${x.by}, ${x.ticks})` : x.winner === 'b' ? `B (${x.by}, ${x.ticks})` : `draw (${x.by})`)).join(' · ');
</script>

<div class="duels">
  <section>
    <div class="row">
      <label>Duel
        <select bind:value={selected} disabled={!duels.length}>
          {#each duels as d (d.name)}<option value={d.name}>{d.name}</option>{/each}
        </select>
      </label>
      {#if spec}<span class="muted small">{spec.about} · {spec.runs} run{spec.runs === 1 ? '' : 's'}, sides swap · at most {spec.max_ticks.toLocaleString()} ticks</span>{/if}
    </div>
    <div class="row">
      <label>A <select bind:value={a} disabled={running}>{#each choices as c (c.key)}<option value={c.key}>{c.label}</option>{/each}</select></label>
      <span class="muted">against</span>
      <label>B <select bind:value={b} disabled={running}>{#each choices as c (c.key)}<option value={c.key}>{c.label}</option>{/each}</select></label>
      <button class="primary" onclick={run} disabled={running || !a || !b || a === b || !!busyElsewhere}
        title={a === b ? 'Two different bots' : busyElsewhere ? `${busyElsewhere} runs on the benchmark server` : 'Runs on the benchmark server'}>{running ? 'Running…' : 'Run duel'}</button>
    </div>
    <p class="muted small">On the benchmark server (Settings → Servers → bench), in two start rooms chosen once for this duel. A bot is out when it has
      no spawn left; when the ticks run out, the higher GCL wins. A duel takes thousands of ticks: something to run on the side. Bots come from
      Bots (yours and fetched ones).</p>
    {#if msg}<p class={msg.error ? 'fail' : 'ok'}>{msg.text}</p>{/if}
    {#if log.length}<pre class="log">{log.join('\n')}</pre>{/if}
  </section>

  <section>
    <h3>Results</h3>
    {#if results.length}
      <table>
        <thead><tr><th>When</th><th>A</th><th>B</th><th>Score</th><th>Runs</th></tr></thead>
        <tbody>
          {#each results as r, i (i)}
            <tr>
              <td class="small muted">{ago(r.date)}</td>
              <td class:ok={r.wins_a > r.wins_b}>{r.a.label} <span class="mono small">{r.a.version}</span></td>
              <td class:ok={r.wins_b > r.wins_a}>{r.b.label} <span class="mono small">{r.b.version}</span></td>
              <td>{score(r)}</td>
              <td class="small muted">{runText(r)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}<p class="muted small">No duels run yet.</p>{/if}
  </section>
</div>

<style>
  .duels { display: flex; flex-direction: column; gap: 14px; }
  .row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-bottom: 8px; }
  h3 { font-size: 14px; margin: 0 0 6px; }
  table { border-collapse: collapse; }
  th, td { text-align: left; padding: 3px 12px 3px 0; vertical-align: top; }
  th { font-weight: 600; font-size: 12.5px; color: var(--muted); }
  .small { font-size: 12.5px; }
  .mono { font-family: var(--mono); }
  .log { max-height: 240px; overflow: auto; font-size: 12px; background: var(--panel-2); padding: 6px 8px; border-radius: 4px; }
</style>
