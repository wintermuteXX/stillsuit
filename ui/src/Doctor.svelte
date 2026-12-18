<script lang="ts">
  // Settings → Diagnostics: checks Docker, the server, the login, the tick rate and more for one profile, and says
  // how to fix each problem. Starts with the profile picked in the sidebar.
  import { api, type Check } from './api';
  import { scope } from './scope.svelte';
  import { untrack } from 'svelte';

  let profile = $state(untrack(() => scope.profile));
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
    <h3>Doctor</h3>
    <select bind:value={profile} aria-label="Profile to check">
      {#each scope.profiles as p (p.name)}<option value={p.name}>{p.name}</option>{/each}
    </select>
    <span class="spacer"></span>
    <button onclick={run} disabled={running || !profile}>{running ? 'Checking…' : 'Run checks'}</button>
  </header>
  <p class="muted small">Docker, the server, the login, the tick rate and more for one profile, each with how to fix it.</p>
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
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { font-size: 14px; margin: 0; }
  .small { font-size: 12.5px; margin: 4px 0 0; }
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
