<script lang="ts">
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { roomView } from './scope.svelte';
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
  // The game's own places (creep.memory is Memory.creeps[name], …); other structures have none.
  const MEMORY_KINDS = [
    { kind: 'creep', label: 'Creeps', game: 'creeps.{name}' },
    { kind: 'powerCreep', label: 'Power creeps', game: 'powerCreeps.{name}' },
    { kind: 'spawn', label: 'Spawns', game: 'spawns.{name}' },
    { kind: 'flag', label: 'Flags', game: 'flags.{name}' },
    { kind: 'room', label: 'Rooms', game: 'rooms.{room}' },
    { kind: 'structure', label: 'Other structures', game: null },
  ];
  const ROOM = /^[WE]\d{1,3}[NS]\d{1,3}$/;

  let profile = $state('');
  let cfg = $state<FishbowlConfig | null>(null);
  let presetWeights = $state<Record<string, Weights | null>>({});
  let status = $state<FishbowlStatus | null>(null);
  let msg = $state<{ text: string; error: boolean } | null>(null);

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
      const out = $state.snapshot(cfg);
      // Empty fields mean "not set": leave them out of the file.
      out.memory_paths = Object.fromEntries(Object.entries(out.memory_paths ?? {}).map(([k, v]) => [k, v.trim()]).filter(([, v]) => v));
      await fishbowl.save(profile, out);
      msg = { text: live ? 'Saved; the room view uses it now.' : 'Saved.', error: false };
      refreshStatus();
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }

  // ---- the room lists: one table, a row per room with Pin / Bookmark / Exclude; every change is saved at once ----
  type Mark = 'pinned' | 'bookmarks' | 'excluded';
  let addText = $state('');
  let roomMsg = $state<{ text: string; error: boolean } | null>(null);
  let roomMsgTimer: ReturnType<typeof setTimeout> | undefined;
  const ownRooms = $derived(live?.own_rooms ?? []);
  const scoreOf = (room: string) => live?.ranking.find((r) => r.room === room);

  // One table for every room that matters here: marked ones, your own, and those the fishbowl scores now.
  type Row = { room: string; pinned: boolean; bookmarks: boolean; excluded: boolean; own: boolean; score: number | null; reasons: string[]; current: boolean };
  type SortKey = 'room' | 'score' | 'pinned' | 'bookmarks' | 'excluded';
  let sort = $state<{ key: SortKey; desc: boolean }>({ key: 'score', desc: true });
  const rows = $derived.by((): Row[] => {
    if (!cfg) return [];
    const all = new Set([...cfg.pinned, ...cfg.bookmarks, ...cfg.excluded, ...ownRooms, ...(live?.ranking ?? []).map((r) => r.room)]);
    const list = [...all].map((room) => {
      const sc = scoreOf(room);
      const pinned = cfg!.pinned.includes(room), bookmarks = cfg!.bookmarks.includes(room), excluded = cfg!.excluded.includes(room);
      return { room, pinned, bookmarks, excluded, own: ownRooms.includes(room), score: sc?.score ?? null, reasons: sc?.reasons ?? [], current: live?.current === room };
    });
    const dir = sort.desc ? -1 : 1;
    return list.sort((a, b) => {
      let c = 0;
      if (sort.key === 'room') c = a.room.localeCompare(b.room);
      else if (sort.key === 'score') c = (a.score ?? -1) - (b.score ?? -1);
      else c = Number(a[sort.key]) - Number(b[sort.key]);
      return c * dir || a.room.localeCompare(b.room);
    });
  });
  function sortBy(key: SortKey) {
    // A new column starts with what is most useful first: names A→Z, scores and marks highest/ticked first.
    sort = sort.key === key ? { key, desc: !sort.desc } : { key, desc: key !== 'room' };
  }
  const arrow = (key: SortKey) => (sort.key === key ? (sort.desc ? ' ▾' : ' ▴') : '');
  // Suggestions for the add field: own rooms and those with the most going on, not yet in the table.
  const suggestions = $derived([...new Set([...ownRooms, ...(live?.ranking ?? []).map((r) => r.room)])].filter((r) => !rows.some((x) => x.room === r)));

  async function saveRooms(text: string) {
    await save();
    clearTimeout(roomMsgTimer);
    roomMsg = { text, error: false };
    roomMsgTimer = setTimeout(() => (roomMsg = null), 2500);
  }
  function addRoomRow(room = addText) {
    if (!cfg) return;
    const r = room.trim().toUpperCase();
    if (!ROOM.test(r)) {
      roomMsg = { text: `"${room.trim()}" is not a room name (like W7N7).`, error: true };
      return;
    }
    addText = '';
    if (rows.some((x) => x.room === r)) {
      roomMsg = { text: `${r} is already in the list.`, error: false };
      return;
    }
    // A new room starts as a bookmark; Pin or Exclude are one click away.
    cfg.bookmarks = [...cfg.bookmarks, r];
    saveRooms(`${r} added as a bookmark.`);
  }
  function setMark(room: string, mark: Mark, on: boolean) {
    if (!cfg) return;
    const without = (l: string[]) => l.filter((x) => x !== room);
    cfg[mark] = on ? [...without(cfg[mark]), room] : without(cfg[mark]);
    // Pinned and excluded contradict each other.
    if (on && mark === 'pinned') cfg.excluded = without(cfg.excluded);
    if (on && mark === 'excluded') cfg.pinned = without(cfg.pinned);
    saveRooms(`${room}: ${on ? '' : 'no longer '}${mark === 'bookmarks' ? 'bookmarked' : mark}.`);
  }
  async function showRoom(room: string) {
    try {
      await roomView.show(profile, room);
    } catch (e) {
      roomMsg = { text: String(e), error: true };
    }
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
        <button onclick={() => fishbowl.autopilot(!live.autopilot).then(refreshStatus)}>{live.autopilot ? 'Pause the fishbowl' : 'Resume the fishbowl'}</button>
        <span class="muted small">Showing {live.current ?? '…'}{live.locked ? ' (locked)' : ''}</span>
      {/if}
    </div>
    <p class="muted small">The room view shows one room; move with the arrow keys, the edge buttons, the map (M) or by typing a room name.
      The <b>fishbowl</b> picks rooms by itself; any manual move pauses it until you resume it (A).</p>
  </section>

  {#if cfg && shown}
    <section>
      <h3>What the fishbowl looks for</h3>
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
      <!-- Keep in step with score_room() and Chooser::effective() in crates/core/src/fishbowl.rs. -->
      <details class="how">
        <summary>How rooms are scored</summary>
        <p>
          Every 30 seconds the fishbowl reads the rooms it knows and gives each points. On the MMO these are your own rooms,
          the rooms your bot declares with the <code>rooms</code> event, and pinned rooms; on a private server all rooms of
          the map. "Jump to → Most going on" lists the 15 rooms with the most points, with their two main reasons.
        </p>
        <table>
          <thead><tr><th>What</th><th>Points</th><th>Weight</th></tr></thead>
          <tbody>
            <tr><td>Combat: creeps of two or more players in the room (Source Keepers do not count)</td><td>30 + 2 per creep (up to 30 creeps)</td><td>Combat (two players fighting)</td></tr>
            <tr><td>Otherwise, hostile creeps in one of your rooms</td><td>25</td><td>Hostiles in own rooms</td></tr>
            <tr><td>Creeps in the room, anyone's</td><td>1 per creep (up to 40)</td><td>Creep count</td></tr>
            <tr><td>Your own room</td><td>10</td><td>Own room</td></tr>
            <tr><td>New structures since the last look</td><td>5 each (up to 5)</td><td>New structures</td></tr>
          </tbody>
        </table>
        <p>Each line is multiplied by the weight of the preset above (or your own sliders with Custom). Then:</p>
        <ul>
          <li><b>Events</b> (attack, nuke, RCL up, room lost or gained, your console rules, the bot's <code>focus</code> event) add a bonus
            that fades out evenly over "An event boost lasts" below; it is multiplied by the Event boosts weight.</li>
          <li><b>Pinned</b> rooms have at least 10 points; <b>excluded</b> rooms always 0 and never show.</li>
          <li>A room shown in the last 2 minutes loses a third of its points, so the fishbowl moves on (not the one on screen).</li>
          <li><b>Tour</b> gives every known room the same points and only follows events.</li>
        </ul>
        <p class="muted">Example with Balanced: two players fighting with 20 creeps in a room of someone else: 30 + 2 × 20 for the
          combat plus 20 for the creeps, 90 points.</p>
      </details>
    </section>

    <section>
      <h3>Rooms</h3>
      <p class="small muted">
        Your rooms, the rooms the fishbowl scores now and the ones you marked. <b>Pin</b>: always in the rotation.
        <b>Bookmark</b>: in the room view's Jump-to list and starred. <b>Exclude</b>: never shown. Click a column to sort;
        changes are saved at once. A room without marks stays listed while it is yours or has a score.
      </p>
      <form class="add" onsubmit={(e) => { e.preventDefault(); addRoomRow(); }}>
        <input bind:value={addText} list="room-suggestions" placeholder="Room name, e.g. W7N7" aria-label="Add a room" spellcheck="false" autocomplete="off" />
        <datalist id="room-suggestions">{#each suggestions as r (r)}<option value={r}>{ownRooms.includes(r) ? 'your room' : (scoreOf(r)?.reasons[0] ?? '')}</option>{/each}</datalist>
        <button type="submit" disabled={!addText.trim()}>Add</button>
        {#if roomMsg}<span class="small {roomMsg.error ? 'fail' : 'ok'}" role="status">{roomMsg.text}</span>{/if}
      </form>
      {#if ownRooms.some((r) => !rows.some((x) => x.room === r))}
        <div class="quick">
          <span class="small muted">Your rooms:</span>
          {#each ownRooms.filter((r) => !rows.some((x) => x.room === r)) as r (r)}<button class="pill" onclick={() => addRoomRow(r)} title="Add {r}">+ {r}</button>{/each}
        </div>
      {/if}
      {#if rows.length}
        <table class="rooms-table">
          <thead>
            <tr>
              <th><button class="sort" onclick={() => sortBy('room')}>Room{arrow('room')}</button></th>
              <th><button class="sort" onclick={() => sortBy('score')} title="Points the fishbowl gives now">Score{arrow('score')}</button></th>
              <th class="c"><button class="sort" onclick={() => sortBy('pinned')}>Pin{arrow('pinned')}</button></th>
              <th class="c"><button class="sort" onclick={() => sortBy('bookmarks')}>Bookmark{arrow('bookmarks')}</button></th>
              <th class="c"><button class="sort" onclick={() => sortBy('excluded')}>Exclude{arrow('excluded')}</button></th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each rows as r (r.room)}
              <tr class:excluded={r.excluded} class:current={r.current}>
                <td class="name">{r.room}{#if r.own}{' '}<span class="tag">yours</span>{/if}{#if r.current}{' '}<span class="tag now">on screen</span>{/if}</td>
                <td class="score">
                  {#if r.score != null}<span class="num">{r.score}</span> <span class="muted small reasons" title={r.reasons.join(', ')}>{r.reasons.slice(0, 2).join(', ')}</span>{:else}<span class="muted">—</span>{/if}
                </td>
                <td class="c"><input type="checkbox" checked={r.pinned} onchange={(e) => setMark(r.room, 'pinned', e.currentTarget.checked)} aria-label="Pin {r.room}" /></td>
                <td class="c"><input type="checkbox" checked={r.bookmarks} onchange={(e) => setMark(r.room, 'bookmarks', e.currentTarget.checked)} aria-label="Bookmark {r.room}" /></td>
                <td class="c"><input type="checkbox" checked={r.excluded} onchange={(e) => setMark(r.room, 'excluded', e.currentTarget.checked)} aria-label="Exclude {r.room}" /></td>
                <td class="actions">
                  <button class="link" onclick={() => showRoom(r.room)} title="Show in the room view">Show</button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if !live}<p class="small muted">Scores appear while the room view runs for this profile (Open room view above).</p>{/if}
      {:else}
        <p class="small muted">No rooms yet. Add one above, or bookmark a room in the room view (B); with the room view running,
          your rooms and those the fishbowl scores show here too.</p>
      {/if}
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

    <section>
      <h3>Memory paths</h3>
      <p class="muted small">Where the room view looks for the memory of what you click on (<b>Show memory</b> in its panel).
        Empty: what your bot says with <code>@stillsuit {'{'}"type":"memory","creep":"c.{'{'}name{'}'}"{'}'}</code>, else the game's
        own place. Placeholders: <code>{'{'}name{'}'}</code>, <code>{'{'}id{'}'}</code>, <code>{'{'}room{'}'}</code>,
        <code>{'{'}type{'}'}</code>; several paths separated by commas; <code>-</code> for none.</p>
      <div class="mem">
        {#each MEMORY_KINDS as m (m.kind)}
          <label>{m.label}
            <input class="pattern" value={cfg.memory_paths?.[m.kind] ?? ''} placeholder={m.game ?? 'none (no place in the game)'} aria-label="Memory path for {m.label}"
              oninput={(e) => cfg && (cfg.memory_paths = { ...(cfg.memory_paths ?? {}), [m.kind]: (e.target as HTMLInputElement).value })} /></label>
        {/each}
      </div>
    </section>

    <div class="row sticky">
      <button class="primary" onclick={save}>Save settings</button>
      {#if msg}<span class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</span>{/if}
    </div>
  {:else if msg}
    <p class="fail small">{msg.text}</p>
  {/if}

</div>

<style>
  .mem { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 8px; }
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
  .how { margin-top: 12px; font-size: 12.5px; }
  .how summary { cursor: pointer; color: var(--accent); }
  .how p, .how ul { margin: 6px 0; line-height: 1.5; }
  .how ul { padding-left: 18px; }
  .how table { border-collapse: collapse; width: 100%; margin: 6px 0; }
  .how th, .how td { text-align: left; padding: 3px 8px 3px 0; border-bottom: 1px solid var(--line); vertical-align: top; }
  .how th { color: var(--muted); font-weight: 400; }
  .how code { font-family: var(--mono); font-size: 11.5px; }
  .weights label { flex-direction: row; align-items: center; gap: 10px; }
  .weights label span:first-child { width: 210px; }
  .weights input { flex: 1; }
  .num { font-variant-numeric: tabular-nums; width: 3ch; text-align: right; }
  .add { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; margin: 8px 0; }
  .add input { width: 22ch; font-family: var(--mono); }
  .quick { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin-bottom: 8px; }
  .pill { font: 12px var(--mono); padding: 1px 8px; border-radius: 12px; }
  .rooms-table { border-collapse: collapse; width: 100%; max-width: 640px; font-size: 13px; }
  .rooms-table th { text-align: left; color: var(--muted); font-weight: 400; font-size: 12px; border-bottom: 1px solid var(--line); padding: 3px 6px; }
  .rooms-table td { padding: 3px 6px; border-bottom: 1px solid var(--line); }
  .rooms-table .c { text-align: center; width: 72px; }
  .rooms-table .name { font-family: var(--mono); color: var(--accent); width: 80px; }
  .rooms-table tr.excluded .name { color: var(--muted); text-decoration: line-through; }
  .rooms-table .actions { text-align: right; white-space: nowrap; }
  .rooms-table .actions .link { margin-left: 8px; }
  .rooms-table { max-width: none; }
  .rooms-table .name { width: 150px; white-space: nowrap; }
  .rooms-table tr.current td { background: color-mix(in srgb, var(--accent) 8%, transparent); }
  .rooms-table .score { max-width: 280px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .rooms-table .score .num { font-variant-numeric: tabular-nums; }
  .tag { font: 10.5px var(--mono); color: var(--muted); border: 1px solid var(--line); border-radius: 8px; padding: 0 5px; }
  .tag.now { color: var(--accent); border-color: var(--accent); }
  .sort { background: none; border: none; padding: 0; color: inherit; font: inherit; cursor: pointer; }
  .sort:hover { color: var(--text); }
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
  .actions { white-space: nowrap; text-align: right; }
  .actions button { padding: 1px 6px; }
</style>
