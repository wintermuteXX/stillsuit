<script lang="ts">
  import { setup, type McpStatus } from './api';

  let { profile, hasLogin }: { profile: string; hasLogin: boolean } = $props();
  let st = $state<McpStatus | null>(null);
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let copied = $state(false);

  async function load() {
    msg = null;
    st = await setup.mcpStatus(profile).catch((e) => ((msg = { text: String(e), error: true }), null));
  }
  async function connect() {
    try {
      msg = { text: await setup.mcpConnect(profile), error: false };
      await load();
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }
  async function copy() {
    if (!st) return;
    await navigator.clipboard.writeText(st.command);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
  $effect(() => {
    profile;
    load();
  });
</script>

<div class="mcp">
  <p class="muted small">
    Claude Code can then read rooms, the console and memory of <b>{profile}</b> and push code, through the community
    server <code>screeps-mcp</code>. STILLSUIT starts it with the login from the keychain; no secret is written to a file.
  </p>
  {#if !hasLogin}
    <p class="warn small">Log in first: Claude Code uses this profile's login.</p>
  {:else if st}
    <ul class="small">
      <li class={st.node_ok ? 'ok' : 'fail'}>Node.js {st.node ?? 'not found'}{st.node_ok ? '' : ' — needs 20 or newer (nodejs.org)'}</li>
      <li class={st.claude_cli ? 'ok' : 'muted'}>Claude Code CLI {st.claude_cli ? 'found' : 'not found in PATH'}</li>
      <li class={st.registered ? 'ok' : 'muted'}>{st.registered ? 'Connected' : 'Not connected yet'}</li>
    </ul>
    {#if !st.registered}
      {#if st.claude_cli}
        <button class="primary" onclick={connect} disabled={!st.node_ok}>Connect Claude Code</button>
      {:else}
        <p class="small">Run this once in a terminal (or ask Claude Code to run it):</p>
        <div class="cmd"><code>{st.command}</code><button onclick={copy}>{copied ? 'Copied' : 'Copy'}</button></div>
      {/if}
    {/if}
  {/if}
  {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</p>{/if}
</div>

<style>
  .small { font-size: 12.5px; margin: 4px 0; }
  ul { list-style: none; padding: 0; margin: 6px 0; }
  .cmd { display: flex; gap: 8px; align-items: flex-start; background: var(--panel-2); border-radius: 6px; padding: 6px 8px; }
  .cmd code { flex: 1; font: 12px/1.4 var(--mono); word-break: break-all; }
  code { font-family: var(--mono); }
</style>
