<script lang="ts">
  import { api, type Check } from './api';

  let { profile }: { profile: string } = $props();
  let checks = $state<Check[]>([]);
  let running = $state(false);
  let error = $state('');

  const marks = { ok: '✔', warn: '!', fail: '✘', skip: '–' } as const;

  async function run() {
    running = true;
    error = '';
    try {
      checks = await api.doctor(profile);
    } catch (e) {
      error = String(e);
    } finally {
      running = false;
    }
  }

  $effect(() => {
    profile;
    checks = [];
  });
</script>

<section>
  <header>
    <h2>Doctor</h2>
    <span class="spacer"></span>
    <button onclick={run} disabled={running}>{running ? 'Checking…' : 'Run checks'}</button>
  </header>
  {#if error}<p class="fail">{error}</p>{/if}
  <ul>
    {#each checks as c (c.id)}
      <li>
        <span class="mark {c.level}" title={c.level}>{marks[c.level]}</span>
        <div>
          <div><b>{c.name}</b> <span class="muted">{c.detail}</span></div>
          {#if c.fix && (c.level === 'fail' || c.level === 'warn')}<div class="fix">→ {c.fix}</div>{/if}
        </div>
      </li>
    {/each}
  </ul>
</section>

<style>
  header { display: flex; align-items: center; gap: 8px; }
  h2 { font-size: 14px; margin: 0; }
  .spacer { flex: 1; }
  ul { list-style: none; margin: 8px 0 0; padding: 0; display: grid; gap: 6px; }
  li { display: grid; grid-template-columns: 18px 1fr; gap: 6px; font-size: 13px; }
  .mark.ok { color: var(--ok); }
  .mark.warn { color: var(--warn); }
  .mark.fail { color: var(--fail); }
  .mark.skip { color: var(--muted); }
  .fix { color: var(--warn); font-family: var(--mono); font-size: 12px; word-break: break-word; }
  .muted { word-break: break-word; }
</style>
