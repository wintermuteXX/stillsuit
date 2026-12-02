<script lang="ts">
  import { emit } from '@tauri-apps/api/event';
  import { getVersion } from '@tauri-apps/api/app';
  import { api, setup, ui, type ProfileView, type UiPrefs } from './api';
  import Control from './Control.svelte';
  import Scenarios from './Scenarios.svelte';
  import Wizard from './Wizard.svelte';
  import Settings from './Settings.svelte';
  import WebTab from './WebTab.svelte';
  import Memory from './Memory.svelte';
  import Empire from './Empire.svelte';
  import History from './History.svelte';
  import Market from './Market.svelte';
  import Help from './Help.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { fishbowl } from './api';
  import Bots from './Bots.svelte';
  import Highscores from './Highscores.svelte';
  import Links from './Links.svelte';
  import ApiRef from './ApiRef.svelte';

  // Fixed tabs (each can be hidden in Settings → Tabs); own tabs (web pages) come before Settings.
  const FIXED: { id: string; label: string }[] = [
    { id: 'control', label: 'Control' },
    { id: 'empire', label: 'Empire' },
    { id: 'history', label: 'History' },
    { id: 'memory', label: 'Memory' },
    { id: 'market', label: 'Market' },
    { id: 'scenarios', label: 'Scenarios' },
    { id: 'highscores', label: 'Highscores' },
    { id: 'bots', label: 'Bots' },
    { id: 'links', label: 'Links' },
    { id: 'api', label: 'API' },
  ];
  let prefs = $state<UiPrefs>({ hidden: [], tabs: [] });
  ui.prefs().then((v) => (prefs = v.prefs)).catch(() => {});
  const TABS = $derived([
    ...FIXED.filter((t) => !prefs.hidden.includes(t.id)),
    ...prefs.tabs.map((t, i) => ({ id: `web:${i}`, label: t.name })),
    { id: 'settings', label: 'Settings' },
  ]);
  const webTab = (id: string) => (id.startsWith('web:') ? prefs.tabs[Number(id.slice(4))] : undefined);

  const ACRONYM = 'Screeps Telemetry, Insights, Logs, Launcher, Spectator, Unattended Integration Testing';
  let version = $state('');
  getVersion().then((v) => (version = v)).catch(() => (version = 'dev'));

  let tab = $state('control');
  let settingsSection = $state<'profiles' | 'rooms' | 'tabs' | 'diagnostics' | 'about'>('profiles');
  // A tab that was hidden or removed: on to the first one shown (Settings at the latest).
  $effect(() => {
    if (!TABS.some((t) => t.id === tab)) tab = TABS[0].id;
  });
  let wizard = $state(false);
  let profiles = $state<ProfileView[]>([]);
  let scenarioProfile = $state('');

  const locals = $derived(profiles.filter((p) => p.local));

  async function loadProfiles() {
    profiles = await api.profiles().catch(() => []);
    if (!locals.some((p) => p.name === scenarioProfile)) scenarioProfile = locals[0]?.name ?? '';
  }

  /** After any profile change: tell the Control tab and reload our own list. */
  async function changed() {
    await loadProfiles();
    await emit('refresh');
  }

  setup.firstRun().then((first) => (wizard = first)).catch(() => {});
  loadProfiles();

  /** From the Empire tab: follow the profile in the room view if it does not already, show the room, go to Control. */
  async function showRoom(profile: string, room: string) {
    const st = await fishbowl.status().catch(() => null);
    if (st?.profile !== profile) await invoke('fishbowl_start', { name: profile }).catch(() => {});
    await fishbowl.pick(room).catch(() => {});
    if (TABS.some((t) => t.id === 'control')) tab = 'control';
  }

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
    <div role="tablist" class="tabs">
      {#each TABS.filter((t) => t.id !== 'settings') as t, i (t.id)}
        <button role="tab" aria-selected={tab === t.id} class:active={tab === t.id} onclick={() => (tab = t.id)} title="Ctrl+{i + 1}">
          {t.label}
        </button>
      {/each}
    </div>
    <!-- Settings stays in sight even when the other tabs scroll: it is the way back to hidden ones. -->
    <div role="tablist" class="pinned">
      <button role="tab" aria-selected={tab === 'settings'} class:active={tab === 'settings'} onclick={() => (tab = 'settings')} title="Ctrl+{TABS.length}">Settings</button>
    </div>
    <span class="grow"></span>
    {#if version}<span class="version" title="STILLSUIT version">v{version}</span>{/if}
    <button class="ghost help-btn" onclick={() => (help = true)} title="Help and keys (?)" aria-label="Help">?</button>
    <button class="ghost" onclick={() => (wizard = true)}>Setup wizard</button>
  </nav>

  <div class="content">
    <!-- Control stays mounted so its console and status keep running while another tab is open. -->
    <div class="pane" hidden={tab !== 'control'}><Control /></div>
    {#if tab === 'scenarios'}
      <div class="pane narrow">
        {#if locals.length}
          <label class="pick">Run on
            <select bind:value={scenarioProfile}>
              {#each locals as p (p.name)}<option value={p.name}>{p.name} · {p.url}</option>{/each}
            </select>
          </label>
          <Scenarios profile={scenarioProfile} local={true} />
        {:else}
          <p class="muted">Scenarios change the world, so they run only on local test servers. Add a local profile in
            <button class="link" onclick={() => { settingsSection = 'profiles'; tab = 'settings'; }}>Settings → Profiles</button> or with the setup wizard.</p>
        {/if}
      </div>
    {:else if tab === 'empire'}
      <div class="pane"><Empire onshow={showRoom} /></div>
    {:else if tab === 'history'}
      <div class="pane"><History /></div>
    {:else if tab === 'market'}
      <div class="pane fill"><Market /></div>
    {:else if tab === 'memory'}
      <div class="pane fill"><Memory /></div>
    {:else if tab === 'highscores'}
      <div class="pane"><Highscores /></div>
    {:else if tab === 'bots'}
      <div class="pane"><Bots /></div>
    {:else if tab === 'links'}
      <div class="pane"><Links /></div>
    {:else if tab === 'api'}
      <div class="pane fill"><ApiRef /></div>
    {:else if tab === 'settings'}
      <div class="pane"><Settings bind:section={settingsSection} {profiles} onprofiles={changed} {prefs} onprefs={(p) => (prefs = p)} /></div>
    {:else if webTab(tab)}
      <div class="pane fill"><WebTab tab={webTab(tab)!} /></div>
    {/if}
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
  .shell { display: flex; flex-direction: column; height: 100%; }
  nav { display: flex; align-items: center; gap: 16px; padding: 8px 12px; border-bottom: 1px solid var(--line); background: var(--panel); }
  .brand { font-weight: 700; letter-spacing: 0.12em; color: var(--accent); text-decoration: none; cursor: help; }
  .version { font: 12px var(--mono); color: var(--muted); }
  /* Many tabs: the bar scrolls sideways instead of pushing the buttons on the right out of line. */
  [role='tablist'] { display: flex; gap: 4px; }
  .tabs { min-width: 0; flex: 0 1 auto; overflow-x: auto; scrollbar-width: thin; }
  .pinned { flex: none; margin-left: -12px; }
  [role='tab'] { white-space: nowrap; flex: none; }
  [role='tab'] { background: none; border: 1px solid transparent; padding: 4px 10px; }
  [role='tab'].active { border-color: var(--line); background: var(--panel-2); color: var(--accent); }
  .grow { flex: 1; }
  .ghost { background: none; white-space: nowrap; flex: none; }
  .help-btn { width: 30px; padding: 4px 0; font-weight: 700; border-radius: 50%; }
  .brand, .version { flex: none; }
  .content { flex: 1; min-height: 0; }
  .pane { height: 100%; padding: 12px; overflow: auto; }
  .pane[hidden] { display: none; }
  .pane.fill { overflow: hidden; }
  .narrow { max-width: 760px; }
  .pick { display: flex; align-items: center; gap: 8px; margin-bottom: 12px; }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; text-decoration: underline; }
</style>
