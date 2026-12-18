<script lang="ts">
  // Settings → Appearance: light or dark and the highlight colour. Takes effect at once, in every window.
  import { CARD_DEFAULTS, DEFAULT_ACCENT, PRESETS, nearWarning, setAccent, setCards, setTheme, storedAccent, storedCards, storedTheme, type CardColors, type Theme } from './theme';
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

  // The room data panel (Control → Room data, and the room view window): Tools and Memory in a colour of their own.
  const CARD_MODES: { id: CardColors; label: string; hint: string }[] = [
    { id: 'grey', label: 'Grey', hint: 'like the other cards (default)' },
    { id: 'colourful', label: 'Colourful', hint: 'Tools brown, Memory green' },
    { id: 'custom', label: 'Own colours', hint: '' },
  ];
  const cardsNow = storedCards();
  let cardMode = $state<CardColors>(cardsNow.mode);
  let toolsColor = $state(cardsNow.tools);
  let memoryColor = $state(cardsNow.memory);
  const shownCards = $derived(cardMode === 'grey' ? null : cardMode === 'colourful' ? CARD_DEFAULTS : { tools: toolsColor, memory: memoryColor });
  function pickCards(m: CardColors) {
    cardMode = m;
    setCards(m);
  }
  function ownCard(which: 'tools' | 'memory', c: string) {
    if (which === 'tools') toolsColor = c.toLowerCase();
    else memoryColor = c.toLowerCase();
    cardMode = 'custom';
    setCards('custom', { [which]: c });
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

  <section>
    <h3>Room data: Tools and Memory</h3>
    <p class="small muted">The panel of a clicked tile (Control → Room data, and the room view window) lists what is there, then
      Tools and Memory. In a colour of their own they are easier to find.</p>
    <div class="choices" role="radiogroup" aria-label="Colours of Tools and Memory">
      {#each CARD_MODES as m (m.id)}
        <label class="check">
          <input type="radio" name="cards" checked={cardMode === m.id} onchange={() => pickCards(m.id)} />
          {m.label}{#if m.hint}<span class="small muted"> — {m.hint}</span>{/if}
        </label>
      {/each}
    </div>
    {#if cardMode === 'custom'}
      <div class="row own-cards">
        <label class="own">Tools <input type="color" value={toolsColor} oninput={(e) => ownCard('tools', (e.target as HTMLInputElement).value)} /></label>
        <label class="own">Memory <input type="color" value={memoryColor} oninput={(e) => ownCard('memory', (e.target as HTMLInputElement).value)} /></label>
        <button onclick={() => { ownCard('tools', CARD_DEFAULTS.tools); ownCard('memory', CARD_DEFAULTS.memory); }}
          disabled={toolsColor === CARD_DEFAULTS.tools && memoryColor === CARD_DEFAULTS.memory}>Reset</button>
      </div>
    {/if}
    <div class="row sample cards">
      {#each [['Tools', shownCards?.tools], ['Memory', shownCards?.memory]] as [name, c] (name)}
        <span class="card-sample" class:tinted={!!c} style:--card={c}>{name}</span>
      {/each}
    </div>
  </section>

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
  .own-cards { margin-top: 6px; }
  .own-cards .own { margin-left: 0; }
  .card-sample { flex: 1; max-width: 180px; padding: 6px 10px; border: 1px solid var(--line); border-radius: 6px; font-weight: 600; font-size: 13px; }
  .card-sample.tinted { border-color: color-mix(in srgb, var(--card) 75%, transparent); background: color-mix(in srgb, var(--card) 12%, transparent);
    color: color-mix(in srgb, var(--card) 70%, var(--text)); }
</style>
