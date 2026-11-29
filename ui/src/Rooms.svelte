<script lang="ts">
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { api, fishbowl, type FishbowlConfig, type FishbowlStatus, type Preset, type ProfileView, type Weights } from './api';

  let { profiles }: { profiles: ProfileView[] } = $props();

  const PRESETS: { id: Preset; label: string; about: string }[] = [
    { id: 'balanced', label: 'Balanced', about: 'All parts count the same.' },
    { id: 'combat', label: 'Combat', about: 'Fights and hostiles first.' },
    { id: 'empire', label: 'Empire', about: 'Your own rooms in turn.' },
    { id: 'growth', label: 'Growth', about: 'Construction, new structures, RCL changes.' },
    { id: 'tour', label: 'Tour', about: 'Every candidate in turn, equally.' },
    { id: 'custom', label: 'Custom', about: 'Your own weights below.' },
  ];
  const WEIGHTS: { key: keyof Weights; label: string }[] = [
    { key: 'combat', label: 'Combat (two players fighting)' },
    { key: 'hostiles', label: 'Hostiles in own rooms' },
    { key: 'creeps', label: 'Creep count' },
    { key: 'own', label: 'Own room' },
    { key: 'structures', label: 'New structures' },
    { key: 'events', label: 'Event boosts' },
  ];
  const KINDS = ['attack', 'nuke', 'focus', 'room-lost', 'room-gained', 'rcl'];
  const ROOM = /^[WE]\d{1,3}[NS]\d{1,3}$/;

  let profile = $state('');
  let cfg = $state<FishbowlConfig | null>(null);
  let presetWeights = $state<Record<string, Weights | null>>({});
  let status = $state<FishbowlStatus | null>(null);
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let adding = $state<Record<'pinned' | 'excluded' | 'bookmarks', string>>({ pinned: '', excluded: '', bookmarks: '' });

  const shown = $derived(cfg ? (cfg.preset === 'custom' ? cfg.custom : (presetWeights[cfg.preset] ?? cfg.custom)) : null);
  const live = $derived(status?.profile === profile ? status : null);

  $effect(() => {
    if (!profiles.some((p) => p.name === profile)) profile = (profiles.find((p) => p.is_default) ?? profiles[0])?.name ?? '';
  });

  $effect(() => {
    const p = profile;
    if (!p) return;
    msg = null;
    fishbowl.config(p).then((c) => (cfg = c)).catch((e) => (msg = { text: String(e), error: true }));
  });

  async function refreshStatus() {
    status = await fishbowl.status().catch(() => null);
  }

  fishbowl.presets().then((list) => (presetWeights = Object.fromEntries(list))).catch(() => {});
  refreshStatus();
  const subs = [listen('fishbowl-ranking', refreshStatus), listen('fishbowl-status', refreshStatus), listen('fishbowl-room', refreshStatus)];
  onDestroy(() => subs.forEach((s) => s.then((u) => u())));

  async function save() {
    if (!cfg) return;
    try {
      await fishbowl.save(profile, $state.snapshot(cfg));
      msg = { text: live ? 'Saved; the room view uses it now.' : 'Saved.', error: false };
      refreshStatus();
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }

  function addRoom(list: 'pinned' | 'excluded' | 'bookmarks') {
    if (!cfg) return;
    const r = adding[list].trim().toUpperCase();
    if (!ROOM.test(r)) {
      msg = { text: `not a room name: ${r}`, error: true };
      return;
    }
    if (!cfg[list].includes(r)) cfg[list] = [...cfg[list], r];
    adding[list] = '';
  }

  function toggleIn(list: 'pinned' | 'excluded', room: string) {
    if (!cfg) return;
    cfg[list] = cfg[list].includes(room) ? cfg[list].filter((r) => r !== room) : [...cfg[list], room];
    save();
  }
</script>

<div class="rooms">
  <section class="intro">
    <div class="row">
      <label>Profile
        <select bind:value={profile}>{#each profiles as p (p.name)}<option value={p.name}>{p.name} · {p.kind}</option>{/each}</select>
      </label>
      <button class="primary" onclick={() => api.fishbowlOpen(profile).then(refreshStatus).catch((e) => (msg = { text: String(e), error: true }))} disabled={!profile}>
        Open room view
      </button>
      {#if live}
        <button onclick={() => fishbowl.autopilot(!live.autopilot).then(refreshStatus)}>{live.autopilot ? 'Pause autopilot' : 'Resume autopilot'}</button>
        <span class="muted small">Showing {live.current ?? '…'}{live.locked ? ' (locked)' : ''}</span>
      {/if}
    </div>
    <p class="muted small">The room view shows one room; move with the arrow keys, the edge buttons, the map (M) or by typing a room name.
      The <b>autopilot</b> picks rooms by itself; any manual move pauses it until you resume it (A).</p>
  </section>

  {#if cfg && shown}
    <section>
      <h3>What the autopilot looks for</h3>
      <div class="presets" role="radiogroup" aria-label="Preset">
        {#each PRESETS as p (p.id)}
          <label class="preset" class:on={cfg.preset === p.id}>
            <input type="radio" bind:group={cfg.preset} value={p.id} />
            <b>{p.label}</b><span class="muted small">{p.about}</span>
          </label>
        {/each}
      </div>
      <div class="weights">
        {#each WEIGHTS as w (w.key)}
          <label>
            <span>{w.label}</span>
            {#if cfg.preset === 'custom'}
              <input type="range" min="0" max="3" step="0.1" bind:value={cfg.custom[w.key]} />
            {:else}
              <input type="range" min="0" max="3" step="0.1" value={shown[w.key]} disabled />
            {/if}
            <span class="num">{(cfg.preset === 'custom' ? cfg.custom[w.key] : shown[w.key]).toFixed(1)}</span>
          </label>
        {/each}
      </div>
    </section>

    <section>
      <h3>Rooms</h3>
      {#each [{ key: 'pinned', label: 'Pinned (always in the rotation)' }, { key: 'excluded', label: 'Excluded (never shown)' }, { key: 'bookmarks', label: 'Bookmarks (quick jumps)' }] as l (l.key)}
        {@const key = l.key as 'pinned' | 'excluded' | 'bookmarks'}
        <div class="list">
          <span class="small">{l.label}</span>
          <div class="chips">
            {#each cfg[key] as r (r)}<span class="chip">{r}<button aria-label="Remove {r}" onclick={() => cfg && (cfg[key] = cfg[key].filter((x) => x !== r))}>✕</button></span>{/each}
            <form onsubmit={(e) => { e.preventDefault(); addRoom(key); }}>
              <input bind:value={adding[key]} placeholder="W7N7" aria-label="Add a room to {l.label}" />
            </form>
          </div>
        </div>
      {/each}
    </section>

    <section>
      <h3>Times and events</h3>
      <div class="grid">
        <label>At least per room (s) <input type="number" min="3" bind:value={cfg.min_dwell} /></label>
        <label>Rotate after (s) <input type="number" min="3" bind:value={cfg.max_dwell} /></label>
        <label>An event boost lasts (s) <input type="number" min="10" bind:value={cfg.boost_for} /></label>
      </div>
      <div class="grid">
        {#each KINDS as k (k)}
          <label>Boost: {k} <input type="number" min="0" step="10" value={cfg.boosts[k] ?? 0}
            oninput={(e) => cfg && (cfg.boosts = { ...cfg.boosts, [k]: Number((e.target as HTMLInputElement).value) })} /></label>
        {/each}
      </div>
    </section>

    <section>
      <h3>Console rules</h3>
      <p class="muted small">For any bot, without changing it: a line in its console that matches the pattern pulls the
        room in the group <code>(?P&lt;room&gt;…)</code> to the front. Bots can also send
        <code>@stillsuit {'{'}"type":"focus","room":"W7N7"{'}'}</code>.</p>
      {#each cfg.rule as r, i (i)}
        <div class="rule">
          <input bind:value={r.name} placeholder="name" aria-label="Rule name" />
          <input class="pattern" bind:value={r.pattern} placeholder={'Launching attack on (?P<room>[WE]\\d+[NS]\\d+)'} aria-label="Pattern" />
          <input type="number" bind:value={r.boost} min="0" step="10" aria-label="Boost" />
          <button aria-label="Remove rule" onclick={() => cfg && (cfg.rule = cfg.rule.filter((_, j) => j !== i))}>✕</button>
        </div>
      {/each}
      <button onclick={() => cfg && (cfg.rule = [...cfg.rule, { name: `rule ${cfg.rule.length + 1}`, pattern: '(?P<room>[WE]\\d+[NS]\\d+)', boost: 150 }])}>Add rule</button>
    </section>

    <div class="row sticky">
      <button class="primary" onclick={save}>Save settings</button>
      {#if msg}<span class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</span>{/if}
    </div>
  {:else if msg}
    <p class="fail small">{msg.text}</p>
  {/if}

  {#if live}
    <section>
      <h3>Ranking now</h3>
      <table>
        <tbody>
          {#each live.ranking as r (r.room)}
            <tr class:current={r.room === live.current}>
              <td class="mono">{r.room}</td>
              <td class="num">{r.score}</td>
              <td class="muted">{r.reasons.join(', ')}</td>
              <td class="actions">
                <button class="small" onclick={() => toggleIn('pinned', r.room)}>{cfg?.pinned.includes(r.room) ? 'Unpin' : 'Pin'}</button>
                <button class="small" onclick={() => toggleIn('excluded', r.room)}>Exclude</button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}
</div>

<style>
  .rooms { display: flex; flex-direction: column; gap: 12px; max-width: 820px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { font-size: 13.5px; margin: 0 0 8px; }
  .row { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  label { display: flex; flex-direction: column; gap: 3px; font-size: 12.5px; color: var(--muted); }
  .small { font-size: 12.5px; margin: 4px 0 0; }
  .presets { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 6px; }
  .preset { flex-direction: column; border: 1px solid var(--line); border-radius: 6px; padding: 6px 8px; cursor: pointer; color: var(--text); }
  .preset.on { border-color: var(--accent); }
  .preset input { position: absolute; opacity: 0; pointer-events: none; }
  .preset:has(input:focus-visible) { outline: 2px solid var(--accent); }
  .weights { display: grid; gap: 4px; margin-top: 10px; }
  .weights label { flex-direction: row; align-items: center; gap: 10px; }
  .weights label span:first-child { width: 210px; }
  .weights input { flex: 1; }
  .num { font-variant-numeric: tabular-nums; width: 3ch; text-align: right; }
  .list { margin-bottom: 8px; }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; margin-top: 4px; }
  .chip { display: inline-flex; align-items: center; gap: 4px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 12px; padding: 1px 4px 1px 8px; font: 12px var(--mono); }
  .chip button { background: none; border: none; padding: 0 2px; font-size: 11px; }
  .chips form input { width: 8ch; font-family: var(--mono); }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 8px; margin-bottom: 8px; }
  .rule { display: flex; gap: 6px; margin-bottom: 6px; }
  .rule input { width: 9rem; }
  .rule .pattern { flex: 1; font-family: var(--mono); }
  .rule input[type='number'] { width: 6rem; }
  code { font-family: var(--mono); }
  .sticky { position: sticky; bottom: 0; background: var(--bg); padding: 6px 0; }
  table { width: 100%; border-collapse: collapse; font-size: 12.5px; }
  td { padding: 3px 4px; border-top: 1px solid var(--line); }
  tr.current td:first-child { color: var(--accent); }
  .mono { font-family: var(--mono); }
  .actions { white-space: nowrap; text-align: right; }
  .actions button { padding: 1px 6px; }
</style>
