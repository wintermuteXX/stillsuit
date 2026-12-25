<script lang="ts">
  // The worldwide speedrun ranking from speedrun.com, with a run of yours where it would stand.
  import { api, openExternal, type BoardRun } from './api';
  import { num } from './testRun.svelte';

  let { ticks, player }: { ticks: number | null; player: string } = $props();
  const BOARD_PAGE = 'https://www.speedrun.com/Screeps_World';
  let board = $state<BoardRun[] | null>(null);
  let error = $state('');
  api.speedrunBoard().then((b) => (board = b)).catch((e) => (error = String(e)));

  const placeOf = (t: number) => (board ?? []).filter((r) => r.ticks < t).length + 1;
  /** The best ten, with a run of yours where it would stand. */
  function withMine(t: number | null): (BoardRun & { mine: boolean })[] {
    const rows = (board ?? []).map((r) => ({ ...r, mine: false }));
    if (t == null) return rows.slice(0, 10);
    const place = placeOf(t);
    const top = rows.filter((r) => r.ticks < t).slice(0, 10);
    const rest = rows.filter((r) => r.ticks >= t).slice(0, Math.max(1, 10 - top.length)).map((r) => ({ ...r, place: r.place + 1 }));
    return [...top, { place, player, ticks: t, date: null, url: null, mine: true }, ...rest];
  }
</script>

<div class="world">
  <div class="row"><b class="small">World ranking</b><span class="muted small">ticks to RCL 5 in W7N3, best run per player</span><span class="spacer"></span>
    <button class="link small" onclick={() => openExternal(BOARD_PAGE)}>speedrun.com ↗</button></div>
  {#if board}
    {#if ticks != null}<p class="small">{num(ticks)} ticks would be place <b>{placeOf(ticks)}</b> of {board.length + 1}. To be listed, submit the run there with a video.</p>{/if}
    <table>
      <tbody>
        {#each withMine(ticks) as r (r.mine ? 'mine' : `${r.place} ${r.player}`)}
          <tr class:mine={r.mine}><td>{r.place}</td>
            <td>{#if r.url}<button class="plain" onclick={() => openExternal(r.url!)}>{r.player}</button>{:else}{r.player}{/if}</td>
            <td>{num(r.ticks)}</td><td class="muted">{r.mine ? 'your last run' : r.date ?? ''}</td></tr>
        {/each}
      </tbody>
    </table>
  {:else if error}<p class="fail small">{error}</p>
  {:else}<p class="muted small">Asking speedrun.com…</p>{/if}
</div>

<style>
  .world { margin-top: 12px; padding: 6px 8px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; }
  .row { display: flex; align-items: center; gap: 8px; }
  .spacer { flex: 1; }
  .small { font-size: 12px; margin: 2px 0 0; }
  .link { background: none; border: none; padding: 0; color: var(--text); font-weight: 600; cursor: pointer; }
  table { width: 100%; border-collapse: collapse; margin-top: 6px; font-size: 12.5px; }
  td { text-align: left; padding: 2px 4px; border-top: 1px solid var(--line); }
  .mine td { color: var(--accent); font-weight: 600; }
  .plain { background: none; border: none; padding: 0; color: inherit; font: inherit; cursor: pointer; }
  .plain:hover { color: var(--accent); }
</style>
