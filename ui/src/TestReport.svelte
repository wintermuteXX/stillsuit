<script lang="ts">
  // A test's last run beside the one before: result, value, room levels, checks.
  import type { ScenarioReport } from './api';
  import { FOUND_ROOMS, num, playedBy, shortMod, splitsOf, verdict } from './testRun.svelte';

  let { reports }: { reports: ScenarioReport[] } = $props();
  const fmt = (v: unknown) => (typeof v === 'string' ? v : JSON.stringify(v));
  const commit = (r: ScenarioReport) => (r.played ? r.played.version : r.bot ?? (r.git ? `${r.git.commit}${r.git.dirty ? '+' : ''}` : '—'));
  /** A bench run hears no console of yours; a speedrun counts errors per level. */
  const errorCount = (r: ScenarioReport) => {
    const s = splitsOf(r);
    return s.length ? (s.every((x) => x.stats) ? num(s.reduce((n, x) => n + x.stats!.errors, 0)) : '—') : r.events.filter((e) => e.kind === 'error').length;
  };
</script>

{#if reports.length}
  {@const last = reports[reports.length - 1]}
  {@const prev = reports.length > 1 ? reports[reports.length - 2] : null}
  <table>
    <thead>
      <tr><th></th>{#if prev}<th class="mono">{commit(prev)}</th>{/if}<th class="mono">{commit(last)}</th></tr>
    </thead>
    <tbody>
      <tr>
        <td>result</td>
        {#if prev}<td class={prev.ok ? 'ok' : 'fail'}>{verdict(prev)}</td>{/if}
        <td class={last.ok ? 'ok' : 'fail'}>{verdict(last)}</td>
      </tr>
      {#if !splitsOf(last).length && (last.value != null || prev?.value != null)}
        <tr>
          <td title="{last.better} is better">value</td>
          {#if prev}<td>{prev.value != null ? num(prev.value) : '—'}</td>{/if}
          <td>{last.value != null ? num(last.value) : '—'}</td>
        </tr>
      {/if}
      {#if last.runs.length > 1}
        <tr>
          <td>runs</td>
          {#if prev}<td class="small">{prev.runs.map((x) => (x.error ? '✘' : x.winner ? x.winner.toUpperCase() : x.value != null ? num(x.value) : x.ok ? '✔' : '–')).join(' · ')}</td>{/if}
          <td class="small">{last.runs.map((x) => (x.error ? '✘' : x.winner ? x.winner.toUpperCase() : x.value != null ? num(x.value) : x.ok ? '✔' : '–')).join(' · ')}</td>
        </tr>
      {/if}
      {#each splitsOf(last) as sp (sp.rcl)}
        {@const p = prev && splitsOf(prev).find((x) => x.rcl === sp.rcl)}
        <tr>
          <td title="Tick this room level was reached, counted from the respawn">RCL {sp.rcl} at</td>
          {#if prev}<td>{p ? num(p.tick) : '—'}</td>{/if}
          <td>{num(sp.tick)}{#if p && p.tick !== sp.tick}<span class="small {sp.tick < p.tick ? 'ok' : 'fail'}"> {sp.tick < p.tick ? '−' : '+'}{num(Math.abs(sp.tick - p.tick))}</span>{/if}</td>
        </tr>
      {/each}
      {#each last.checks as c (c.name)}
        {@const p = prev?.checks.find((x) => x.name === c.name)}
        <tr>
          <td title="expected {c.expect}">{c.name}</td>
          {#if prev}<td class={p?.ok ? 'ok' : 'fail'}>{p ? fmt(p.value) : '—'}</td>{/if}
          <td class={c.ok ? 'ok' : 'fail'}>{fmt(c.value)}</td>
        </tr>
      {/each}
      <tr>
        <td>ticks · errors</td>
        {#if prev}<td>{prev.ticks_run} · {errorCount(prev)}</td>{/if}
        <td>{last.ticks_run} · {errorCount(last)}</td>
      </tr>
    </tbody>
  </table>
  <p class="muted small">{playedBy(last) ? `Played by ${playedBy(last)}${last.opponent ? ` against ${last.opponent.label} ${last.opponent.version}` : ''} · ` : ''}Ended by {last.ended_by}{last.error ? ` · ${last.error}` : ''}{last.restored ? ` · world put back (snapshot ${last.restored})` : ''}{#each Object.entries(last.filled ?? {}) as [k, v] (k)}{' · '}{FOUND_ROOMS[k] ?? k}: <span class="mono">{v || '—'}</span>{/each}{last.mods?.length ? ` · server mods: ${last.mods.map(shortMod).join(', ')}` : ''}</p>
{/if}

<style>
  .small { font-size: 12px; margin: 2px 0 0; word-break: break-word; }
  table { width: 100%; border-collapse: collapse; margin-top: 6px; font-size: 12.5px; }
  th, td { text-align: left; padding: 2px 4px; border-top: 1px solid var(--line); }
  th { font-weight: 500; color: var(--muted); }
  .mono { font-family: var(--mono); }
</style>
