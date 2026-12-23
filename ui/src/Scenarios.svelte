<script lang="ts">
  import { ask } from './ask';
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { api, ago, bench, mybots, openExternal, setup, type BoardRun, type ProfileDetail, type ScenarioItem, type ScenarioReport } from './api';
  import ScenarioEditor from './ScenarioEditor.svelte';

  let { profile, local, worlds = [], onworld, onroom, onprofile, onbots }: {
    profile: string;
    local: boolean;
    /** The local profiles whose world a scenario can run in; picked here, kept by the Shell. */
    worlds?: { name: string; url: string }[];
    onworld?: (name: string) => void;
    /** Opens a room in the room view of a profile (bench rooms: the benchmark server's profile). */
    onroom?: (profile: string, room: string) => void;
    onprofile: (name: string) => void;
    onbots: () => void;
  } = $props();
  const WORLD_CHOICES = [
    { id: 'scenario', label: 'as the scenario says', tip: 'Each scenario says itself whether its world is put back (restore = true)' },
    { id: 'restore', label: 'put back', tip: "A snapshot of the server's world before the run is restored afterwards, so every run starts the same (STILLSUIT's servers; Settings → Servers lists the snapshots)" },
    { id: 'keep', label: 'keep', tip: 'The changes of a run stay in the world' },
  ];
  /** Placeholders like @room1 are not rooms yet. */
  const realRoom = (r: string) => !r.startsWith('@');
  const roomsProfile = (s: ScenarioItem) => (s.kind === 'scenario' ? profile : 'bench');

  // What plays: one of your bots or a fetched catalogue bot (`mine:<name>` / `bot:<id>`), remembered here.
  let choices = $state<{ key: string; label: string }[]>([]);
  let bot = $state(localStorage.getItem('stillsuit.scenarioBot') ?? '');
  // The world after a run: as the scenario says (`restore`), always put back, or kept. Remembered here.
  let world = $state(localStorage.getItem('stillsuit.scenarioWorld') ?? 'scenario');
  $effect(() => localStorage.setItem('stillsuit.scenarioWorld', world));
  const restoreFor = (s: ScenarioItem) => (world === 'restore' ? true : world === 'keep' ? false : s.restore);
  $effect(() => {
    if (bot) localStorage.setItem('stillsuit.scenarioBot', bot);
  });
  // Results belong to a bot: the list and the reports follow the bot picked.
  let botLoaded = localStorage.getItem('stillsuit.scenarioBot') ?? ''; // what the first load() below uses
  $effect(() => {
    const b = bot;
    if (b === botLoaded) return;
    botLoaded = b;
    load();
    if (open) toggle(open, true);
  });
  const botName = $derived(choices.find((c) => c.key === bot)?.label ?? bot.replace(/^(mine|bot):/, ''));
  // A duel's second bot (B), remembered here.
  let opponent = $state(localStorage.getItem('stillsuit.scenarioOpponent') ?? '');
  $effect(() => {
    if (opponent) localStorage.setItem('stillsuit.scenarioOpponent', opponent);
  });
  /** Benchmarks and duels run on the benchmark server, not in the profile's world. */
  const onBench = (s: ScenarioItem) => s.kind !== 'scenario';

  /** Whose runs to show for a scenario: the picked bot's where a bot plays. */
  const forBot = (s: ScenarioItem | undefined) => (s?.needs_bot && bot ? bot : null);

  // What the chosen profile lacks for a run: a login (a run plays as its player and reads its console).
  let detail = $state<ProfileDetail | null>(null);
  let loginTick = $state(0);
  $effect(() => {
    const name = profile;
    void loginTick;
    Promise.all([setup.details(), mybots.list().catch(() => []), bench.bots().catch(() => [])])
      .then(([all, mine, catalogue]) => {
        detail = all.find((p) => p.name === name) ?? null;
        choices = [
          ...mine.map((b) => ({ key: `mine:${b.name}`, label: b.name })),
          ...catalogue.filter((b) => b.installed).map((b) => ({ key: `bot:${b.entry.id}`, label: `${b.entry.name} (catalogue)` })),
        ];
        if (!choices.some((c) => c.key === bot)) {
          const suggested = detail?.profile.bot ? `mine:${detail.profile.bot}` : '';
          bot = choices.find((c) => c.key === suggested)?.key ?? choices[0]?.key ?? '';
        }
        if (!choices.some((c) => c.key === opponent) || opponent === bot) opponent = choices.find((c) => c.key !== bot)?.key ?? '';
      })
      .catch(() => (detail = null));
  });
  const noLogin = $derived(!!detail && !detail.has_login);
  // A local server lets STILLSUIT log in on its own, so no login is only a question at Run, not a stop.
  const blocker = (s: ScenarioItem) =>
    !onBench(s) && !local ? 'Scenarios in the world run only on local profiles'
    : !onBench(s) && noLogin && !local ? `Profile ${profile} has no login`
    : s.needs_bot && !bot ? 'Pick a bot first'
    : s.kind === 'duel' && (!opponent || opponent === bot) ? 'Pick a second, different bot for duels'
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
  /** The scenario the last error belongs to. */
  let errorFor = $state<string | null>(null);

  let items = $state<ScenarioItem[]>([]);
  let running = $state<string | null>(null);
  let log = $state<string[]>([]);
  let error = $state('');
  let open = $state<string | null>(null);
  let reports = $state<ScenarioReport[]>([]);

  async function load() {
    try {
      items = await api.scenarioList(bot || null);
      running = await api.scenarioRunning();
    } catch (e) {
      error = String(e);
    }
  }

  async function run(item: ScenarioItem) {
    error = '';
    errorFor = item.name;
    if (!onBench(item) && noLogin && !(await autoLogin())) return;
    log = [];
    running = item.name;
    open = item.name;
    try {
      await api.scenarioRun(item.path, profile, item.needs_bot ? bot : null, item.kind === 'duel' ? opponent : null, onBench(item) || world === 'scenario' ? null : world === 'restore');
    } catch (e) {
      error = String(e);
    } finally {
      running = null;
      await load();
      reports = await api.scenarioReports(item.name, forBot(item));
    }
  }

  async function toggle(name: string, keep = false) {
    if (!keep) open = open === name ? null : name;
    if (open) reports = await api.scenarioReports(name, forBot(items.find((i) => i.name === name)));
  }

  // ---- making and editing ----
  let editing = $state<string | null>(null);
  let making = $state<{ name: string; from: string } | null>(null);
  let templates = $state<string[]>([]);

  async function openNew(from = 'template:empty') {
    error = '';
    if (!templates.length) templates = (await api.scenarioTemplates()).names;
    making = { name: '', from };
  }
  async function make() {
    if (!making) return;
    error = '';
    try {
      const f = making.from;
      const path = await api.scenarioCreate(making.name.trim(), f.startsWith('template:') ? f.slice(9) : null, f.startsWith('copy:') ? f.slice(5) : null);
      making = null;
      await load();
      editing = path;
    } catch (e) {
      error = String(e);
    }
  }
  /** "Copy to edit" / Duplicate: a new scenario of yours from this one. */
  function copyOf(path: string, name: string) {
    editing = null;
    openNew(`copy:${path}`).then(() => making && (making.name = `${name}-copy`));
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

  // The worldwide speedrun ranking, asked for when a ranked speedrun is opened.
  const BOARD_PAGE = 'https://www.speedrun.com/Screeps_World';
  let board = $state<BoardRun[] | null>(null);
  let boardError = $state('');
  $effect(() => {
    if (board || !items.some((i) => i.name === open && i.ranked)) return;
    boardError = '';
    api.speedrunBoard().then((b) => (board = b)).catch((e) => (boardError = String(e)));
  });
  const placeOf = (ticks: number) => (board ?? []).filter((r) => r.ticks < ticks).length + 1;
  /** The best ten, with a run of yours where it would stand. */
  function withMine(ticks: number | null): (BoardRun & { mine: boolean })[] {
    const rows = (board ?? []).map((r) => ({ ...r, mine: false }));
    if (ticks == null) return rows.slice(0, 10);
    const place = placeOf(ticks);
    const top = rows.filter((r) => r.ticks < ticks).slice(0, 10);
    const rest = rows.filter((r) => r.ticks >= ticks).slice(0, Math.max(1, 10 - top.length)).map((r) => ({ ...r, place: r.place + 1 }));
    return [...top, { place, player: botName, ticks, date: null, url: null, mine: true }, ...rest];
  }
  const splitsOf = (r: ScenarioReport) => r.runs.find((x) => x.value === r.value)?.splits ?? r.runs.at(-1)?.splits ?? [];
  const shortMod = (m: string) => m.replace(/^screepsmod-/, '');

  const fmt = (v: unknown) => (typeof v === 'string' ? v : JSON.stringify(v));
  const commit = (r: ScenarioReport) => (r.played ? r.played.version : r.bot ?? (r.git ? `${r.git.commit}${r.git.dirty ? '+' : ''}` : '—'));
  const playedBy = (r: ScenarioReport) => (r.played ? `${r.played.label} ${r.played.version}` : r.bot ?? null);
  const errorCount = (r: ScenarioReport) => r.events.filter((e) => e.kind === 'error').length;
  const num = (v: number) => (Number.isInteger(v) ? v.toLocaleString() : v.toFixed(2));
  /** The result in one word: PASS/FAIL, or a duel's score from A's side. */
  const verdict = (r: ScenarioReport) => (r.duel ? `${r.duel.a}–${r.duel.b}${r.duel.draws ? ` (${r.duel.draws} drawn)` : ''}` : r.ok ? 'PASS' : 'FAIL');
  const where = (s: ScenarioItem) =>
    s.kind === 'scenario' ? (restoreFor(s) ? ' · world put back afterwards' : '')
    : ` · benchmark server · ${s.runs} run${s.runs === 1 ? '' : 's'}${s.kind === 'duel' ? ', sides swap' : ''}`;

  const sub = listen<{ scenario: string; line: string }>('scenario-log', (e) => {
    log.push(e.payload.line);
    if (log.length > 12) log.splice(0, log.length - 12);
  });
  onDestroy(() => sub.then((u) => u()));
  load();
</script>

<section>
  <header>
    <h2>Scenarios</h2>
    <span class="spacer"></span>
    <button onclick={() => openNew()} disabled={!!making}>New…</button>
    <button onclick={openFolder} title="Your scenario files in the file manager">Open folder</button>
    <button onclick={load} title="Reload the list">↻</button>
  </header>
  {#if making}
    <div class="make">
      <input bind:value={making.name} placeholder="Name, e.g. raid-drain" aria-label="Name of the new scenario"
        onkeydown={(e) => e.key === 'Enter' && making?.name.trim() && make()} />
      <select bind:value={making.from} aria-label="Start from">
        <optgroup label="Template">
          {#each templates as t (t)}<option value="template:{t}">{t === 'empty' ? 'Empty (with hints)' : t}</option>{/each}
        </optgroup>
        {#if items.some((i) => !i.error)}
          <optgroup label="Copy of">
            {#each items.filter((i) => !i.error) as i (i.path)}<option value="copy:{i.path}">{i.name}</option>{/each}
          </optgroup>
        {/if}
      </select>
      <button class="primary" onclick={make} disabled={!making.name.trim()}>Make</button>
      <button onclick={() => (making = null)}>Cancel</button>
    </div>
  {/if}

  <div class="setup">
    <div class="line">
      <label class="field">Bot
        <select bind:value={bot} disabled={!choices.length} title="Plays as your player in scenarios that need one, and in benchmarks; A in duels">
          {#if !choices.length}<option value="">none yet</option>{/if}
          {#each choices as c (c.key)}<option value={c.key}>{c.label}</option>{/each}
        </select>
      </label>
      {#if worlds.length}
        <label class="field">in the world of
          <select value={profile} onchange={(e) => onworld?.((e.target as HTMLSelectElement).value)}
            title="The local server whose world scenarios run in. Benchmarks and duels always run on the benchmark server.">
            {#each worlds as w (w.name)}<option value={w.name}>{w.name} · {w.url.replace(/^https?:\/\//, '')}</option>{/each}
          </select>
        </label>
      {:else}
        <span class="muted small">no local server: only benchmarks and duels run</span>
      {/if}
      <span class="spacer"></span>
      <button class="link small" onclick={onbots}>{choices.length ? 'My bots' : 'Add your bot under Bots → My bots'}</button>
    </div>
    <div class="line">
      <span class="field">World after a run</span>
      <div class="seg" role="radiogroup" aria-label="World after a run">
        {#each WORLD_CHOICES as w (w.id)}
          <button role="radio" aria-checked={world === w.id} class:on={world === w.id} title={w.tip} onclick={() => (world = w.id)}>{w.label}</button>
        {/each}
      </div>
      <span class="muted small">in the world only</span>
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
          {#if s.kind !== 'scenario'}<span class="tag tag-{s.kind}" title={s.speedrun ? 'By the rules of the speedruns on speedrun.com: ticks from a fresh respawn' : s.kind === 'duel' ? 'Two bots against each other on the benchmark server' : 'A measured value on the benchmark server'}>{s.speedrun ? 'speedrun' : s.kind}</span>{/if}
          {#if s.shipped}<span class="tag tag-shipped" title="Shipped with STILLSUIT, read only. Copy to edit makes one of yours; one of yours with the same name replaces it.">shipped</span>{/if}
          {#if s.last}<span class={s.last.ok ? 'ok' : 'fail'}>{verdict(s.last)}</span><span class="muted small">{s.last.value != null ? `${num(s.last.value)} · ` : ''}{playedBy(s.last) ? `${playedBy(s.last)}${s.last.opponent ? ` against ${s.last.opponent.label} ${s.last.opponent.version}` : ''} · ` : ''}{ago(s.last.started)}</span>
          {:else if s.needs_bot && bot && !s.error}<span class="muted small" title="Results belong to the bot that played; pick another bot above to see its runs">not run with {botName} yet</span>{/if}
          <span class="spacer"></span>
          <button onclick={() => (editing = s.path)} title={s.editable ? 'Edit this scenario' : 'Look at it (shipped, read only)'}>{s.editable ? 'Edit' : 'View'}</button>
          <button onclick={() => copyOf(s.path, s.name)} title="A new scenario of yours from this one">Duplicate</button>
          {#if s.editable}<button class="danger" onclick={() => remove(s)} title="Delete this scenario">Delete</button>{/if}
          <button onclick={() => run(s)} disabled={!!running || !!s.error || !!blocker(s)} title={blocker(s) || (onBench(s) ? 'Run on the benchmark server' : 'Run on ' + profile)}>{running === s.name ? 'Running…' : 'Run'}</button>
        </div>
        {#if s.error}<div class="fail small">{s.error}</div>{:else}<div class="muted small">{s.about} · {s.ticks.toLocaleString()} ticks{where(s)}</div>
          <div class="where small">
            {#if s.kind === 'duel'}
              <label class="against">against
                <select bind:value={opponent} disabled={choices.length < 2} title="Bot B; fetch more bots under Bots">
                  {#if choices.length < 2}<option value="">needs a second bot</option>{/if}
                  {#each choices.filter((c) => c.key !== bot) as c (c.key)}<option value={c.key}>{c.label}</option>{/each}
                </select>
              </label>
            {/if}
            {#if s.mods}<span class="muted">mods</span>{#each s.mods as m (m)}<span class="room" title="Server mod: the benchmark server gets it for this run">{shortMod(m)}</span>{/each}{/if}
            {#if s.rooms.length}
              <span class="muted">in</span>
              {#if s.rooms_chosen}
                {#each s.rooms as r (r)}
                  {#if realRoom(r) && onroom}<button class="room" title="Open {r} in the room view ({roomsProfile(s)})" onclick={() => onroom(roomsProfile(s), r)}>{r}</button>{:else}<span class="room">{r}</span>{/if}
                {/each}
              {:else}
                <span class="muted" title="Free rooms with a controller and two sources, chosen at the first run and then kept, so every bot plays on the same map">{s.rooms.length} start room{s.rooms.length === 1 ? '' : 's'}, chosen at the first run</span>
              {/if}
            {/if}
          </div>
        {/if}

        {#if error && errorFor === s.name}<p class="fail small">{error}</p>{/if}
        {#if running === s.name && log.length}
          <pre class="log">{log.join('\n')}</pre>
        {/if}

        {#if open === s.name && reports.length}
          {@const last = reports[reports.length - 1]}
          {@const prev = reports.length > 1 ? reports[reports.length - 2] : null}
          <table>
            <thead>
              <tr><th></th>{#if prev}<th class="mono">{commit(prev)}</th>{/if}<th class="mono">{commit(last)}</th></tr>
            </thead>
            <tbody>
              <tr>
                <td>result</td>
                {#if prev}<td class={prev.ok ? 'ok' : 'fail'}>{verdict(prev)}</td>{/if}
                <td class={last.ok ? 'ok' : 'fail'}>{verdict(last)}</td>
              </tr>
              {#if last.value != null || prev?.value != null}
                <tr>
                  <td title="{last.better} is better">value</td>
                  {#if prev}<td>{prev.value != null ? num(prev.value) : '—'}</td>{/if}
                  <td>{last.value != null ? num(last.value) : '—'}</td>
                </tr>
              {/if}
              {#if last.runs.length > 1}
                <tr>
                  <td>runs</td>
                  {#if prev}<td class="small">{prev.runs.map((x) => (x.error ? '✘' : x.winner ? x.winner.toUpperCase() : x.value != null ? num(x.value) : x.ok ? '✔' : '–')).join(' · ')}</td>{/if}
                  <td class="small">{last.runs.map((x) => (x.error ? '✘' : x.winner ? x.winner.toUpperCase() : x.value != null ? num(x.value) : x.ok ? '✔' : '–')).join(' · ')}</td>
                </tr>
              {/if}
              {#each splitsOf(last) as sp (sp.rcl)}
                {@const p = prev && splitsOf(prev).find((x) => x.rcl === sp.rcl)}
                <tr>
                  <td title="Tick this room level was reached, counted from the respawn">RCL {sp.rcl} at</td>
                  {#if prev}<td>{p ? num(p.tick) : '—'}</td>{/if}
                  <td>{num(sp.tick)}{#if p && p.tick !== sp.tick}<span class="small {sp.tick < p.tick ? 'ok' : 'fail'}"> {sp.tick < p.tick ? '−' : '+'}{num(Math.abs(sp.tick - p.tick))}</span>{/if}</td>
                </tr>
              {/each}
              {#each last.checks as c (c.name)}
                {@const p = prev?.checks.find((x) => x.name === c.name)}
                <tr>
                  <td title="expected {c.expect}">{c.name}</td>
                  {#if prev}<td class={p?.ok ? 'ok' : 'fail'}>{p ? fmt(p.value) : '—'}</td>{/if}
                  <td class={c.ok ? 'ok' : 'fail'}>{fmt(c.value)}</td>
                </tr>
              {/each}
              <tr>
                <td>ticks · errors</td>
                {#if prev}<td>{prev.ticks_run} · {errorCount(prev)}</td>{/if}
                <td>{last.ticks_run} · {errorCount(last)}</td>
              </tr>
            </tbody>
          </table>
          <p class="muted small">{playedBy(last) ? `Played by ${playedBy(last)}${last.opponent ? ` against ${last.opponent.label} ${last.opponent.version}` : ''} · ` : ''}Ended by {last.ended_by}{last.error ? ` · ${last.error}` : ''}{last.restored ? ` · world put back (snapshot ${last.restored})` : ''}{last.mods?.length ? ` · server mods: ${last.mods.map(shortMod).join(', ')}` : ''}</p>
        {/if}
        {#if open === s.name && s.ranked}
          {@const mine = reports.at(-1)?.value ?? null}
          <div class="world">
            <div class="row"><b class="small">World ranking</b><span class="muted small">ticks to RCL 5 in W7N3, best run per player</span><span class="spacer"></span>
              <button class="link small" onclick={() => openExternal(BOARD_PAGE)}>speedrun.com ↗</button></div>
            {#if board}
              {#if mine != null}<p class="small">{num(mine)} ticks would be place <b>{placeOf(mine)}</b> of {board.length + 1}. To be listed, submit the run there with a video.</p>{/if}
              <table>
                <tbody>
                  {#each withMine(mine) as r (r.mine ? 'mine' : `${r.place} ${r.player}`)}
                    <tr class:mine={r.mine}><td>{r.place}</td>
                      <td>{#if r.url}<button class="plain" onclick={() => openExternal(r.url!)}>{r.player}</button>{:else}{r.player}{/if}</td>
                      <td>{num(r.ticks)}</td><td class="muted">{r.mine ? 'your last run' : r.date ?? ''}</td></tr>
                  {/each}
                </tbody>
              </table>
            {:else if boardError}<p class="fail small">{boardError}</p>
            {:else}<p class="muted small">Asking speedrun.com…</p>{/if}
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  {#if error && !items.some((i) => i.name === errorFor)}<p class="fail small">{error}</p>{/if}
</section>

{#if editing}
  {#key editing}
    <ScenarioEditor path={editing} oncopy={(p) => copyOf(p, items.find((i) => i.path === p)?.name ?? 'scenario')}
      onclose={(changed) => { editing = null; if (changed) load(); }} />
  {/key}
{/if}

<style>
  header { display: flex; align-items: center; gap: 8px; margin-bottom: 6px; }
  h2 { font-size: 14px; margin: 0; }
  .spacer { flex: 1; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  li { border-top: 1px solid var(--line); padding-top: 6px; }
  .make { display: flex; gap: 6px; flex-wrap: wrap; margin-bottom: 8px; }
  .make input { flex: 1; min-width: 140px; }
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
  .against { display: flex; gap: 6px; align-items: center; color: var(--muted); margin-right: 6px; }
  .against select { font-size: 12px; padding: 1px 4px; }
  .room { font: 11.5px var(--mono); padding: 0 6px; border: 1px solid var(--line); border-radius: 4px; background: none; color: var(--text); }
  button.room:hover { border-color: var(--accent); color: var(--accent); }
  .tag { font-size: 11px; color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 0 5px; }
  .row { display: flex; align-items: center; gap: 8px; }
  .link { background: none; border: none; padding: 0; color: var(--text); font-weight: 600; cursor: pointer; }
  .small { font-size: 12px; margin: 2px 0 0; word-break: break-word; }
  .log { font: 11.5px/1.4 var(--mono); color: var(--muted); background: var(--panel-2); border-radius: 6px; padding: 6px; margin: 6px 0 0; white-space: pre-wrap; max-height: 160px; overflow: auto; }
  table { width: 100%; border-collapse: collapse; margin-top: 6px; font-size: 12.5px; }
  th, td { text-align: left; padding: 2px 4px; border-top: 1px solid var(--line); }
  th { font-weight: 500; color: var(--muted); }
  .mono { font-family: var(--mono); }
  .world { margin-top: 8px; padding: 6px 8px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; }
  .mine td { color: var(--accent); font-weight: 600; }
  .plain { background: none; border: none; padding: 0; color: inherit; font: inherit; cursor: pointer; }
  .plain:hover { color: var(--accent); }
</style>
