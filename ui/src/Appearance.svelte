<script lang="ts">
  // Settings → Appearance: light or dark and the highlight colour. Takes effect at once, in every window.
  import { BOTS, CARDS, DEFAULT_ACCENT, PRESETS, TAGS, nearWarning, setAccent, setTheme, storedAccent, storedTheme, type Theme } from './theme';
  import ColorChoices from './ColorChoices.svelte';
  import type { ProfileView } from './api';
  import ShardColors from './ShardColors.svelte';

  let { profiles, onprofiles }: { profiles: ProfileView[]; onprofiles: () => void } = $props();
  // Shard colours belong to an MMO profile; with several, pick which.
  const mmo = $derived(profiles.filter((p) => p.kind === 'mmo'));
  let shardProfile = $state('');
  $effect(() => {
    if (!mmo.some((p) => p.name === shardProfile)) shardProfile = mmo[0]?.name ?? '';
  });
  const picked = $derived(mmo.find((p) => p.name === shardProfile));

  const THEMES: { id: Theme; label: string; hint: string }[] = [
    { id: 'auto', label: 'Auto', hint: 'follows the system and switches along with it' },
    { id: 'light', label: 'Light', hint: '' },
    { id: 'dark', label: 'Dark', hint: '' },
  ];

  let theme = $state<Theme>(storedTheme());
  let accent = $state<string>(storedAccent() ?? DEFAULT_ACCENT);

  function pickTheme(t: Theme) {
    theme = t;
    setTheme(t);
  }
  function pickAccent(c: string) {
    accent = c.toLowerCase();
    setAccent(accent);
  }
</script>

<div class="appearance">
  <section>
    <h3>Light or dark</h3>
    <div class="choices" role="radiogroup" aria-label="Light or dark">
      {#each THEMES as t (t.id)}
        <label class="check">
          <input type="radio" name="theme" checked={theme === t.id} onchange={() => pickTheme(t.id)} />
          {t.label}{#if t.hint}<span class="small muted"> — {t.hint}</span>{/if}
        </label>
      {/each}
    </div>
    <p class="small muted">The room view stays dark, like the game.</p>
  </section>

  <section>
    <h3>Highlight colour</h3>
    <p class="small muted">Buttons, the active tab, links and marks. In light mode a darker shade of it is used where needed, so it stays readable.</p>
    <div class="row">
      {#each PRESETS as c (c)}
        <button class="swatch" class:on={accent === c} style:background={c} aria-label="Highlight {c}" aria-pressed={accent === c} onclick={() => pickAccent(c)}></button>
      {/each}
      <label class="own">Own colour <input type="color" value={accent} oninput={(e) => pickAccent((e.target as HTMLInputElement).value)} /></label>
      <button onclick={() => pickAccent(DEFAULT_ACCENT)} disabled={accent === DEFAULT_ACCENT}>Reset</button>
    </div>
    {#if nearWarning(accent)}
      <p class="small warn">This colour is close to the warning colour, so warnings stand out less.</p>
    {/if}
    <div class="row sample">
      <button class="primary">Primary button</button>
      <button>Button</button>
      <span class="link-sample">A link</span>
    </div>
  </section>

  <ColorChoices group={CARDS} title="Room data: Tools and Memory" look="card" colourful="Tools brown, Memory green"
    labels={{ tools: 'Tools', memory: 'Memory' }}
    intro="The panel of a clicked tile (Control → Room data, and the room view window) lists what is there, then Tools and Memory. In a colour of their own they are easier to find." />

  <ColorChoices group={TAGS} title="Tags in Tests" look="tag" colourful="scenario teal, benchmark blue, duel red, shipped violet"
    labels={{ scenario: 'scenario', benchmark: 'benchmark', duel: 'duel', shipped: 'shipped' }}
    intro="The marks beside a test in Tests → Scenarios and Results: what kind it is, and whether it ships with STILLSUIT." />

  <ColorChoices group={BOTS} title="Bots: my bots and open-source bots" look="card" colourful="my bots blue, open-source bots violet"
    labels={{ mine: 'My bots', open: 'Open-source bots' }}
    intro="The two groups in the Bots tab: a heading block in their colour, and a coloured edge on each bot of the group." />

  <section>
    <h3>Shard colours</h3>
    <p class="small muted">Each MMO shard you use has a colour, shown wherever shards are told apart (sidebar, console, Empire, Market,
      room view, Stats). ↺ goes back to the colour STILLSUIT picks.</p>
    {#if !mmo.length}
      <p class="small muted">No MMO profile yet (Settings → Profiles).</p>
    {:else}
      {#if mmo.length > 1}
        <label class="pick">Profile
          <select bind:value={shardProfile}>
            {#each mmo as p (p.name)}<option value={p.name}>{p.name}</option>{/each}
          </select>
        </label>
      {/if}
      {#if picked && !picked.login}
        <p class="small muted">Profile {picked.name} is not logged in, so its shards are unknown (Settings → Profiles → Login).</p>
      {:else if picked}
        <ShardColors profile={picked.name} start={picked.shard} onchange={onprofiles} />
      {/if}
    {/if}
  </section>
  <p class="small muted">Light or dark and the highlight colour are stored with the view choices; shard colours with the profile. Both go
    along with Export / import.</p>
</div>

<style>
  .appearance { display: flex; flex-direction: column; gap: 12px; max-width: 760px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { margin: 0 0 6px; font-size: 14px; }
  .choices { display: flex; flex-direction: column; gap: 4px; }
  .row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .swatch { width: 26px; height: 26px; padding: 0; border-radius: 50%; border: 2px solid var(--line); }
  .swatch.on { border-color: var(--text); box-shadow: 0 0 0 2px var(--bg) inset; }
  .own { display: inline-flex; align-items: center; gap: 6px; margin-left: 6px; }
  .own input { width: 36px; height: 26px; padding: 0; border: 1px solid var(--line); background: none; }
  .sample { margin-top: 10px; }
  .link-sample { color: var(--accent); text-decoration: underline; }
  .warn { color: var(--warn); }
  .check { display: flex; align-items: center; gap: 6px; margin: 2px 0; }
  .small { font-size: 12.5px; }
  .pick { display: inline-flex; align-items: center; gap: 6px; margin-bottom: 6px; }
</style>
