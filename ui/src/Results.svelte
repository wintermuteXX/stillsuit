<script lang="ts">
  // The highscores of one kind of test (scenarios, duels), always tied to the bot (and version) that played.
  // By test: bots and versions ranked, and the history. By bot: its tests over its recent versions.
  import { ago } from './api';
  import { testRun } from './testRun.svelte';
  import { commands as ipc, type BotSeen, type ResultBoard_Serialize, type ResultMatrix_Serialize, type TestInfo, type TestKind } from './bindings';

  /** `skip`: tests that have their own place (the speedruns). */
  let { kind, skip = [] }: { kind: TestKind; skip?: string[] } = $props();
  const own = (() => kind)();

  let view = $state<'bot' | 'test'>((localStorage.getItem('stillsuit.scoresView') as 'bot' | 'test') ?? 'test');
  $effect(() => localStorage.setItem('stillsuit.scoresView', view));

  let bots = $state<BotSeen[]>([]);
  let all = $state<TestInfo[]>([]);
  const tests = $derived(all.filter((t) => t.kind === kind && !skip.includes(t.name)));
  let bot = $state(localStorage.getItem('stillsuit.resultsBot') ?? '');
  let test = $state(localStorage.getItem(`stillsuit.scoresTest.${own}`) ?? '');
  let matrix = $state<ResultMatrix_Serialize | null>(null);
  let board = $state<ResultBoard_Serialize | null>(null);
  let error = $state('');

  const testKey = (t: { kind: TestKind; name: string }) => `${t.kind}:${t.name}`;
  const parseKey = (k: string) => {
    const i = k.indexOf(':');
    return { kind: k.slice(0, i) as TestKind, name: k.slice(i + 1) };
  };

  async function load() {
    try {
      const [b, t] = await Promise.all([ipc.resultsBots(kind), ipc.resultsTests()]);
      bots = b;
      all = t;
      if (!bots.some((b) => b.bot === bot)) bot = bots[0]?.bot ?? '';
      if (!tests.some((t) => testKey(t) === test)) test = tests.find((t) => t.results > 0) ? testKey(tests.find((t) => t.results > 0)!) : tests[0] ? testKey(tests[0]) : '';
    } catch (e) {
      error = String(e);
    }
  }
  // Again after every run.
  $effect(() => {
    void testRun.finished;
    load();
  });

  $effect(() => {
    const b = bot;
    void testRun.finished;
    if (!b) return void (matrix = null);
    localStorage.setItem('stillsuit.resultsBot', b);
    ipc.resultsMatrix(b, kind).then((m) => (matrix = m)).catch((e) => (error = String(e)));
  });
  $effect(() => {
    const t = test;
    if (!t) return void (board = null);
    localStorage.setItem(`stillsuit.scoresTest.${own}`, t);
    void testRun.finished;
    const { name } = parseKey(t);
    ipc.resultsBoard(name).then((b) => (board = b)).catch((e) => (error = String(e)));
  });

  /** What the bot played; benchmarks: only those listed (not the speedruns, nor tests that are gone). */
  const played = $derived((matrix?.rows ?? []).filter((r) => kind !== 'benchmark' || tests.some((t) => t.name === r.test)));
  const current = $derived(tests.find((t) => testKey(t) === test));
  const showTest = (kind: TestKind, name: string) => {
    test = `${kind}:${name}`;
    view = 'test';
  };
  const showBot = (b: string | null) => {
    if (!b) return;
    bot = b;
    view = 'bot';
  };
  // A test's value: ticks until its stop check held unless the scenario counts something else (`score`).
  const ticks = (v: number | null) => (v == null ? '' : Number.isInteger(v) ? v.toLocaleString() : v.toFixed(2));
  const rate = (passed: number, runs: number) => (runs === 1 ? (passed ? 'PASS' : 'FAIL') : `${passed}/${runs}`);
</script>

<div class="results">
  <div class="head">
    <div class="parts" role="tablist" aria-label="Results by">
      <button role="tab" aria-selected={view === 'test'} class:active={view === 'test'} onclick={() => (view = 'test')}>By {kind}</button>
      <button role="tab" aria-selected={view === 'bot'} class:active={view === 'bot'} onclick={() => (view = 'bot')}>By bot</button>
    </div>
    {#if view === 'bot'}
      <label>Bot
        <select bind:value={bot} disabled={!bots.length}>
          {#if !bots.length}<option value="">none tested yet</option>{/if}
          {#each bots as b (b.bot)}<option value={b.bot}>{b.label} ({b.bot.startsWith('mine:') ? 'yours' : 'catalogue'}, {b.results} result{b.results === 1 ? '' : 's'})</option>{/each}
        </select>
      </label>
    {:else}
      <label>{kind.charAt(0).toUpperCase() + kind.slice(1)}
        <select bind:value={test} disabled={!tests.length}>
          {#each tests as t (testKey(t))}<option value={testKey(t)}>{t.name} ({t.results || 'not run yet'})</option>{/each}
        </select>
      </label>
    {/if}
    <button class="small" onclick={load}>Refresh</button>
  </div>
  {#if error}<p class="fail small">{error}</p>{/if}

  {#if view === 'bot'}
    <p class="muted small">Every {kind} this bot played, over its newest versions (the git commit of yours, the version of
      a catalogue bot). A cell: PASS/FAIL, or passed/runs when it ran more than once; and its value where one counts (by default the ticks until the scenario's goal held; lower is better unless the scenario says otherwise).</p>
    {#if matrix && played.length}
      <table>
        <thead><tr><th>Test</th>{#each matrix.versions as v, i (v)}<th class="mono">{v}{i === 0 ? ' (newest)' : ''}</th>{/each}</tr></thead>
        <tbody>
          {#each played as r (r.kind + r.test)}
            <tr>
              <td><button class="link" onclick={() => showTest(r.kind, r.test)} title="Its board and history">{r.test}</button></td>
              {#each r.cells as c, i (i)}
                <td class={c ? (c.last_ok ? 'ok' : 'fail') : 'muted'}>
                  {#if c}{rate(c.passed, c.runs)}{#if c.best != null}<div class="small">{ticks(c.best)}</div>{/if}{:else}—{/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    {:else if bots.length}<p class="muted small">No results for this bot.</p>
    {:else}<p class="muted small">No results yet.</p>{/if}
  {:else}
    {#if current}<p class="muted small">{current.about || current.name} {current.with_bot ? '' : ' · no bot plays: test code only'}</p>{/if}
    {#if board && board.rows.length}
      <h3>Board</h3>
      <table>
        <thead><tr><th>#</th><th>Bot</th><th>Version</th><th>{current?.kind === 'duel' ? 'Won' : 'Passed'}</th><th>Best</th><th>Last</th></tr></thead>
        <tbody>
          {#each board.rows as r, i (`${r.bot}|${r.label}|${r.version}`)}
            <tr>
              <td class="muted">{i + 1}</td>
              <td>{#if r.bot}<button class="link" onclick={() => showBot(r.bot)} title="All its results">{r.label}</button>{:else}{r.label}{/if}</td>
              <td class="mono small">{r.version || '—'}</td>
              <td class={r.passed === r.runs ? 'ok' : r.passed ? 'warn' : 'fail'}>{r.passed}/{r.runs}</td>
              <td>{ticks(r.best) || '—'}</td>
              <td class="small muted" title={r.last.note}>{ago(r.last.date)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      <h3>History</h3>
      <table>
        <tbody>
          {#each board.history.slice(0, 40) as e, i (i)}
            <tr>
              <td class="small muted">{ago(e.date)}</td>
              <td>{e.label} <span class="mono small">{e.version}</span></td>
              <td class={e.ok ? 'ok' : 'fail'}>{e.kind === 'duel' ? (e.ok ? 'WON' : 'NOT WON') : e.ok ? 'PASS' : 'FAIL'}</td>
              <td>{ticks(e.value)}</td>
              <td class="small muted">{e.note}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if board.history.length > 40}<p class="muted small">The 40 newest of {board.history.length}.</p>{/if}
    {:else if test}<p class="muted small">Not run yet.</p>{/if}
  {/if}
</div>

<style>
  .results { display: flex; flex-direction: column; gap: 10px; }
  .head { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  .parts { display: flex; gap: 4px; }
  .parts button { background: none; border: 1px solid var(--line); padding: 3px 10px; }
  .parts button.active { border-color: var(--accent); background: var(--panel-2); color: var(--accent); }
  h3 { font-size: 14px; margin: 8px 0 0; }
  table { border-collapse: collapse; }
  th, td { text-align: left; padding: 3px 10px 3px 0; vertical-align: top; }
  th { font-weight: 600; font-size: 12.5px; color: var(--muted); }
  .small { font-size: 12.5px; }
  .mono { font-family: var(--mono); }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; text-decoration: underline; }
</style>
