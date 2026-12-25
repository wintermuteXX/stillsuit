<script lang="ts">
  // Tests → Speedrun and Tests → Duel: pick who plays, press Run. Everything else is fixed by the test (a scenario
  // file with place = "bench"), which runs on the benchmark server.
  import { onMount } from 'svelte';
  import { ask } from './ask';
  import { ago, api, servers, type ScenarioItem, type ScenarioReport } from './api';
  import NewTest from './NewTest.svelte';
  import ScenarioEditor from './ScenarioEditor.svelte';
  import TestReport from './TestReport.svelte';
  import WorldRanking from './WorldRanking.svelte';
  import { botLabel, isSpeedrunMod, loadBots, num, pickBot, pickOpponent, picks, playedBy, realRoom, runTest, shortMod, syncRun, testRun, verdict } from './testRun.svelte';

  let { kind, profile, onroom, onbots }: {
    kind: 'benchmark' | 'duel';
    profile: string;
    onroom: (profile: string, room: string) => void;
    onbots: () => void;
  } = $props();
  const duel = $derived(kind === 'duel');

  let items = $state<ScenarioItem[]>([]);
  let error = $state('');
  let chosen = $state((() => localStorage.getItem(`stillsuit.test.${kind}`) ?? '')());
  const item = $derived(items.find((i) => i.name === chosen) ?? items[0]);
  $effect(() => {
    if (chosen) localStorage.setItem(`stillsuit.test.${kind}`, chosen);
  });

  async function load() {
    try {
      // The ranked speedrun first, then as listed.
      items = (await api.scenarioList(picks.bot || null)).filter((i) => i.kind === kind && !i.error).sort((a, b) => Number(b.ranked) - Number(a.ranked));
    } catch (e) {
      error = String(e);
    }
  }
  onMount(() => {
    loadBots();
    syncRun();
  });
  let reports = $state<ScenarioReport[]>([]);
  $effect(() => {
    void testRun.finished;
    void picks.bot;
    load();
  });
  // Results belong to a bot: the picked one's.
  $effect(() => {
    void testRun.finished;
    const [name, bot] = [item?.name, picks.bot];
    if (!name) return void (reports = []);
    api.scenarioReports(name, bot || null).then((r) => {
      if (item?.name === name && picks.bot === bot) reports = r;
    }).catch((e) => (error = String(e)));
  });
  const last = $derived(reports.at(-1));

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

  const blocker = $derived(
    !picks.bot ? 'Pick a bot first' : duel && (!picks.opponent || picks.opponent === picks.bot) ? 'A duel needs a second bot' : testRun.running ? `${testRun.running} is running` : '');
  const run = () => item && runTest(item, { profile, bot: picks.bot, opponent: duel ? picks.opponent : '', speedrunMod: !duel && named && playedMod !== named ? playedMod : null });

  let editing = $state<string | null>(null);
  let copying = $state(false);
  async function remove(s: ScenarioItem) {
    if (!(await ask(`Delete ${s.name} (${s.path})? Its reports stay.`, 'Delete'))) return;
    await api.scenarioDelete(s.path.split(/[\\/]/).pop()!).catch((e) => (error = String(e)));
    load();
  }
</script>

<section>
  <h2>{duel ? 'Duel' : 'Speedrun'}</h2>
  <p class="muted small">{duel ? 'Two bots against each other on the benchmark server: the last with a spawn wins, else the higher GCL.' : 'How many ticks your bot needs from a fresh respawn to a room level, on the benchmark server. Fewer are better.'}</p>
  <div class="setup">
    <label class="field">{duel ? 'Bot A' : 'Bot'}
      <select value={picks.bot} onchange={(e) => pickBot(e.currentTarget.value)} disabled={!picks.choices.length}>
        {#if !picks.choices.length}<option value="">none yet</option>{/if}
        {#each picks.choices as c (c.key)}<option value={c.key}>{c.label}</option>{/each}
      </select>
    </label>
    {#if duel}
      <label class="field">Bot B
        <select value={picks.opponent} onchange={(e) => pickOpponent(e.currentTarget.value)} disabled={picks.choices.length < 2}>
          {#if picks.choices.length < 2}<option value="">needs a second bot</option>{/if}
          {#each picks.choices as c (c.key)}<option value={c.key}>{c.label}</option>{/each}
        </select>
      </label>
    {/if}
    {#if items.length > 1}
      <label class="field">{duel ? 'Rules' : 'Goal'}
        <select value={item?.name} onchange={(e) => (chosen = e.currentTarget.value)}>
          {#each items as i (i.path)}<option value={i.name}>{i.name}{i.ranked ? ' (world ranking)' : ''}</option>{/each}
        </select>
      </label>
    {/if}
    {#if !duel && named && mods.length}
      <label class="field" title="Sets the server up for a speedrun: no invaders, no strongholds, no NPC bots. Another one is installed before the run, which restarts the benchmark server (minutes).">Mod
        <select value={playedMod} onchange={(e) => pickMod(e.currentTarget.value)}>
          {#if !mods.some((m) => m.name === named)}<option value={named}>{named}</option>{/if}
          {#each mods as m (m.name)}<option value={m.name}>{m.name}{m.name === named ? ' (usual)' : ''}</option>{/each}
        </select>
      </label>
    {/if}
    <button class="primary" onclick={run} disabled={!item || !!blocker} title={blocker || 'Run on the benchmark server'}>{item && testRun.running === item.name ? 'Running…' : 'Run'}</button>
  </div>
  {#if needs}<p class="warn small">{playedMod}: {needs}.</p>{/if}
  {#if picks.choices.length < (duel ? 2 : 1)}
    <p class="small"><button class="text" onclick={onbots}>{picks.choices.length ? 'Fetch or add a second bot under Bots' : 'Add your bot under Bots → My bots'}</button></p>
  {/if}

  {#if item}
    <div class="about small">
      <span class="muted">{item.about} · at most {item.ticks.toLocaleString()} ticks{item.runs > 1 ? ` · ${item.runs} runs${duel ? ', sides swap' : ''}` : ''}</span>
      {#if item.rooms_chosen}
        {#each item.rooms.filter(realRoom) as r (r)}<button class="room" title="Open {r} in the room view (profile bench)" onclick={() => onroom('bench', r)}>{r}</button>{/each}
      {:else}<span class="muted" title="Free rooms with a controller and two sources; kept from then on, so every bot plays on the same map">rooms chosen at the first run</span>{/if}
      {#each (item.mods ?? []).filter((m) => duel || !isSpeedrunMod(m)) as m (m)}<span class="room" title="Server mod: the benchmark server gets it for this run">{shortMod(m)}</span>{/each}
      <span class="spacer"></span>
      <button class="text" onclick={() => (editing = item.path)}>{item.editable ? 'Edit' : 'View'}</button>
      <button class="text" onclick={() => (copying = true)} title="One of yours from this, e.g. with another room, level or number of runs">Duplicate</button>
      {#if item.editable}<button class="text" onclick={() => remove(item)}>Delete</button>{/if}
    </div>
    {#if copying}
      {#key item.path}
        <NewTest {items} from={`copy:${item.path}`} name={`${item.name}-copy`} skip={[]} oncancel={() => (copying = false)}
          onmade={async (path) => { copying = false; await load(); chosen = items.find((i) => i.path === path)?.name ?? chosen; editing = path; }} />
      {/key}
    {/if}

    {#if testRun.error && testRun.errorFor === item.name}<p class="fail small">{testRun.error}</p>{/if}
    {#if testRun.running}
      {#if testRun.running !== item.name}<p class="muted small">{testRun.running} is running; one test at a time.</p>
      {:else if testRun.log.length}<pre class="log">{testRun.log.join('\n')}</pre>{/if}
    {/if}

    {#if last}
      <p class="result"><b class={last.ok ? 'ok' : 'fail'}>{last.value != null ? `${num(last.value)}${last.runs.some((r) => r.ticks === last.value) ? ' ticks' : ''}` : verdict(last)}</b>
        <span class="muted small">{playedBy(last) ?? ''}{last.opponent ? ` against ${last.opponent.label} ${last.opponent.version}` : ''} · {ago(last.started)}</span></p>
      <TestReport {reports} />
    {:else if picks.bot}<p class="muted small">Not run with {botLabel(picks.bot)} yet.</p>{/if}
    {#if item.ranked}<WorldRanking ticks={last?.value ?? null} player={botLabel(picks.bot)} />{/if}
  {/if}
  {#if error}<p class="fail small">{error}</p>{/if}
</section>

{#if editing}
  {#key editing}
    <ScenarioEditor path={editing} oncopy={() => { editing = null; copying = true; }} onclose={(changed) => { editing = null; if (changed) load(); }} />
  {/key}
{/if}

<style>
  h2 { font-size: 14px; margin: 0; }
  .spacer { flex: 1; }
  .small { font-size: 12px; margin: 2px 0 0; word-break: break-word; }
  .warn { color: var(--warn); }
  .setup { display: flex; gap: 12px; align-items: end; flex-wrap: wrap; background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; padding: 10px; margin: 8px 0; }
  .field { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); }
  .field select { color: var(--text); min-width: 130px; }
  .setup .primary { margin-left: auto; min-width: 84px; }
  .about { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .room { font: 11.5px var(--mono); padding: 0 6px; border: 1px solid var(--line); border-radius: 4px; background: none; color: var(--text); }
  button.room:hover { border-color: var(--accent); color: var(--accent); }
  .text { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; }
  .result { margin: 12px 0 0; display: flex; gap: 10px; align-items: baseline; }
  .result b { font-size: 18px; }
  .log { font: 11.5px/1.4 var(--mono); color: var(--muted); background: var(--panel-2); border-radius: 6px; padding: 6px; margin: 8px 0 0; white-space: pre-wrap; max-height: 200px; overflow: auto; }
</style>
