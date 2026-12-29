<script lang="ts">
  import { ask } from './ask';
  import { api, ago, setup, type ProfileDetail, type ScenarioItem, type ScenarioReport } from './api';
  import NewTest from './NewTest.svelte';
  import ScenarioEditor from './ScenarioEditor.svelte';
  import TestReport from './TestReport.svelte';
  import RunLog from './RunLog.svelte';
  import { botLabel, busy, FOUND_ROOMS, loadBots, num, pickBot, picks, playedBy, realRoom, runTest, testRun, verdict } from './testRun.svelte';

  let { profile, local, worlds = [], onworld, onroom, onprofile, onbots }: {
    profile: string;
    local: boolean;
    /** The local profiles whose world a scenario can run in; picked here, kept by the Shell. */
    worlds?: { name: string; url: string }[];
    onworld?: (name: string) => void;
    /** Opens a room in the room view of a profile. */
    onroom?: (profile: string, room: string) => void;
    onprofile: (name: string) => void;
    onbots: () => void;
  } = $props();
  const WORLD_CHOICES = [
    { id: 'scenario', label: 'as the scenario says', tip: 'Each scenario says itself whether its world is put back (restore = true)' },
    { id: 'restore', label: 'put back', tip: "A snapshot of the server's world before the run is restored afterwards, so every run starts the same (STILLSUIT's servers; Settings → Servers lists the snapshots)" },
    { id: 'keep', label: 'keep', tip: 'The changes of a run stay in the world' },
  ];
  // The world after a run: as the scenario says (`restore`), always put back, or kept. Remembered here.
  let world = $state(localStorage.getItem('stillsuit.scenarioWorld') ?? 'scenario');
  $effect(() => localStorage.setItem('stillsuit.scenarioWorld', world));
  const restoreFor = (s: ScenarioItem) => (world === 'restore' ? true : world === 'keep' ? false : s.restore);
  /** Whose runs to show for a scenario: the picked bot's where a bot plays. */
  const forBot = (s: ScenarioItem | undefined) => (s?.needs_bot && picks.bot ? picks.bot : null);

  // What the chosen profile lacks for a run: a login (a run plays as its player and reads its console).
  let detail = $state<ProfileDetail | null>(null);
  let loginTick = $state(0);
  $effect(() => {
    const name = profile;
    void loginTick;
    setup.details()
      .then((all) => {
        detail = all.find((p) => p.name === name) ?? null;
        return loadBots(detail?.profile.bot);
      })
      .catch(() => (detail = null));
  });
  const noLogin = $derived(!!detail && !detail.has_login);
  // A local server lets STILLSUIT log in on its own, so no login is only a question at Run, not a stop.
  const blocker = (s: ScenarioItem) =>
    !local ? 'Scenarios change the world, so they run only on local profiles'
    : s.needs_bot && !picks.bot ? 'Pick a bot first'
    : '';
  const player = $derived(detail?.profile.username || 'player');

  /** Logs the profile in on its own after a question; true when it is logged in. */
  async function autoLogin(): Promise<boolean> {
    const ok = await ask(
      `Profile ${profile} has no login, and a run plays as your player.\n\nLog in as "${player}" on this local server? ` +
        `STILLSUIT sets a random password for that player through the server's console (making the player if there is none) and keeps it in the keychain.`,
      'Log in',
      'Cancel',
    );
    if (!ok) return false;
    try {
      await setup.autoLogin(profile);
      loginTick++;
      return true;
    } catch (e) {
      error = String(e);
      return false;
    }
  }

  let items = $state<ScenarioItem[]>([]);
  /** Benchmarks and duels: they have their own parts, so their templates are not offered here. */
  let others = $state<string[]>([]);
  let error = $state('');
  let open = $state<string | null>(null);
  let reports = $state<ScenarioReport[]>([]);

  async function load() {
    try {
      const all = await api.scenarioList(picks.bot || null);
      items = all.filter((i) => i.kind === 'scenario');
      others = all.filter((i) => i.kind !== 'scenario').map((i) => i.name);
    } catch (e) {
      error = String(e);
    }
  }
  async function loadReports() {
    const name = open;
    if (!name) return;
    const r = await api.scenarioReports(name, forBot(items.find((i) => i.name === name)));
    if (open === name) reports = r;
  }
  // Results belong to a bot: the list and the reports follow the bot picked, and a run that ended.
  $effect(() => {
    void picks.bot;
    void testRun.finished;
    load().then(loadReports);
  });

  // What a scenario asks before it runs; the answers are remembered with it.
  let asking = $state<{ name: string; answers: Record<string, string> } | null>(null);
  function start(item: ScenarioItem) {
    if (!item.asks.length) return void run(item);
    asking = asking?.name === item.name ? null : { name: item.name, answers: Object.fromEntries(item.asks.map((a) => [a.name, a.value])) };
  }

  async function run(item: ScenarioItem) {
    const answers = asking?.name === item.name ? { ...asking.answers } : undefined;
    asking = null;
    testRun.error = '';
    if (noLogin && !(await autoLogin())) return;
    open = item.name;
    reports = [];
    await runTest(item, { profile, bot: item.needs_bot ? picks.bot : '', restore: world === 'scenario' ? null : world === 'restore', answers });
  }

  function toggle(name: string) {
    open = open === name ? null : name;
    reports = [];
    loadReports();
  }

  // ---- making and editing ----
  let editing = $state<string | null>(null);
  let making = $state<{ name: string; from: string } | null>(null);

  /** "Copy to edit" / Duplicate: a new scenario of yours from this one. */
  function copyOf(path: string, name: string) {
    editing = null;
    making = { name: `${name}-copy`, from: `copy:${path}` };
  }
  async function remove(s: ScenarioItem) {
    if (!(await ask(`Delete the scenario ${s.name} (${s.path})? Its reports and test code files stay.`, 'Delete'))) return;
    try {
      await api.scenarioDelete(s.path.split(/[\\/]/).pop()!);
      if (open === s.name) open = null;
      await load();
    } catch (e) {
      error = String(e);
    }
  }
  async function openFolder() {
    try {
      await api.scenarioOpenFolder();
    } catch (e) {
      error = String(e);
    }
  }

</script>

<section>
  <header>
    <span class="spacer"></span>
    <button onclick={() => (making = { name: '', from: 'template:empty' })} disabled={!!making}>New…</button>
    <button onclick={openFolder} title="Your scenario files in the file manager">Open folder</button>
    <button onclick={load} title="Reload the list">↻</button>
  </header>
  {#if making}
    {#key making}
      <NewTest {items} from={making.from} name={making.name} skip={others} oncancel={() => (making = null)}
        onmade={async (path) => { making = null; await load(); editing = path; }} />
    {/key}
  {/if}

  <div class="setup">
    <div class="line">
      <label class="field">Bot
        <select value={picks.bot} onchange={(e) => pickBot(e.currentTarget.value)} disabled={!picks.choices.length} title="Plays as your player in the scenarios that need one">
          {#if !picks.choices.length}<option value="">none yet</option>{/if}
          {#each picks.choices as c (c.key)}<option value={c.key}>{c.label}</option>{/each}
        </select>
      </label>
      {#if worlds.length}
        <label class="field">in the world of
          <select value={profile} onchange={(e) => onworld?.((e.target as HTMLSelectElement).value)}
            title="The local server whose world scenarios run in">
            {#each worlds as w (w.name)}<option value={w.name}>{w.name} · {w.url.replace(/^https?:\/\//, '')}</option>{/each}
          </select>
        </label>
      {:else}
        <span class="muted small">no local server to run on</span>
      {/if}
      <span class="spacer"></span>
      <button class="link small" onclick={onbots}>{picks.choices.length ? 'My bots' : 'Add your bot under Bots → My bots'}</button>
    </div>
    <div class="line">
      <span class="field">World after a run</span>
      <div class="seg" role="radiogroup" aria-label="World after a run">
        {#each WORLD_CHOICES as w (w.id)}
          <button role="radio" aria-checked={world === w.id} class:on={world === w.id} title={w.tip} onclick={() => (world = w.id)}>{w.label}</button>
        {/each}
      </div>
    </div>
  </div>
  {#if noLogin}
    <p class="warn small">Profile {profile} has no login: a run plays as its player.
      <button class="link" onclick={autoLogin}>Log in as "{player}" automatically</button> (also offered at Run), or
      <button class="link" onclick={() => onprofile(profile)}>log in yourself under Settings → Profiles → {profile}</button></p>
  {/if}
  {#if items.length === 0}<p class="muted small">No scenarios yet: make one with New….</p>{/if}
  <ul>
    {#each items as s (s.path)}
      <li>
        <div class="row">
          <button class="link" onclick={() => toggle(s.name)} aria-expanded={open === s.name}>{s.name}</button>
          {#if s.shipped}<span class="tag tag-shipped" title="Shipped with STILLSUIT, read only. Copy to edit makes one of yours; one of yours with the same name replaces it.">shipped</span>{/if}
          {#if s.last}<span class={s.last.ok ? 'ok' : 'fail'}>{verdict(s.last)}</span><span class="muted small">{s.last.value != null ? `${num(s.last.value)} · ` : ''}{playedBy(s.last) ? `${playedBy(s.last)} · ` : ''}{ago(s.last.started)}</span>
          {:else if s.needs_bot && picks.bot && !s.error}<span class="muted small" title="Results belong to the bot that played; pick another bot above to see its runs">not run with {botLabel(picks.bot)} yet</span>{/if}
          <span class="spacer"></span>
          <button onclick={() => (editing = s.path)} title={s.editable ? 'Edit this scenario' : 'Look at it (shipped, read only)'}>{s.editable ? 'Edit' : 'View'}</button>
          <button onclick={() => copyOf(s.path, s.name)} title="A new scenario of yours from this one">Duplicate</button>
          {#if s.editable}<button class="danger" onclick={() => remove(s)} title="Delete this scenario">Delete</button>{/if}
          <button onclick={() => start(s)} disabled={!!busy() || !!s.error || !!blocker(s)} title={blocker(s) || (busy() ? `${busy()} is running` : `Run on ${profile}`)}>{testRun.running === s.name ? 'Running…' : s.asks.length ? 'Run…' : 'Run'}</button>
        </div>
        {#if s.error}<div class="fail small">{s.error}</div>{:else}<div class="muted small">{s.about} · {s.ticks.toLocaleString()} ticks{restoreFor(s) ? ' · world put back afterwards' : ''}</div>
          {#if s.rooms.length}
            <div class="where small"><span class="muted">in</span>
              {#each s.rooms as r (r)}
                {#if realRoom(r) && onroom}<button class="room" title="Open {r} in the room view ({profile})" onclick={() => onroom(profile, r)}>{r}</button>{:else}<span title="Found when it runs">{FOUND_ROOMS[r.slice(1)] ?? r}</span>{/if}
              {/each}
            </div>
          {/if}
        {/if}

        {#if asking?.name === s.name}
          <form class="asks" onsubmit={(e) => { e.preventDefault(); run(s); }}>
            {#each s.asks as a (a.name)}
              <label><span>{a.question}{#if a.optional}<span class="muted">{' '}(may stay empty)</span>{/if}</span>
                <input bind:value={asking.answers[a.name]} required={!a.optional} spellcheck="false" autocomplete="off" />
              </label>
            {/each}
            <div class="row"><span class="spacer"></span>
              <button type="button" onclick={() => (asking = null)}>Cancel</button>
              <button class="primary" disabled={!!busy() || !!blocker(s)}>Run</button>
            </div>
          </form>
        {/if}
        {#if testRun.error && testRun.errorFor === s.name}<p class="fail small">{testRun.error}</p>{/if}
        {#if testRun.running === s.name}<RunLog />{/if}

        {#if open === s.name}<TestReport {reports} />{/if}
      </li>
    {/each}
  </ul>
  {#if error}<p class="fail small">{error}</p>{/if}
</section>

{#if editing}
  {#key editing}
    <ScenarioEditor path={editing} oncopy={(p) => copyOf(p, items.find((i) => i.path === p)?.name ?? 'scenario')}
      onclose={(changed) => { editing = null; if (changed) load(); }} />
  {/key}
{/if}

<style>
  header { display: flex; align-items: center; gap: 8px; margin-bottom: 6px; }
  .spacer { flex: 1; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  li { border-top: 1px solid var(--line); padding-top: 6px; }
  .danger { color: #ef8a80; }
  .warn { color: var(--warn); }
  .setup { display: flex; flex-direction: column; gap: 8px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; margin: 4px 0 10px; }
  .line { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  .field { display: flex; gap: 6px; align-items: center; font-size: 12.5px; color: var(--muted); }
  .field select { color: var(--text); }
  .seg { display: inline-flex; border: 1px solid var(--line); border-radius: 6px; overflow: hidden; }
  .seg button { border: none; border-radius: 0; background: none; padding: 3px 10px; font-size: 12.5px; border-right: 1px solid var(--line); }
  .seg button:last-child { border-right: none; }
  .seg button.on { background: color-mix(in srgb, var(--accent) 18%, transparent); color: var(--accent); }
  .where { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin-top: 3px; }
  .room { font: 11.5px var(--mono); padding: 0 6px; border: 1px solid var(--line); border-radius: 4px; background: none; color: var(--text); }
  button.room:hover { border-color: var(--accent); color: var(--accent); }
  .asks { display: flex; flex-direction: column; gap: 8px; margin: 8px 0; padding: 10px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; }
  .asks label { display: flex; flex-direction: column; gap: 3px; font-size: 12.5px; }
  .asks input { font: 12px var(--mono); }
  .tag { font-size: 11px; color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 0 5px; }
  .row { display: flex; align-items: center; gap: 8px; }
  .link { background: none; border: none; padding: 0; color: var(--text); font-weight: 600; cursor: pointer; }
  .small { font-size: 12px; margin: 2px 0 0; word-break: break-word; }
</style>
