<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';

  // For bug reports: version, system, folders, profiles and the last log lines, and the same as text to copy.
  // Passwords and tokens are never in it: they stay in the system keychain; only "login yes/no" is shown.
  type Info = {
    version: string; os: string; arch: string; config_dir: string; data_dir: string; log_file: string;
    profiles: { name: string; kind: string; url: string; shard: string | null; auth: string; has_login: boolean }[];
    log: string[];
  };
  let view = $state<{ info: Info; text: string } | null>(null);
  let msg = $state<{ text: string; error: boolean } | null>(null);

  async function load() {
    view = await invoke<{ info: Info; text: string }>('diag_get').catch((e) => {
      msg = { text: String(e), error: true };
      return null;
    });
  }
  load();

  async function copy() {
    if (!view) return;
    try {
      await navigator.clipboard.writeText(view.text);
      msg = { text: 'Copied. Paste it into your bug report; check it first, it contains your profile names and server addresses.', error: false };
    } catch (e) {
      msg = { text: `Could not copy: ${e}`, error: true };
    }
  }
</script>

{#if view}
  {@const i = view.info}
  <div class="diag">
    <section>
      <h3>About</h3>
      <dl>
        <dt>Version</dt><dd>STILLSUIT {i.version}</dd>
        <dt>System</dt><dd>{i.os} ({i.arch})</dd>
        <dt>Settings</dt><dd class="mono">{i.config_dir}</dd>
        <dt>Data</dt><dd class="mono">{i.data_dir}</dd>
        <dt>Log file</dt><dd class="mono">{i.log_file}</dd>
      </dl>
    </section>
    <section>
      <h3>Profiles</h3>
      {#if i.profiles.length}
        <table>
          <tbody>
            {#each i.profiles as p (p.name)}
              <tr><td>{p.name}</td><td class="muted">{p.kind}</td><td class="mono">{p.url}{p.shard ? ` (${p.shard})` : ''}</td><td>{p.has_login ? 'login stored' : 'no login'}</td></tr>
            {/each}
          </tbody>
        </table>
      {:else}<p class="muted small">None yet.</p>{/if}
    </section>
    <section>
      <h3>Last log lines <span class="muted small">{i.log.length}</span></h3>
      {#if i.log.length}<pre class="log">{i.log.join('\n')}</pre>{:else}<p class="muted small">The log is empty.</p>{/if}
    </section>
    <div class="row">
      <button class="primary" onclick={copy}>Copy diagnostics</button>
      <button onclick={load}>Reload</button>
      {#if msg}<span class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</span>{/if}
    </div>
    <p class="small muted">Passwords and tokens are never part of this: they stay in the system keychain.</p>
  </div>
{:else if msg}<p class="fail small">{msg.text}</p>{/if}

<style>
  .diag { display: flex; flex-direction: column; gap: 12px; max-width: 900px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { font-size: 13.5px; margin: 0 0 8px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 3px 14px; margin: 0; font-size: 13px; }
  dt { color: var(--muted); }
  dd { margin: 0; overflow-wrap: anywhere; }
  .mono { font-family: var(--mono); font-size: 12px; }
  table { border-collapse: collapse; font-size: 13px; width: 100%; }
  td { padding: 2px 8px 2px 0; border-bottom: 1px solid var(--line); }
  .log { max-height: 320px; overflow: auto; margin: 0; font: 11.5px/1.45 var(--mono); white-space: pre-wrap; word-break: break-word; background: var(--panel-2); padding: 6px 8px; border-radius: 6px; }
  .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .small { font-size: 12.5px; margin: 0; }
</style>
