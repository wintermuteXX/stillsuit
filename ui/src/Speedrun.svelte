<script lang="ts">
  // How many ticks a bot needs from a fresh respawn to a room level, on the benchmark server. One bot, or several one
  // after another. Every level reached goes into the highscores.
  import { ago, api, servers, type ScenarioItem, type ScenarioReport } from './api';
  import BenchAbout from './BenchAbout.svelte';
  import LevelTable from './LevelTable.svelte';
  import RunLog from './RunLog.svelte';
  import TestReport from './TestReport.svelte';
  import { botLabel, busy, isSpeedrunMod, loadBots, num, picks, playedBy, runSeries, series, splitsOf, testRun, verdict } from './testRun.svelte';

  let { profile, onroom, onbots }: { profile: string; onroom: (profile: string, room: string) => void; onbots: () => void } = $props();

  let items = $state<ScenarioItem[]>([]);
  let error = $state('');
  let chosen = $state(localStorage.getItem('stillsuit.test.benchmark') ?? '');
  const item = $derived(items.find((i) => i.name === chosen) ?? items[0]);
  $effect(() => localStorage.setItem('stillsuit.test.benchmark', chosen));
  async function load(made?: string) {
    try {
      // The ranked speedrun first, then as listed.
      items = (await api.scenarioList()).filter((i) => i.kind === 'benchmark' && !i.error).sort((a, b) => Number(b.ranked) - Number(a.ranked));
      if (made) chosen = items.find((i) => i.path === made)?.name ?? chosen;
    } catch (e) {
      error = String(e);
    }
  }
  load();

  // The bots that play, in the order they were picked.
  let bots = $state<string[]>(JSON.parse(localStorage.getItem('stillsuit.speedrunBots') ?? '[]'));
  loadBots().then(() => {
    bots = bots.filter((k) => picks.choices.some((c) => c.key === k));
    if (!bots.length && picks.bot) bots = [picks.bot];
  });
  $effect(() => localStorage.setItem('stillsuit.speedrunBots', JSON.stringify(bots)));
  const toggle = (key: string) => (bots = bots.includes(key) ? bots.filter((k) => k !== key) : [...bots, key]);

  // The goal: the test names a level; another one can be picked. The ticks a run may take go with it (as in the core).
  const GOAL_TICKS: Record<number, number> = { 2: 5_000, 3: 20_000, 4: 40_000, 5: 80_000, 6: 200_000, 7: 500_000, 8: 1_200_000 };
  let picked = $state(Number(localStorage.getItem('stillsuit.speedrunGoal')) || 0);
  $effect(() => localStorage.setItem('stillsuit.speedrunGoal', String(picked)));
  const goal = $derived(item?.goal ? picked || item.goal : null);
  const ticks = $derived(!item ? 0 : goal && goal !== item.goal ? GOAL_TICKS[goal] : item.ticks);

  // The speedrun mod: the test names one; another one can take its place.
  let mods = $state<{ name: string; needs: string | null }[]>([]);
  servers.modChoices().then((m) => (mods = m.filter((x) => isSpeedrunMod(x.name)))).catch(() => {});
  let mod = $state(localStorage.getItem('stillsuit.speedrunMod') ?? '');
  const named = $derived(item?.mods?.find(isSpeedrunMod));
  const playedMod = $derived(mods.some((m) => m.name === mod) ? mod : named ?? '');
  const needs = $derived(playedMod === named ? null : mods.find((m) => m.name === playedMod)?.needs);
  function pickMod(m: string) {
    mod = m === named ? '' : m;
    localStorage.setItem('stillsuit.speedrunMod', mod);
  }

  const blocker = $derived(!bots.length ? 'Pick a bot first' : busy() ? `${busy()} is running` : '');
  const run = () => item && runSeries(item, bots, { profile, goal, speedrunMod: named && playedMod !== named ? playedMod : null });

  // The last runs of the bots picked.
  let reports = $state<Record<string, ScenarioReport[]>>({});
  $effect(() => {
    void testRun.finished;
    const [name, keys] = [item?.name, [...bots]];
    if (!name) return;
    Promise.all(keys.map(async (k) => [k, await api.scenarioReports(name, k)] as const)).then((r) => {
      if (item?.name === name) reports = Object.fromEntries(r);
    }).catch((e) => (error = String(e)));
  });
  const only = $derived(bots.length === 1 ? reports[bots[0]] ?? [] : []);
  const last = $derived(only.at(-1));
  const headline = (r: ScenarioReport) => {
    const top = splitsOf(r).at(-1);
    return top ? `RCL ${top.rcl} at ${num(top.tick)}` : r.value != null ? num(r.value) : verdict(r);
  };
  const side = $derived(bots.flatMap((k) => {
    const r = reports[k]?.at(-1);
    return r ? [{ id: k, label: r.played?.label ?? botLabel(k), version: r.played?.version ?? '', levels: splitsOf(r), note: `${ago(r.started)}${r.ok ? '' : ` · ${r.error ?? r.ended_by}`}` }] : [];
  }));
  const SIGN = { waiting: '·', running: '▶', done: '✔', failed: '✘', stopped: '■' };
</script>

<div class="setup">
  <div class="field bots" role="group" aria-label="Bots">
    <span>{picks.choices.length > 1 ? 'Bots (several play one after another)' : 'Bot'}</span>
    <div class="chips">
      {#each picks.choices as c (c.key)}
        {@const i = bots.indexOf(c.key)}
        <button class="chip" class:on={i >= 0} aria-pressed={i >= 0} disabled={series.active} onclick={() => toggle(c.key)}>{#if i >= 0 && bots.length > 1}<b>{i + 1}</b>{/if}{c.label}</button>
      {:else}<button class="text" onclick={onbots}>Add your bot under Bots → My bots</button>{/each}
    </div>
  </div>
  <div class="line">
    {#if items.length > 1}
      <label class="field">Test
        <select value={item?.name} onchange={(e) => (chosen = e.currentTarget.value)}>{#each items as i (i.path)}<option value={i.name}>{i.name}</option>{/each}</select>
      </label>
    {/if}
    {#if goal}
      <label class="field">Goal
        <select value={goal} onchange={(e) => (picked = Number(e.currentTarget.value))}>
          {#each [2, 3, 4, 5, 6, 7, 8] as l (l)}<option value={l}>RCL {l}{l === 5 && item?.ranked ? ' (world ranking)' : ''}</option>{/each}
        </select>
      </label>
    {/if}
    {#if named && mods.length}
      <label class="field" title="Sets the server up for a speedrun: no invaders, no strongholds, no NPC bots. Another one is installed before the run, which restarts the benchmark server (minutes).">Mod
        <select value={playedMod} onchange={(e) => pickMod(e.currentTarget.value)}>
          {#if !mods.some((m) => m.name === named)}<option value={named}>{named}</option>{/if}
          {#each mods as m (m.name)}<option value={m.name}>{m.name}{m.name === named ? ' (usual)' : ''}</option>{/each}
        </select>
      </label>
    {/if}
    <button class="primary" onclick={run} disabled={!item || !!blocker} title={blocker || 'Run on the benchmark server'}>{item && busy() === item.name ? 'Running…' : bots.length > 1 ? `Run ${bots.length} bots` : 'Run'}</button>
  </div>
</div>
{#if needs}<p class="warn small">{playedMod}: {needs}.</p>{/if}

{#if item}
  <BenchAbout {item} {items} {ticks} {onroom} onchanged={load} />
  {#if series.test === item.name && series.turns.length > 1}
    <ol class="turns">
      {#each series.turns as t (t.key)}<li class={t.state}><span class="sign">{SIGN[t.state]}</span>{t.label}<span class="muted">{t.text || t.state}</span></li>{/each}
    </ol>
  {:else if testRun.error && testRun.errorFor === item.name}<p class="fail small">{testRun.error}</p>{/if}
  {#if testRun.running === item.name}<RunLog />{:else if busy() && busy() !== item.name}<p class="muted small">{busy()} is running; one test at a time.</p>{/if}

  {#if last}
    <p class="result"><b class={last.ok ? 'ok' : 'warn'}>{headline(last)}</b><span class="muted small">{playedBy(last) ?? ''} · {ago(last.started)}{last.ok ? '' : ` · ${last.error ?? last.ended_by}`}</span></p>
    <TestReport reports={only} />
  {:else if side.length && bots.length > 1}
    <h3>Last runs</h3>
    <div class="wide"><LevelTable rows={side} noted="Run" /></div>
  {:else if bots.length}<p class="muted small">Not run with {bots.map(botLabel).join(', ')} yet.</p>{/if}
{/if}
{#if error}<p class="fail small">{error}</p>{/if}

<style>
  h3 { font-size: 13px; margin: 14px 0 4px; }
  .small { font-size: 12px; margin: 4px 0 0; word-break: break-word; }
  .warn { color: var(--warn); }
  .setup { display: flex; flex-direction: column; gap: 10px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; padding: 10px; margin: 0 0 8px; }
  .line { display: flex; gap: 12px; align-items: end; flex-wrap: wrap; }
  .field { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); }
  .field select { color: var(--text); }
  .line .primary { margin-left: auto; min-width: 84px; }
  .chips { display: flex; gap: 6px; flex-wrap: wrap; }
  .chip { font-size: 12.5px; padding: 3px 11px; border-radius: 999px; background: none; color: var(--muted); display: inline-flex; gap: 6px; }
  .chip.on { border-color: var(--accent); color: var(--text); background: color-mix(in srgb, var(--accent) 14%, transparent); }
  .chip b { color: var(--accent); }
  .text { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; }
  .turns { list-style: none; margin: 10px 0 0; padding: 0; display: grid; gap: 3px; font-size: 13px; }
  .turns li { display: flex; gap: 8px; align-items: baseline; }
  .turns .muted { font-size: 12px; }
  .turns .sign { width: 14px; text-align: center; color: var(--muted); }
  .turns .running .sign { color: var(--accent); }
  .turns .done .sign { color: var(--ok, #5fce8b); }
  .turns .failed .sign { color: #ef8a80; }
  .result { margin: 12px 0 0; display: flex; gap: 10px; align-items: baseline; }
  .result b { font-size: 18px; }
  .wide { overflow-x: auto; }
</style>
