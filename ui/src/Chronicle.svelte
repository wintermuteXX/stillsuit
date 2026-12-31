<script lang="ts">
  import { commands as ipc } from './bindings';
  import { onDestroy } from 'svelte';
  import { tell, type Day, type Entry, type Values } from './diary';

  // The Empire tab's lower part: the diary (a few sentences per day) and the rival radar (who keeps turning up in
  // your rooms). Both are filled by the background monitor, which runs while voice watches the profile (Room View →
  // Voice); without it they only keep what was noted before.
  type Rival = {
    name: string; sightings: number; rooms: string[]; most: number; fights: number; theirs_lost: number; ours_lost: number;
    first_seen: number; last_seen: number;
  };

  let { profile }: { profile: string } = $props();
  /** Whether voice (and with it the monitor) watches this profile now. */
  let watching = $state(true);
  const SRV = navigator.userAgent.includes('Windows') ? 'http://srv.localhost/' : 'srv://localhost/';
  const BADGES = !(import.meta.env.DEV && location.search.includes('mock'));
  const DAYS = 14;
  const POLL = 30;

  let days = $state<Day[]>([]);
  let rivals = $state<Rival[]>([]);
  let error = $state('');
  let showAll = $state(false);

  async function load() {
    if (!profile) return;
    const name = profile;
    try {
      const [d, r, v] = await Promise.all([ipc.diaryGet(name, DAYS), ipc.rivalsGet(name), ipc.voiceView()]);
      if (name !== profile) return;
      watching = v.profile === name;
      // In English like the rest of the app (the system's language would mix two in one sentence).
      days = tell(d.entries as Entry[], d.values as Values, Date.now() / 1000, DAYS, 'en-GB');
      rivals = r as Rival[];
      error = '';
    } catch (e) {
      if (name === profile) error = String(e);
    }
  }
  $effect(() => {
    profile;
    load();
  });
  const timer = setInterval(load, 60_000);
  onDestroy(() => clearInterval(timer));

  /** Polls are about 30 s apart: the time someone spent in your rooms. */
  const stay = (polls: number) => {
    const m = (polls * POLL) / 60;
    return m < 60 ? `${Math.max(1, Math.round(m))} min` : `${(m / 60).toFixed(m < 600 ? 1 : 0)} h`;
  };
  const ago = (t: number) => {
    const s = Date.now() / 1000 - t;
    return s < 3600 ? `${Math.max(1, Math.round(s / 60))} min ago` : s < 86_400 ? `${Math.round(s / 3600)} h ago` : `${Math.round(s / 86_400)} days ago`;
  };
  /** The nemesis: the player (not an NPC) seen most. */
  const nemesis = $derived(rivals.find((r) => r.name !== 'Invader'));
  const others = $derived(rivals.filter((r) => r !== nemesis).slice(0, showAll ? 50 : 6));
  /** A line about the nemesis, by what they did. */
  const verdict = (r: Rival) =>
    r.fights === 0
      ? 'Comes, looks, leaves. Planning something?'
      : r.theirs_lost > r.ours_lost
        ? 'Keeps coming back, keeps losing creeps. Stubborn.'
        : r.ours_lost > r.theirs_lost
          ? 'Has cost us more than we cost them. Watch out.'
          : 'An even match so far.';
</script>

<div class="chronicle">
  <section class="diary">
    <h3>Diary</h3>
    {#if error}<p class="fail small">{error}</p>{/if}
    {#if !days.length}
      <p class="muted small">Nothing noted yet. The diary fills while voice watches this profile (Room View → Voice): rooms gained and lost, new levels, attacks and how the fights ended, with the day's GCL, storage and CPU from the History tab.</p>
    {:else if !watching}
      <p class="muted small">Voice does not watch this profile now (Room View → Voice), so nothing new is noted.</p>
    {/if}
    {#each days as d (d.key)}
      <article class:quiet={d.quiet}>
        <h4>{d.title}</h4>
        {#each d.lines as l, i (i)}<p>{l}</p>{/each}
      </article>
    {/each}
  </section>

  <section class="rivals">
    <h3>Rival radar</h3>
    {#if !rivals.length}
      <p class="muted small">No visitors yet. While voice watches this profile, everyone whose creeps turn up in your rooms is noted here: how long, where, and how the fights went.{watching ? '' : ' Voice is off now.'}</p>
    {/if}
    {#if nemesis}
      <div class="nemesis">
        {#if BADGES}<img src="{SRV}badge/{profile}/{encodeURIComponent(nemesis.name)}.svg" alt="" width="56" height="56" />{:else}<i class="ph big"></i>{/if}
        <div>
          <p class="label">Nemesis</p>
          <p class="who">{nemesis.name}</p>
          <p class="small">In your rooms for {stay(nemesis.sightings)} · {nemesis.rooms.length} room{nemesis.rooms.length === 1 ? '' : 's'} · up to {nemesis.most} creeps at once</p>
          {#if nemesis.fights}<p class="small">{nemesis.fights} fight{nemesis.fights === 1 ? '' : 's'} · they lost {nemesis.theirs_lost}, we lost {nemesis.ours_lost}</p>{/if}
          <p class="small muted">{verdict(nemesis)} Last seen {ago(nemesis.last_seen)}.</p>
        </div>
      </div>
    {/if}
    {#if others.length}
      <table>
        <thead><tr><th></th><th>Player</th><th title="Time their creeps spent in your rooms">Stay</th><th>Rooms</th><th>Fights</th><th title="Their losses : ours">Score</th><th>Last seen</th></tr></thead>
        <tbody>
          {#each others as r (r.name)}
            <tr>
              <td>{#if BADGES && r.name !== 'Invader'}<img src="{SRV}badge/{profile}/{encodeURIComponent(r.name)}.svg" alt="" width="20" height="20" />{:else}<i class="ph" class:npc={r.name === 'Invader'}></i>{/if}</td>
              <td>{r.name}</td>
              <td>{stay(r.sightings)}</td>
              <td title={r.rooms.join(', ')}>{r.rooms.length}</td>
              <td>{r.fights || '–'}</td>
              <td>{r.fights ? `${r.theirs_lost}:${r.ours_lost}` : '–'}</td>
              <td class="muted">{ago(r.last_seen)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if rivals.length > 7}<button class="link small" onclick={() => (showAll = !showAll)}>{showAll ? 'Fewer' : `All ${rivals.length}`}</button>{/if}
    {/if}
  </section>
</div>

<style>
  .chronicle { display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 2fr); gap: 16px; margin-top: 8px; }
  @media (max-width: 900px) { .chronicle { grid-template-columns: 1fr; } }
  h3 { font-size: 15px; margin: 0 0 8px; }
  h4 { font-size: 13px; margin: 0 0 3px; color: var(--accent); font-weight: 600; }
  .small { font-size: 12.5px; }
  article { padding: 8px 0; border-top: 1px solid var(--line); }
  article p { margin: 2px 0; line-height: 1.45; }
  article.quiet p { color: var(--muted); }
  .nemesis { display: flex; gap: 12px; align-items: flex-start; background: var(--panel); border: 1px solid var(--line); border-left: 3px solid var(--warn); border-radius: 8px; padding: 10px 12px; margin-bottom: 10px; }
  .nemesis img { border-radius: 50%; flex: none; }
  .nemesis p { margin: 1px 0; }
  .label { font-size: 11px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--warn); }
  .who { font-size: 17px; font-weight: 600; }
  table { width: 100%; border-collapse: collapse; font-size: 12.5px; font-variant-numeric: tabular-nums; }
  th { text-align: left; color: var(--muted); font-weight: 500; padding: 3px 6px; }
  td { padding: 3px 6px; border-top: 1px solid var(--line); white-space: nowrap; }
  th { white-space: nowrap; }
  td img { border-radius: 50%; vertical-align: middle; }
  .ph { display: inline-block; width: 20px; height: 20px; border-radius: 50%; background: var(--panel-2); vertical-align: middle; }
  .ph.big { width: 56px; height: 56px; flex: none; }
  .ph.npc { background: #e53935; }
</style>
