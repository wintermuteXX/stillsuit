<script lang="ts">
  import { reportProblem } from './report';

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
</div>

<style>
  .report { display: flex; flex-direction: column; gap: 4px; align-items: flex-start; }
  .small { font-size: 12px; margin: 0; }
</style>
