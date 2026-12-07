<script lang="ts">
  import { openExternal } from './api';
  import { reportProblem, SECURITY_REPORT_URL } from './report';

  // "Report a problem": the diagnostics into the clipboard and the bug form in the browser (see report.ts).
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let busy = $state(false);
  async function report() {
    busy = true;
    msg = await reportProblem();
    busy = false;
  }
</script>

<div class="report">
  <button onclick={report} disabled={busy} title="Opens the bug report form on GitHub (needs a GitHub account) and copies the diagnostics to paste into it">Report a problem…</button>
  {#if msg}<p class="small {msg.error ? 'fail' : 'muted'}">{msg.text}</p>{/if}
  <p class="small muted">A security problem? Please not as a public issue:
    <button class="link" onclick={() => openExternal(SECURITY_REPORT_URL)} title="GitHub's private report: only the maintainers see it">report it privately</button>.</p>
</div>

<style>
  .report { display: flex; flex-direction: column; gap: 4px; align-items: flex-start; }
  .small { font-size: 12px; margin: 0; }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; text-decoration: underline; font: inherit; }
</style>
