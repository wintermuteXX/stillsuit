<script lang="ts">
  // Duel → Highscores: the bots ranked over all duels, whatever their rules.
  import { ago } from './api';
  import { commands as ipc, type EloRow } from './bindings';
  import { testRun } from './testRun.svelte';

  let rows = $state<EloRow[] | null>(null);
  let error = $state('');
  $effect(() => {
    void testRun.finished;
    ipc.resultsElo().then((r) => (rows = r)).catch((e) => (error = String(e)));
  });
  const change = (v: number) => (Math.round(v) === 0 ? '±0' : `${v > 0 ? '+' : '−'}${Math.abs(Math.round(v))}`);
</script>

{#if rows}
  <div class="card">
    <div class="row"><b>Ranking</b><span class="muted">Elo over all duels on this computer</span></div>
    {#if rows.length}
      <p class="muted" title="A run moves at most 32 points from the loser to the winner; a draw moves some from the stronger to the weaker">Every run counts: beating a stronger bot gives more points than beating a weaker one. All start at 1500; a bot keeps its rating over its versions.</p>
      <table>
        <thead><tr><th></th><th>Bot</th><th class="num">Elo</th><th class="num">Last duel</th><th class="num">Won</th><th class="num">Lost</th><th class="num">Drawn</th><th></th></tr></thead>
        <tbody>
          {#each rows as r, i (r.bot)}
            <tr>
              <td class="muted">{i + 1}</td>
              <td>{r.label} <span class="mono muted">{r.version}</span></td>
              <td class="num"><b>{Math.round(r.rating)}</b></td>
              <td class="num {Math.round(r.change) > 0 ? 'ok' : Math.round(r.change) < 0 ? 'fail' : 'muted'}">{change(r.change)}</td>
              <td class="num">{r.won}</td><td class="num">{r.lost}</td><td class="num">{r.drawn}</td>
              <td class="muted">{ago(r.last)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}<p class="muted">No duel yet. After the first one both bots stand here.</p>{/if}
  </div>
{/if}
{#if error}<p class="fail">{error}</p>{/if}

<style>
  .card { width: fit-content; min-width: min(560px, 100%); margin-bottom: 18px; padding: 6px 8px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; font-size: 12px; }
  .row { display: flex; flex-wrap: wrap; gap: 4px 10px; align-items: baseline; }
  p { margin: 2px 0 0; max-width: 560px; }
  table { border-collapse: collapse; font-size: 13px; margin-top: 4px; }
  th, td { text-align: left; padding: 4px 14px 4px 0; border-top: 1px solid var(--line); white-space: nowrap; }
  thead th { border-top: none; font-size: 12px; font-weight: 500; color: var(--muted); }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .mono { font: 12px var(--mono); }
</style>
