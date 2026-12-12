<script lang="ts">
  import { ui, type ProfileView, type UiPrefs } from './api';
  import Profiles from './Profiles.svelte';
  import Rooms from './Rooms.svelte';
  import Diagnostics from './Diagnostics.svelte';
  import About from './About.svelte';
  import Transfer from './Transfer.svelte';
  import VoiceRules from './VoiceRules.svelte';
  import Piper from './Piper.svelte';
  import Appearance from './Appearance.svelte';
  import Servers from './Servers.svelte';

  type Section = 'profiles' | 'servers' | 'rooms' | 'voice' | 'tabs' | 'appearance' | 'transfer' | 'diagnostics' | 'about';
  let {
    section = $bindable<Section>('profiles'),
    openProfile = $bindable<string | null>(null),
    profiles,
    onprofiles,
    prefs,
    onprefs,
    onbots,
}: { section?: Section; openProfile?: string | null; onbots?: () => void; profiles: ProfileView[]; onprofiles: () => void; prefs: UiPrefs; onprefs: (p: UiPrefs) => void } = $props();

  // openProfile: a profile to open in Profiles (Servers after moving a server in, Scenarios when one lacks a login).

  const SECTIONS: { id: Section; label: string }[] = [
    { id: 'profiles', label: 'Profiles' },
    { id: 'servers', label: 'Servers' },
    { id: 'rooms', label: 'Rooms' },
    { id: 'voice', label: 'Voice' },
    { id: 'tabs', label: 'Tabs' },
    { id: 'appearance', label: 'Appearance' },
    { id: 'transfer', label: 'Export / import' },
    { id: 'diagnostics', label: 'Diagnostics' },
    { id: 'about', label: 'About' },
  ];
  // Every tab can be hidden except Settings, which is the way back.
  const HIDEABLE = [
    { id: 'control', label: 'Control' },
    { id: 'empire', label: 'Empire' },
    { id: 'power', label: 'Power creeps' },
    { id: 'world', label: 'World map' },
    { id: 'history', label: 'Stats' },
    { id: 'memory', label: 'Memory' },
    { id: 'market', label: 'Market' },
    { id: 'rankings', label: 'Rankings' },
    { id: 'scenarios', label: 'Scenarios' },
    { id: 'highscores', label: 'Highscores' },
    { id: 'bots', label: 'Bots' },
    { id: 'links', label: 'Links' },
    { id: 'api', label: 'API' },
  ];

  // Tabs: edited on a copy, saved with the button.
  let draft = $state<UiPrefs>({ hidden: [], tabs: [] });
  let file = $state('');
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let adding = $state({ name: '', url: 'https://' });

  ui.prefs().then((v) => {
    file = v.file;
    if (v.problem) msg = { text: `Could not read the settings: ${v.problem}`, error: true };
  }).catch(() => {});
  $effect(() => {
    draft = structuredClone($state.snapshot(prefs));
  });

  function toggle(id: string) {
    draft.hidden = draft.hidden.includes(id) ? draft.hidden.filter((h) => h !== id) : [...draft.hidden, id];
  }
  function add() {
    const name = adding.name.trim();
    const url = adding.url.trim();
    if (!name || !/^https:\/\/\S+$/.test(url)) {
      msg = { text: 'A name and an https address are needed.', error: true };
      return;
    }
    draft.tabs = [...draft.tabs, { name, url }];
    adding = { name: '', url: 'https://' };
    msg = null;
  }
  function move(i: number, by: number) {
    const t = [...draft.tabs];
    const j = i + by;
    if (j < 0 || j >= t.length) return;
    [t[i], t[j]] = [t[j], t[i]];
    draft.tabs = t;
  }
  async function save() {
    try {
      await ui.save($state.snapshot(draft));
      onprefs($state.snapshot(draft));
      msg = { text: 'Saved.', error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }
</script>

<div class="settings">
  <div class="sections" role="tablist" aria-label="Settings">
    {#each SECTIONS as s (s.id)}
      <button role="tab" aria-selected={section === s.id} class:active={section === s.id} onclick={() => (section = s.id)}>{s.label}</button>
    {/each}
  </div>

  {#if section === 'profiles'}
    {#key openProfile}<Profiles onchange={onprofiles} select={openProfile} {onbots} />{/key}
  {:else if section === 'rooms'}
    <Rooms {profiles} />
  {:else if section === 'voice'}
    <div class="voice"><Piper /><VoiceRules {profiles} /></div>
  {:else if section === 'servers'}
    <Servers {onprofiles} onopenprofile={(n) => { openProfile = n; section = 'profiles'; }} />
  {:else if section === 'appearance'}
    <Appearance {profiles} {onprofiles} />
  {:else if section === 'transfer'}
    <Transfer />
  {:else if section === 'diagnostics'}
    <Diagnostics />
  {:else if section === 'about'}
    <About />
  {:else}
    <div class="tabs">
      <section>
        <h3>Shown tabs</h3>
        <p class="small muted">Settings always stays. A hidden Control tab keeps its console and status running.</p>
        {#each HIDEABLE as h (h.id)}
          <label class="check"><input type="checkbox" checked={!draft.hidden.includes(h.id)} onchange={() => toggle(h.id)} /> {h.label}</label>
        {/each}
      </section>

      <section>
        <h3>Own tabs</h3>
        <p class="small muted">A web page as a tab, e.g. a wiki page, a stats dashboard or a planner. Only https addresses.</p>
        {#if draft.tabs.length}
          <ul>
            {#each draft.tabs as t, i (i)}
              <li>
                <input bind:value={t.name} aria-label="Tab name" />
                <input class="url" bind:value={t.url} aria-label="Address" />
                <button onclick={() => move(i, -1)} disabled={i === 0} title="Move left">↑</button>
                <button onclick={() => move(i, 1)} disabled={i === draft.tabs.length - 1} title="Move right">↓</button>
                <button onclick={() => (draft.tabs = draft.tabs.filter((_, j) => j !== i))} title="Remove">✕</button>
              </li>
            {/each}
          </ul>
        {/if}
        <div class="row">
          <input bind:value={adding.name} placeholder="Name" aria-label="New tab name" />
          <input class="url" bind:value={adding.url} placeholder="https://…" aria-label="New tab address" onkeydown={(e) => e.key === 'Enter' && add()} />
          <button onclick={add}>Add</button>
        </div>
      </section>

      <div class="row">
        <button class="primary" onclick={save}>Save</button>
        {#if msg}<span class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</span>{/if}
      </div>
      {#if file}<p class="small muted">Stored in <code>{file}</code>.</p>{/if}
    </div>
  {/if}
</div>

<style>
  .settings { display: flex; flex-direction: column; gap: 12px; }
  .voice { display: flex; flex-direction: column; gap: 12px; }
  .sections { display: flex; gap: 4px; border-bottom: 1px solid var(--line); padding-bottom: 8px; }
  .sections button { background: none; border: 1px solid transparent; padding: 4px 10px; }
  .sections button.active { border-color: var(--line); background: var(--panel-2); color: var(--accent); }
  .tabs { display: flex; flex-direction: column; gap: 12px; max-width: 760px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { font-size: 13.5px; margin: 0 0 8px; }
  .check { display: flex; align-items: center; gap: 6px; margin: 4px 0; }
  ul { list-style: none; margin: 0 0 8px; padding: 0; display: grid; gap: 6px; }
  li, .row { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  li input:first-child, .row input:first-child { width: 140px; }
  .url { flex: 1; min-width: 200px; font-family: var(--mono); font-size: 12px; }
  .small { font-size: 12.5px; }
  code { font-family: var(--mono); font-size: 12px; word-break: break-all; }
</style>
