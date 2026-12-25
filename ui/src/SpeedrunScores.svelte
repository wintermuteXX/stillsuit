<script lang="ts">
  // Speedrun → Highscores: every bot's best tick for each room level, and the worldwide ranking.
  import { ago, api, type ScenarioItem } from './api';
  import { commands as ipc, type LevelRow, type TestInfo } from './bindings';
  import LevelTable from './LevelTable.svelte';
  import Results from './Results.svelte';
  import WorldRanking from './WorldRanking.svelte';
  import { shortMod, testRun } from './testRun.svelte';

  let items = $state<ScenarioItem[]>([]);
  let rows = $state<LevelRow[]>([]);
  let chosen = $state('');
  let error = $state('');
  let loaded = $state(false);
  const runs = $derived(items.filter((i) => i.speedrun));
  const item = $derived(runs.find((i) => i.name === chosen) ?? runs[0]);
  api.scenarioList().then((l) => (items = l.filter((i) => i.kind === 'benchmark' && !i.error).sort((a, b) => Number(b.ranked) - Number(a.ranked)))).catch((e) => (error = String(e)));
  // Benchmarks of your own that are no speedrun: this is the only place for their results.
  let tests = $state<TestInfo[]>([]);
  const speedruns = $derived(items.filter((i) => i.speedrun).map((i) => i.name));
  const others = $derived(items.length > 0 && tests.some((t) => t.kind === 'benchmark' && t.results && !speedruns.includes(t.name)));
  ipc.resultsTests().then((l) => (tests = l)).catch(() => {});
  // Every level counts as soon as it is reached.
  $effect(() => {
    void testRun.levels;
    void testRun.finished;
    const name = item?.name;
    if (!name) return;
    ipc.resultsLevels(name).then((r) => {
      rows = r;
      loaded = true;
    }).catch((e) => (error = String(e)));
  });
  /** The mod is worth a word only where it is not the test's own. */
  const other = (r: LevelRow) => r.speedrun_mod && !item?.mods?.includes(r.speedrun_mod);
  const lines = $derived(rows.map((r) => ({
    id: `${r.bot}|${r.label}|${r.version}|${r.speedrun_mod}`, label: r.label, version: r.version, levels: r.levels,
    note: `${ago(r.last)} · ${r.runs} run${r.runs === 1 ? '' : 's'}${other(r) ? ` · ${shortMod(r.speedrun_mod!)}` : ''}`,
  })));
  const best = $derived(rows.flatMap((r) => r.levels.filter((l) => l.rcl === 5).map((l) => ({ ticks: l.tick, label: r.label }))).sort((a, b) => a.ticks - b.ticks)[0]);
</script>

{#if runs.length > 1}
  <label class="pick">Speedrun
    <select value={item?.name} onchange={(e) => (chosen = e.currentTarget.value)}>{#each runs as i (i.path)}<option value={i.name}>{i.name}</option>{/each}</select>
  </label>
{/if}
<div class="rankings">
{#if loaded}
  <div class="card">
    <div class="row"><b class="small">Local ranking</b><span class="muted small">ticks to each room level, best run per bot and version on this computer</span></div>
    {#if rows.length}
      <p class="muted small">Every level counts, also when the run did not get to its goal. Click a bot for its extensions, spawn use, CPU and errors.</p>
      <div class="wide"><LevelTable rows={lines} noted="Last run" /></div>
    {:else}<p class="muted small">No speedrun yet. Every room level a bot reaches will stand here.</p>{/if}
  </div>
{/if}
{#if error}<p class="fail small">{error}</p>{/if}
{#if item?.ranked}<WorldRanking ticks={best?.ticks ?? null} player={best?.label ?? ''} />{/if}
</div>
{#if others}
  <h3>Your own benchmarks</h3>
  <Results kind="benchmark" skip={speedruns} />
{/if}

<style>
  .small { font-size: 12.5px; }
  .pick { display: inline-flex; gap: 6px; align-items: center; font-size: 12.5px; color: var(--muted); }
  .row { display: flex; flex-wrap: wrap; gap: 4px 10px; align-items: baseline; }
  /* Both as wide as the local table needs. */
  .rankings { width: fit-content; min-width: min(760px, 100%); max-width: 100%; }
  /* As the world ranking below (WorldRanking.svelte). */
  .card { margin-top: 12px; padding: 6px 8px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; }
  .card .small { font-size: 12px; margin: 2px 0 0; }
  .wide { overflow-x: auto; }
  h3 { font-size: 14px; margin: 22px 0 8px; }
</style>
