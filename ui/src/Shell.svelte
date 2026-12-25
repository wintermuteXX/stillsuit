<script lang="ts">
  import { emit, listen } from '@tauri-apps/api/event';
  import { api, setup, ui, type ProfileView, type UiPrefs } from './api';
  import Control from './Control.svelte';
  import Scenarios from './Scenarios.svelte';
  import Wizard from './Wizard.svelte';
  import Settings from './Settings.svelte';
  import WebTab from './WebTab.svelte';
  import Memory from './Memory.svelte';
  import Empire from './Empire.svelte';
  import Stats from './Stats.svelte';
  import PowerCreeps from './PowerCreeps.svelte';
  import WorldMap from './WorldMap.svelte';
  import ProfileSwitcher from './ProfileSwitcher.svelte';
  import Market from './Market.svelte';
  import Rankings from './Rankings.svelte';
  import Help from './Help.svelte';
  import { fishbowl } from './api';
  import Bots from './Bots.svelte';
  import BenchTest from './BenchTest.svelte';
  import Results from './Results.svelte';
  import Links from './Links.svelte';
  import ApiRef from './ApiRef.svelte';
  import { scope, loadProfiles as loadScope, pickProfile, loadShards, inUse, multi, colorOf, jumpToMemory, roomView } from './scope.svelte';

  // The sidebar's groups; each fixed tab can be hidden in Settings → Tabs, own tabs (web pages) go to Reference.
  // Lab is for local test servers: shown only when there is a local profile.
  type Group = 'live' | 'data' | 'lab' | 'ref';
  const FIXED: { id: string; label: string; group: Group }[] = [
    { id: 'control', label: 'Control', group: 'live' },
    { id: 'empire', label: 'Empire', group: 'live' },
    { id: 'power', label: 'Power creeps', group: 'live' },
    { id: 'world', label: 'World map', group: 'live' },
    { id: 'history', label: 'Stats', group: 'data' },
    { id: 'memory', label: 'Memory', group: 'data' },
    { id: 'market', label: 'Market', group: 'data' },
    { id: 'rankings', label: 'Rankings', group: 'data' },
    { id: 'tests', label: 'Tests', group: 'lab' },
    { id: 'bots', label: 'Bots', group: 'lab' },
    { id: 'links', label: 'Links', group: 'ref' },
    { id: 'api', label: 'API', group: 'ref' },
  ];
  const GROUPS: { id: Group; label: string }[] = [
    { id: 'live', label: 'Live' },
    { id: 'data', label: 'Bot data' },
    { id: 'lab', label: 'Lab · local servers' },
    { id: 'ref', label: 'Reference' },
  ];
  let prefs = $state<UiPrefs>({ hidden: [], tabs: [] });
  ui.prefs().then((v) => (prefs = v.prefs)).catch(() => {});
  const TABS = $derived([
    ...FIXED.filter((t) => !prefs.hidden.includes(t.id) && (t.group !== 'lab' || locals.length > 0)),
    ...prefs.tabs.map((t, i) => ({ id: `web:${i}`, label: t.name, group: 'ref' as Group })),
    { id: 'settings', label: 'Settings', group: null },
  ]);
  /** Lab tabs work on local servers; with another profile picked they are dimmed (they still open). */
  const labDimmed = $derived(!scope.profiles.find((p) => p.name === scope.profile)?.local);
  const webTab = (id: string) => (id.startsWith('web:') ? prefs.tabs[Number(id.slice(4))] : undefined);

  const ACRONYM = 'Screeps Telemetry, Insights, Logs, Launcher, Spectator, Unattended Integration Testing';

  let tab = $state('control');
  // Tests: what the runs found out, then a part for each kind of test: they ask for different things.
  type TestsPart = 'results' | 'speedrun' | 'scenario' | 'duel';
  const TEST_PARTS: { id: TestsPart; label: string; tip: string }[] = [
    { id: 'results', label: 'Results', tip: 'Results of all tests, by bot and by test' },
    { id: 'speedrun', label: 'Speedrun', tip: 'How fast a bot reaches a room level, on the benchmark server' },
    { id: 'scenario', label: 'Scenario', tip: "Situations you set up in a local server's world, with checks" },
    { id: 'duel', label: 'Duel', tip: 'Two bots against each other, on the benchmark server' },
  ];
  // What was open last ('scenarios' while the three were one list).
  const savedPart = localStorage.getItem('stillsuit.testsPart');
  let testsPart = $state<TestsPart>(savedPart === 'scenarios' ? 'scenario' : TEST_PARTS.find((p) => p.id === savedPart)?.id ?? 'results');
  $effect(() => localStorage.setItem('stillsuit.testsPart', testsPart));
  let settingsSection = $state<'profiles' | 'servers' | 'rooms' | 'voice' | 'tabs' | 'appearance' | 'transfer' | 'diagnostics' | 'about'>('profiles');
  // A tab that was hidden or removed: on to the first one shown (Settings at the latest).
  $effect(() => {
    if (!TABS.some((t) => t.id === tab)) tab = TABS[0].id;
  });
  let wizard = $state(false);
  let profiles = $state<ProfileView[]>([]);
  let scenarioProfile = $state('');
  let openProfile = $state<string | null>(null);
  function showProfile(name: string) {
    openProfile = name;
    settingsSection = 'profiles';
    tab = 'settings';
  }

  const locals = $derived(profiles.filter((p) => p.local));

  async function loadProfiles() {
    profiles = await api.profiles().catch(() => []);
    if (!locals.some((p) => p.name === scenarioProfile)) scenarioProfile = locals[0]?.name ?? '';
    await loadScope();
  }

  /** After any profile change: tell the Control tab and reload our own list (and the shards: colours may change). */
  async function changed() {
    await loadProfiles();
    await loadShards();
    await emit('refresh');
  }
  // Shards come and go (a new room on another shard): look again every ten minutes.
  setInterval(loadShards, 600_000);
  /** The stripe on top: which shard you act on, when one of several is picked. */
  const stripe = $derived(multi() && scope.shard ? colorOf(scope.shard) : '');

  setup.firstRun().then((first) => (wizard = first)).catch(() => {});
  loadProfiles();

  // A benchmark run made its bot's player: the profile "bench" (new with the first run) is logged in as it now. What
  // shows that profile starts over with the new login, so the run can be watched.
  listen<string>('bench-player', async (e) => {
    await changed();
    const st = await fishbowl.status().catch(() => null);
    if (st?.profile !== 'bench') return;
    await fishbowl.start('bench').catch(() => {});
    await fishbowl.pick(e.payload).catch(() => {});
  }).catch(() => {});

  /** A scenario's room: the whole app looks at its profile, not only the room view. */
  async function showScenarioRoom(profile: string, room: string) {
    if (scope.profile !== profile && scope.profiles.some((p) => p.name === profile)) await pickProfile(profile);
    await showRoom(profile, room);
  }

  /** From the Empire tab: follow the profile in the room view if it does not already, show the room, go to Control. */
  async function showRoom(profile: string, room: string, shard: string | null = null) {
    await fishbowl.follow(profile, shard).catch(() => {});
    await fishbowl.pick(room).catch(() => {});
    if (TABS.some((t) => t.id === 'control')) tab = 'control';
  }
  // The same for links elsewhere in this window, which report a failed pick themselves.
  roomView.show = async (profile, room, shard = null, select = null) => {
    await fishbowl.follow(profile, shard);
    if (select) scope.select = { room, id: select };
    await fishbowl.pick(room);
    if (TABS.some((t) => t.id === 'control')) tab = 'control';
  };

  // From the room view (also its own window): a memory path to show in the Memory tab.
  listen<{ profile: string; shard: string | null; path: string }>('open-memory', async (e) => {
    await jumpToMemory(e.payload);
    if (TABS.some((t) => t.id === 'memory')) tab = 'memory';
  }).catch(() => {});

  let help = $state(false);
  /** Typing somewhere: keys belong to the field. */
  const typing = (t: EventTarget | null) =>
    t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement || (t instanceof HTMLElement && t.isContentEditable);

  function onKey(e: KeyboardEvent) {
    if (e.key === '?' && !e.ctrlKey && !e.metaKey && !e.altKey && !typing(e.target) && !wizard) {
      help = !help;
      e.preventDefault();
      return;
    }
    if (!(e.ctrlKey || e.metaKey)) return;
    const i = Number(e.key) - 1;
    if (i >= 0 && i < TABS.length) {
      tab = TABS[i].id;
      e.preventDefault();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="shell">
  <nav aria-label="Sections">
    <abbr class="brand" title={ACRONYM}>STILLSUIT</abbr>
    <span class="side-label">Profile</span>
    <ProfileSwitcher onpick={pickProfile} onadd={() => { settingsSection = 'profiles'; tab = 'settings'; }} />
    {#if multi()}
      <div class="shards" role="group" aria-label="Shard">
        <button class="chip" class:on={scope.shard === ''} aria-pressed={scope.shard === ''} onclick={() => (scope.shard = '')}>All shards</button>
        {#each inUse() as s (s.name)}
          <button class="chip" class:on={scope.shard === s.name} aria-pressed={scope.shard === s.name} style:--c={s.color}
            title="{s.rooms} rooms{s.reserved ? `, ${s.reserved} reserved` : ''} · CPU {s.cpu ?? '?'}" onclick={() => (scope.shard = s.name)}>
            <i class="sdot" style:background={s.color}></i>{s.name} · {s.rooms}
          </button>
        {/each}
      </div>
    {/if}
    <div class="groups">
      {#each GROUPS as g (g.id)}
        {@const items = TABS.filter((t) => t.group === g.id)}
        {#if items.length}
          <div class="group" class:dim={g.id === 'lab' && labDimmed}>
            <div class="group-label">{g.label}</div>
            {#each items as t (t.id)}
              <button role="tab" aria-selected={tab === t.id} class:active={tab === t.id} onclick={() => (tab = t.id)} title={TABS.indexOf(t) < 9 ? `Ctrl+${TABS.indexOf(t) + 1}` : undefined}>{t.label}</button>
            {/each}
          </div>
        {/if}
      {/each}
    </div>
    <div class="bottom">
      <button role="tab" aria-selected={tab === 'settings'} class:active={tab === 'settings'} onclick={() => (tab = 'settings')} title={TABS.length <= 9 ? `Ctrl+${TABS.length}` : undefined}>Settings</button>
      <div class="row">
        <button class="ghost help-btn" onclick={() => (help = true)} title="Help and keys (?)" aria-label="Help">?</button>
        <button class="ghost" onclick={() => (wizard = true)}>Setup wizard</button>
      </div>
    </div>
  </nav>

  <div class="main">
  {#if stripe}<div class="stripe" style:background={stripe} title="Acting on {scope.shard}"></div>{/if}
  <div class="content">
    <!-- Control stays mounted so its console and status keep running while another tab is open. -->
    <div class="pane" hidden={tab !== 'control'}><Control /></div>
    {#if tab === 'tests'}
      <div class="pane">
        <div class="parts" role="tablist" aria-label="Tests">
          {#each TEST_PARTS as p (p.id)}
            <button role="tab" aria-selected={testsPart === p.id} class:active={testsPart === p.id} onclick={() => (testsPart = p.id)} title={p.tip}>{p.label}</button>
          {/each}
        </div>
      {#if testsPart === 'results'}
        <Results />
      {:else if testsPart !== 'scenario'}
        <div class="narrow">
          {#key testsPart}
            <BenchTest kind={testsPart === 'duel' ? 'duel' : 'benchmark'} profile={locals.length ? scenarioProfile : ''} onroom={showScenarioRoom} onbots={() => (tab = 'bots')} />
          {/key}
        </div>
      {:else}
      <div class="narrow">
        {#if !locals.length}
          <p class="muted small">Scenarios change the world, so they run only on local test servers: add a local profile in
            <button class="link" onclick={() => { settingsSection = 'profiles'; tab = 'settings'; }}>Settings → Profiles</button> or with the setup wizard.
            Speedruns and duels run on the benchmark server without one.</p>
        {/if}
        <Scenarios profile={locals.length ? scenarioProfile : ''} local={!!locals.length} worlds={locals.map((p) => ({ name: p.name, url: p.url }))}
          onworld={(n) => (scenarioProfile = n)} onroom={showScenarioRoom} onprofile={showProfile} onbots={() => (tab = 'bots')} />
      </div>
      {/if}
      </div>
    {:else if tab === 'empire'}
      <div class="pane"><Empire onshow={showRoom} /></div>
    {:else if tab === 'power'}
      <div class="pane"><PowerCreeps onshow={showRoom} /></div>
    {:else if tab === 'world'}
      <div class="pane fill"><WorldMap onshow={showRoom} /></div>
    {:else if tab === 'history'}
      <div class="pane"><Stats /></div>
    {:else if tab === 'market'}
      <div class="pane fill"><Market /></div>
    {:else if tab === 'rankings'}
      <div class="pane fill"><Rankings /></div>
    {:else if tab === 'memory'}
      <div class="pane fill"><Memory /></div>
    {:else if tab === 'bots'}
      <div class="pane"><Bots /></div>
    {:else if tab === 'links'}
      <div class="pane"><Links /></div>
    {:else if tab === 'api'}
      <div class="pane fill"><ApiRef /></div>
    {:else if tab === 'settings'}
      <div class="pane"><Settings bind:section={settingsSection} bind:openProfile {profiles} onprofiles={changed} {prefs} onprefs={(p) => (prefs = p)} /></div>
    {:else if webTab(tab)}
      <div class="pane fill"><WebTab tab={webTab(tab)!} /></div>
    {/if}
  </div>

  </div>

  {#if help}<Help current={tab.startsWith('web:') ? '' : tab} onclose={() => (help = false)} />{/if}

  {#if wizard}
    <Wizard
      onclose={async () => {
        wizard = false;
        await changed();
      }}
    />
  {/if}
</div>

<style>
  .shell { display: flex; height: 100%; }
  nav { flex: none; width: 210px; display: flex; flex-direction: column; gap: 6px; padding: 12px 10px; border-right: 1px solid var(--line); background: var(--panel); overflow-y: auto; }
  .brand { font-weight: 700; letter-spacing: 0.12em; color: var(--accent); text-decoration: none; cursor: help; margin: 0 6px 6px; }
  .side-label { font-size: 11px; color: var(--muted); margin: 0 6px; }
  .shards { display: flex; flex-wrap: wrap; gap: 4px; margin: 4px 4px 0; }
  .chip { font-size: 12px; padding: 2px 9px; border-radius: 999px; background: none; display: inline-flex; align-items: center; gap: 5px; }
  .chip.on { border-color: var(--c, var(--accent)); color: var(--text); background: var(--panel-2); }
  .sdot { width: 9px; height: 9px; border-radius: 50%; display: inline-block; }
  .groups { display: flex; flex-direction: column; gap: 10px; margin-top: 8px; }
  .group { display: flex; flex-direction: column; gap: 1px; }
  .group.dim [role='tab'] { color: var(--muted); }
  .group-label { font-size: 11px; letter-spacing: 0.08em; text-transform: uppercase; color: var(--muted); margin: 0 8px 2px; }
  [role='tab'] { text-align: left; background: none; border: 1px solid transparent; padding: 5px 10px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  [role='tab'].active { border-color: var(--line); background: var(--panel-2); color: var(--accent); }
  .bottom { margin-top: auto; padding-top: 12px; display: flex; flex-direction: column; gap: 6px; }
  .row { display: flex; align-items: center; gap: 6px; }
  .ghost { background: none; white-space: nowrap; flex: none; }
  .help-btn { width: 30px; padding: 4px 0; font-weight: 700; border-radius: 50%; }
  .main { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .stripe { height: 3px; flex: none; }
  .content { flex: 1; min-height: 0; }
  .pane { height: 100%; padding: 12px; overflow: auto; }
  .pane[hidden] { display: none; }
  .pane.fill { overflow: hidden; }
  .narrow { max-width: 760px; }
  .parts { display: flex; gap: 4px; margin-bottom: 12px; }
  .parts button { background: none; border: 1px solid var(--line); padding: 3px 10px; }
  .parts button.active { border-color: var(--accent); background: var(--panel-2); color: var(--accent); }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; text-decoration: underline; }
</style>
