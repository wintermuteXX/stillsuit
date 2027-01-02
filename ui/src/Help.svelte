<script lang="ts">
  import ReportLinks from './ReportLinks.svelte';
  // Help: the keyboard shortcuts and, per tab, what it is for. The open tab's entry comes first. Opens with "?" or
  // the "?" button; Esc or a click beside it closes it.
  let { current, onclose }: { current: string; onclose: () => void } = $props();

  type Keys = { keys: string[]; what: string };
  const SHORTCUTS: { title: string; keys: Keys[] }[] = [
    {
      title: 'Everywhere',
      keys: [
        { keys: ['?'], what: 'this help' },
        { keys: ['Ctrl', '1…9'], what: 'switch tab (in the order of the bar; hidden tabs are skipped)' },
        { keys: ['Esc'], what: 'close this help' },
      ],
    },
    {
      title: 'Room view (every key also has a button in its menu; click into the view first in the Room View tab)',
      keys: [
        { keys: ['←', '↑', '→', '↓'], what: 'move to the neighbour room' },
        { keys: ['G'], what: 'jump to a room: type its name' },
        { keys: ['M'], what: 'map of the rooms around' },
        { keys: ['A'], what: 'fishbowl on or off (it picks rooms by itself)' },
        { keys: ['L'], what: 'lock: stay in this room' },
        { keys: ['B'], what: 'bookmark this room' },
        { keys: ['V'], what: "your bot's RoomVisuals on or off" },
        { keys: ['F'], what: 'fullscreen (room view window) or open the room view window (Room View tab)' },
        { keys: ['D'], what: 'frame rate' },
        { keys: ['S'], what: 'room view window: back to the STILLSUIT window (leaves fullscreen)' },
        { keys: ['+', '−', '0'], what: 'zoom in, out, whole room; also the mouse wheel; drag to move while zoomed' },
        { keys: ['Click'], what: 'what is on a tile (a creep is followed while it moves); Esc or a second click closes it; a click on an ID copies it; below it, what you can do there (flag, build, kill, safe mode, unclaim, first spawn)' },
      ],
    },
    {
      title: 'Console',
      keys: [
        { keys: ['Enter'], what: 'run the expression' },
        { keys: ['Click'], what: 'links in bot output: run or fill in a command, show a room' },
      ],
    },
    {
      title: 'API',
      keys: [
        { keys: ['/'], what: 'search' },
        { keys: ['Enter'], what: 'open the first hit' },
      ],
    },
  ];

  const TABS: { id: string; label: string; text: string }[] = [
    { id: 'control', label: 'Room View', text: 'Status of the chosen profile, the room view with the live console below, and in the sidebar the menu of the room view, starting and stopping the local server and voice output (each section folds away at its title). A click on a tile in the room view shows what is there in the sidebar, what you can do there, and the memory of your objects (on request). Commands next to the console input: your history (↑ ↓), saved and shipped commands, and placeholders like <room> or <creep> that fill in the room view.' },
    { id: 'world', label: 'World map', text: 'The MMO shard as a map: terrain, who owns or reserves each room, novice and respawn zones and signs. Drag, zoom with the wheel; hover a room for its details, click to keep them (× lets go); a double click opens it in the room view. The card also shows sources, mineral, the owner’s badge and rank; Minerals colours the map by mineral. Owners are read when zoomed in and kept 15 minutes (the server allows few map requests).' },
    { id: 'empire', label: 'Empire', text: 'All your rooms at a glance with a sketch, level, energy, storage and warnings; rooms with warnings come first. A click shows the room in the room view.' },
    { id: 'power', label: 'Power creeps', text: 'Your global power level, the levels used and free, and each power creep with its class, level, powers, where it is, time to live and spawn cooldown. To look at; the game does the rest.' },
    { id: 'history', label: 'Stats', text: 'Overview: all rooms together (CPU, energy, storage, GCL, credits and more). Rooms: a table of every room and charts of the ones you pick. Both are recorded while STILLSUIT runs with the console connected; 48 hours in detail, 30 days in all. Drag in a chart to zoom, double-click to go back. Screeps.com: the statistics the official server keeps per room over an hour, a day or a week, also for when STILLSUIT was not running.' },
    { id: 'memory', label: 'Memory', text: "Your bot's Memory as a tree with search, and memory segments. Values can be edited; every write is confirmed and checked against what the bot has now." },
    { id: 'market', label: 'Market', text: 'Prices, order books, your orders, credits and their history. Buy or Sell on an order, place, change or cancel your own orders; each trade shows its cost first. Answers are kept for 5 minutes, since the MMO allows few market requests.' },
    { id: 'rankings', label: 'Rankings', text: 'The official MMO\'s leaderboards for World (control points this season) and Power (power processed), opened at your bot\'s place; scroll for more, your place and its history on the right. Seasons are months.' },
    { id: 'speedrun', label: 'Speedrun', text: 'How many ticks a bot needs from a fresh respawn to a room level, on the benchmark server. Pick a goal and one bot, or several that play one after another. Highscores: the best tick of every bot and version for each room level, and the worldwide ranking.' },
    { id: 'scenario', label: 'Scenario', text: 'Repeatable tests on a local server: set up a situation, upload the bot you pick, watch checks. Highscores: bots and versions ranked for each scenario, with the history, or one bot over its newest versions.' },
    { id: 'duel', label: 'Duel', text: 'Two bots against each other on the benchmark server, swapping rooms every other run; the last with a spawn wins, else the higher GCL. Highscores as for scenarios.' },
    { id: 'bots', label: 'Bots', text: 'Open-source bots to fetch for scenarios and benchmarks; add your own from a folder or a web address.' },
    { id: 'links', label: 'Links', text: 'Checked links around Screeps: official pages, wikis, bots, tools, servers.' },
    { id: 'api', label: 'API', text: "The game's API offline, with search; examples come from docs.screeps.com." },
    { id: 'settings', label: 'Settings', text: 'Profiles (servers and logins), Rooms (what the fishbowl looks for), Voice (which events are spoken and what is said, and better voices with Piper on Linux), Tabs (hide tabs, add web pages as tabs), Appearance (light, dark or as the system is set, the highlight colour and the shard colours) and Export / import (your settings in one file, to move to another computer; logins are not in it).' },
  ];
  const ordered = $derived([...TABS.filter((t) => t.id === current), ...TABS.filter((t) => t.id !== current)]);
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onclose}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <div class="help" role="dialog" aria-modal="true" aria-label="Help" tabindex="-1" onclick={(e) => e.stopPropagation()}>
    <header>
      <h2>Help</h2>
      <button class="close" onclick={onclose} aria-label="Close">×</button>
    </header>
    <div class="cols">
      <section>
        <h3>Keys</h3>
        {#each SHORTCUTS as g (g.title)}
          <h4>{g.title}</h4>
          <dl>
            {#each g.keys as k (k.what)}
              <dt>{#each k.keys as key, i (i)}{#if i}{' '}{/if}<kbd>{key}</kbd>{/each}</dt>
              <dd>{k.what}</dd>
            {/each}
          </dl>
        {/each}
      </section>
      <section>
        <h3>Tabs</h3>
        {#each ordered as t (t.id)}
          <div class="tab" class:current={t.id === current}>
            <b>{t.label}</b>{#if t.id === current}{' '}<span class="muted small">(open now)</span>{/if}
            <p>{t.text}</p>
          </div>
        {/each}
        <p class="muted small">Own tabs show a web page; use "Open in window" for pages that do not show inside the app.</p>
      </section>
    </div>
    <footer>
      <h3>Something wrong?</h3>
      <ReportLinks />
    </footer>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 50; background: rgba(0, 0, 0, 0.5); display: grid; place-items: center; padding: 20px; }
  .help { background: var(--panel); border: 1px solid var(--line); border-radius: 10px; width: min(980px, 100%); max-height: 100%; overflow: auto; padding: 14px 18px; box-shadow: 0 10px 40px rgba(0, 0, 0, 0.5); }
  header { display: flex; align-items: center; justify-content: space-between; }
  h2 { margin: 0; font-size: 17px; color: var(--accent); }
  h3 { margin: 10px 0 6px; font-size: 14px; }
  h4 { margin: 10px 0 4px; font-size: 12.5px; color: var(--muted); font-weight: 600; }
  .close { background: none; border: none; font-size: 20px; color: var(--muted); cursor: pointer; }
  .cols { display: grid; grid-template-columns: 1fr 1fr; gap: 24px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 4px 12px; margin: 0; font-size: 13px; align-items: baseline; }
  dt { white-space: nowrap; }
  dd { margin: 0; }
  kbd { font: 11.5px var(--mono); border: 1px solid var(--line); border-bottom-width: 2px; border-radius: 4px; padding: 0 5px; background: var(--panel-2); }
  .tab { padding: 6px 0; border-top: 1px solid var(--line); font-size: 13px; }
  .tab.current b { color: var(--accent); }
  .tab p { margin: 2px 0 0; color: var(--text); }
  .small { font-size: 12px; }
  footer { margin-top: 12px; padding-top: 4px; border-top: 1px solid var(--line); }
  @media (max-width: 760px) { .cols { grid-template-columns: 1fr; } }
</style>
