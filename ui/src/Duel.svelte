<script lang="ts">
  // Two bots against each other on the benchmark server. The rules are fixed by the duel (a scenario file).
  import { ago, api, type ScenarioItem, type ScenarioReport } from './api';
  import BenchAbout from './BenchAbout.svelte';
  import RunLog from './RunLog.svelte';
  import TestReport from './TestReport.svelte';
  import { botLabel, busy, loadBots, pickBot, pickOpponent, picks, playedBy, runTest, testRun, verdict } from './testRun.svelte';

  let { profile, onroom, onbots }: { profile: string; onroom: (profile: string, room: string) => void; onbots: () => void } = $props();

  let items = $state<ScenarioItem[]>([]);
  let error = $state('');
  let chosen = $state(localStorage.getItem('stillsuit.test.duel') ?? '');
  const item = $derived(items.find((i) => i.name === chosen) ?? items[0]);
  $effect(() => localStorage.setItem('stillsuit.test.duel', chosen));
  async function load(made?: string) {
    try {
      items = (await api.scenarioList()).filter((i) => i.kind === 'duel' && !i.error);
      if (made) chosen = items.find((i) => i.path === made)?.name ?? chosen;
    } catch (e) {
      error = String(e);
    }
  }
  load();
  loadBots();

  let reports = $state<ScenarioReport[]>([]);
  $effect(() => {
    void testRun.finished;
    const [name, bot] = [item?.name, picks.bot];
    if (!name) return void (reports = []);
    api.scenarioReports(name, bot || null).then((r) => {
      if (item?.name === name && picks.bot === bot) reports = r;
    }).catch((e) => (error = String(e)));
  });
  const last = $derived(reports.at(-1));
  const blocker = $derived(!picks.bot || !picks.opponent ? 'A duel needs two bots' : busy() ? `${busy()} is running` : '');
</script>

<div class="setup">
  <label class="field">Bot A
    <select value={picks.bot} onchange={(e) => pickBot(e.currentTarget.value)} disabled={!picks.choices.length}>
      {#if !picks.choices.length}<option value="">none yet</option>{/if}
      {#each picks.choices as c (c.key)}<option value={c.key}>{c.label}</option>{/each}
    </select>
  </label>
  <label class="field">Bot B
    <select value={picks.opponent} onchange={(e) => pickOpponent(e.currentTarget.value)} disabled={picks.choices.length < 2}>
      {#if picks.choices.length < 2}<option value="">needs a second bot</option>{/if}
      {#each picks.choices as c (c.key)}<option value={c.key}>{c.label}</option>{/each}
    </select>
  </label>
  {#if items.length > 1}
    <label class="field">Rules
      <select value={item?.name} onchange={(e) => (chosen = e.currentTarget.value)}>{#each items as i (i.path)}<option value={i.name}>{i.name}</option>{/each}</select>
    </label>
  {/if}
  <button class="primary" onclick={() => item && runTest(item, { profile, bot: picks.bot, opponent: picks.opponent })} disabled={!item || !!blocker} title={blocker || 'Run on the benchmark server'}>{item && testRun.running === item.name ? 'Running…' : 'Run'}</button>
</div>
{#if picks.choices.length < 2}
  <p class="small"><button class="text" onclick={onbots}>{picks.choices.length ? 'Fetch or add a second bot under Bots' : 'Add your bot under Bots → My bots'}</button></p>
{/if}

{#if item}
  <BenchAbout {item} {items} {onroom} onchanged={load} />
  {#if testRun.error && testRun.errorFor === item.name}<p class="fail small">{testRun.error}</p>{/if}
  {#if testRun.running === item.name}<RunLog />{:else if busy()}<p class="muted small">{busy()} is running; one test at a time.</p>{/if}
  {#if last}
    <p class="result"><b class={last.ok ? 'ok' : 'fail'}>{verdict(last)}</b>
      <span class="muted small">{playedBy(last) ?? ''}{last.opponent ? ` against ${last.opponent.label} ${last.opponent.version}` : ''} · {ago(last.started)}</span></p>
    <TestReport {reports} />
  {:else if picks.bot}<p class="muted small">No duel with {botLabel(picks.bot)} as A yet.</p>{/if}
{/if}
{#if error}<p class="fail small">{error}</p>{/if}

<style>
  .small { font-size: 12px; margin: 4px 0 0; word-break: break-word; }
  .setup { display: flex; gap: 12px; align-items: end; flex-wrap: wrap; background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; padding: 10px; margin: 0 0 8px; }
  .field { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); }
  .field select { color: var(--text); min-width: 130px; }
  .setup .primary { margin-left: auto; min-width: 84px; }
  .text { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; }
  .result { margin: 12px 0 0; display: flex; gap: 10px; align-items: baseline; }
  .result b { font-size: 18px; }
</style>
