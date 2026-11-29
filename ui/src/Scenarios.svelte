<script lang="ts">
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { api, ago, type ScenarioItem, type ScenarioReport } from './api';

  let { profile, local }: { profile: string; local: boolean } = $props();

  let items = $state<ScenarioItem[]>([]);
  let running = $state<string | null>(null);
  let log = $state<string[]>([]);
  let error = $state('');
  let open = $state<string | null>(null);
  let reports = $state<ScenarioReport[]>([]);

  async function load() {
    try {
      items = await api.scenarioList();
      running = await api.scenarioRunning();
    } catch (e) {
      error = String(e);
    }
  }

  async function init() {
    await api.scenarioInit();
    load();
  }

  async function run(item: ScenarioItem) {
    error = '';
    log = [];
    running = item.name;
    open = item.name;
    try {
      await api.scenarioRun(item.path, profile);
    } catch (e) {
      error = String(e);
    } finally {
      running = null;
      await load();
      reports = await api.scenarioReports(item.name);
    }
  }

  async function toggle(name: string) {
    open = open === name ? null : name;
    if (open) reports = await api.scenarioReports(name);
  }

  const fmt = (v: unknown) => (typeof v === 'string' ? v : JSON.stringify(v));
  const commit = (r: ScenarioReport) => (r.git ? `${r.git.commit}${r.git.dirty ? '+' : ''}` : '—');
  const errorCount = (r: ScenarioReport) => r.events.filter((e) => e.kind === 'error').length;

  const sub = listen<{ scenario: string; line: string }>('scenario-log', (e) => {
    log.push(e.payload.line);
    if (log.length > 12) log.splice(0, log.length - 12);
  });
  onDestroy(() => sub.then((u) => u()));
  load();
</script>

<section>
  <header>
    <h2>Scenarios</h2>
    <span class="spacer"></span>
    <button onclick={load} title="Reload the list">↻</button>
  </header>
  {#if !local}<p class="muted small">Scenarios change the world; they run only on local profiles.</p>{/if}
  {#if items.length === 0}
    <p class="muted small">No scenarios yet.</p>
    <button onclick={init}>Add examples</button>
  {/if}
  <ul>
    {#each items as s (s.path)}
      <li>
        <div class="row">
          <button class="link" onclick={() => toggle(s.name)} aria-expanded={open === s.name}>{s.name}</button>
          {#if s.last}<span class={s.last.ok ? 'ok' : 'fail'}>{s.last.ok ? 'PASS' : 'FAIL'}</span><span class="muted small">{ago(s.last.started)}</span>{/if}
          <span class="spacer"></span>
          <button onclick={() => run(s)} disabled={!local || !!running || !!s.error}>{running === s.name ? 'Running…' : 'Run'}</button>
        </div>
        {#if s.error}<div class="fail small">{s.error}</div>{:else}<div class="muted small">{s.about} · {s.ticks} ticks</div>{/if}

        {#if running === s.name && log.length}
          <pre class="log">{log.join('\n')}</pre>
        {/if}

        {#if open === s.name && reports.length}
          {@const last = reports[reports.length - 1]}
          {@const prev = reports.length > 1 ? reports[reports.length - 2] : null}
          <table>
            <thead>
              <tr><th></th>{#if prev}<th class="mono">{commit(prev)}</th>{/if}<th class="mono">{commit(last)}</th></tr>
            </thead>
            <tbody>
              <tr>
                <td>result</td>
                {#if prev}<td class={prev.ok ? 'ok' : 'fail'}>{prev.ok ? 'PASS' : 'FAIL'}</td>{/if}
                <td class={last.ok ? 'ok' : 'fail'}>{last.ok ? 'PASS' : 'FAIL'}</td>
              </tr>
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
          <p class="muted small">Ended by {last.ended_by}{last.error ? ` · ${last.error}` : ''}</p>
        {/if}
      </li>
    {/each}
  </ul>
  {#if error}<p class="fail small">{error}</p>{/if}
</section>

<style>
  header { display: flex; align-items: center; gap: 8px; margin-bottom: 6px; }
  h2 { font-size: 14px; margin: 0; }
  .spacer { flex: 1; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  li { border-top: 1px solid var(--line); padding-top: 6px; }
  .row { display: flex; align-items: center; gap: 8px; }
  .link { background: none; border: none; padding: 0; color: var(--text); font-weight: 600; cursor: pointer; }
  .small { font-size: 12px; margin: 2px 0 0; word-break: break-word; }
  .log { font: 11.5px/1.4 var(--mono); color: var(--muted); background: var(--panel-2); border-radius: 6px; padding: 6px; margin: 6px 0 0; white-space: pre-wrap; max-height: 160px; overflow: auto; }
  table { width: 100%; border-collapse: collapse; margin-top: 6px; font-size: 12.5px; }
  th, td { text-align: left; padding: 2px 4px; border-top: 1px solid var(--line); }
  th { font-weight: 500; color: var(--muted); }
  .mono { font-family: var(--mono); }
</style>
