<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { applyAppearance } from './theme';

  // Moving STILLSUIT to another computer: the settings into one file, and back. Logins (tokens, passwords) and the
  // Steam key are never in the file: they stay in this computer's keychain, so on the new one each profile logs in
  // once. Importing shows what would change first and keeps a copy of every file it replaces.
  type Change = { path: string; state: 'new' | 'changed' | 'same' };
  type Opened = { path: string; app_version: string; created: string; changes: Change[]; ui: Record<string, string> };

  let busy = $state('');
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let opened = $state<Opened | null>(null);
  let chosen = $state<Record<string, boolean>>({});
  let views = $state(true);
  let done = $state(false);

  /** The app's own view choices (map layer, chart scale, …), kept in the UI's storage. */
  function viewChoices(): Record<string, string> {
    const out: Record<string, string> = {};
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k?.startsWith('stillsuit.')) out[k] = localStorage.getItem(k) ?? '';
    }
    return out;
  }

  async function exportNow() {
    busy = 'export';
    msg = null;
    try {
      const path = await invoke<string | null>('settings_export', { ui: viewChoices() });
      if (path) msg = { text: `Saved to ${path}. Logins are not in it: on the other computer each profile logs in once.`, error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      busy = '';
    }
  }

  async function open() {
    busy = 'open';
    msg = null;
    done = false;
    try {
      const o = await invoke<Opened | null>('settings_open');
      if (!o) return;
      opened = o;
      chosen = Object.fromEntries(o.changes.map((c) => [c.path, c.state !== 'same']));
      views = Object.keys(o.ui).length > 0;
    } catch (e) {
      opened = null;
      msg = { text: String(e), error: true };
    } finally {
      busy = '';
    }
  }

  const picked = $derived(opened ? opened.changes.filter((c) => chosen[c.path] && c.state !== 'same').map((c) => c.path) : []);
  const replaces = $derived(opened ? opened.changes.filter((c) => chosen[c.path] && c.state === 'changed').length : 0);

  async function importNow() {
    if (!opened) return;
    busy = 'import';
    msg = null;
    try {
      const backup = await invoke<string | null>('settings_import', { path: opened.path, only: picked });
      if (views) for (const [k, v] of Object.entries(opened.ui)) localStorage.setItem(k, v);
      if (views) applyAppearance();
      done = true;
      msg = {
        text: `Imported ${picked.length} file${picked.length === 1 ? '' : 's'}${views && Object.keys(opened.ui).length ? ' and the view choices' : ''}.` +
          (backup ? ` The replaced files are kept in ${backup}.` : '') +
          ' Restart STILLSUIT so every part uses them. On a new computer, log in to each profile once (Settings → Profiles).',
        error: false,
      };
      opened = null;
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      busy = '';
    }
  }

  const what = (p: string) =>
    p === 'profiles.toml' ? 'Profiles: servers, user names, code folders, shard colours'
    : p === 'ui.toml' ? 'Tabs: hidden tabs and own tabs'
    : p === 'links.toml' ? 'Own links'
    : p === 'commands.toml' ? 'Own console commands'
    : p === 'rules.toml' ? 'Voice rules for all profiles'
    : p.startsWith('rules/') ? `Voice rules of ${p.slice(6, -5)}`
    : p.startsWith('fishbowl/') ? `Room view settings of ${p.slice(9, -5)}`
    : p.startsWith('scenarios/') ? `Scenario ${p.slice(10)}`
    : p.startsWith('benchmarks/') ? `Benchmark ${p.slice(11)}`
    : p;
  const when = (t: string) => {
    const d = new Date(t);
    return Number.isNaN(d.getTime()) ? t : d.toLocaleString();
  };
</script>

<div class="transfer">
  <section>
    <h3>Export</h3>
    <p class="small muted">
      Writes your settings into one file, to move STILLSUIT to another computer or keep a copy: profiles (servers, user
      names, code folders, shard colours), tabs, room view settings, voice rules, own links, own console commands, scenarios and benchmarks,
      and view choices such as the map layer. <b>Not in it:</b> tokens, passwords and the Steam key (they stay in this
      computer's keychain), fetched bots, recorded stats and logs.
    </p>
    <button class="primary" onclick={exportNow} disabled={!!busy}>{busy === 'export' ? 'Exporting…' : 'Export settings…'}</button>
  </section>

  <section>
    <h3>Import</h3>
    <p class="small muted">Reads a settings file and shows what it would change; nothing is written until you confirm. Files it
      replaces are kept in a backup folder. Settings that are only here stay.</p>
    <button onclick={open} disabled={!!busy}>{busy === 'open' ? 'Reading…' : 'Choose a settings file…'}</button>

    {#if opened}
      <div class="preview">
        <p class="small">From STILLSUIT {opened.app_version}, written {when(opened.created)}.</p>
        {#if opened.changes.length}
          <table>
            <thead><tr><th></th><th>Setting</th><th>Here</th></tr></thead>
            <tbody>
              {#each opened.changes as c (c.path)}
                <tr class:same={c.state === 'same'}>
                  <td><input type="checkbox" bind:checked={chosen[c.path]} disabled={c.state === 'same'} aria-label="Import {c.path}" /></td>
                  <td>{what(c.path)} <span class="muted mono">{c.path}</span></td>
                  <td class={c.state}>{c.state === 'new' ? 'new' : c.state === 'changed' ? 'replaced' : 'the same'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}<p class="small muted">The file has no setting files.</p>{/if}
        {#if Object.keys(opened.ui).length}
          <label class="check"><input type="checkbox" bind:checked={views} /> View choices too ({Object.keys(opened.ui).length})</label>
        {/if}
        <div class="row">
          <button class="primary" onclick={importNow} disabled={!!busy || (!picked.length && !(views && Object.keys(opened.ui).length))}>
            {busy === 'import' ? 'Importing…' : `Import ${picked.length} file${picked.length === 1 ? '' : 's'}`}{replaces ? ` (${replaces} replaced)` : ''}
          </button>
          <button onclick={() => (opened = null)} disabled={!!busy}>Cancel</button>
        </div>
      </div>
    {/if}
  </section>

  {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}" class:done>{msg.text}</p>{/if}
</div>

<style>
  .transfer { display: flex; flex-direction: column; gap: 16px; max-width: 760px; }
  section { display: flex; flex-direction: column; gap: 8px; align-items: flex-start; }
  h3 { margin: 0; font-size: 15px; }
  .small { font-size: 13px; margin: 0; }
  .preview { display: flex; flex-direction: column; gap: 8px; border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; width: 100%; box-sizing: border-box; }
  table { border-collapse: collapse; font-size: 13px; width: 100%; }
  th { text-align: left; color: var(--muted); font-weight: normal; padding: 2px 6px; }
  td { padding: 3px 6px; border-top: 1px solid var(--line); }
  tr.same { opacity: 0.55; }
  td.new { color: var(--ok); }
  td.changed { color: var(--warn); }
  .mono { font-family: var(--mono); font-size: 11.5px; margin-left: 6px; }
  .row { display: flex; gap: 8px; }
  .check { display: flex; gap: 6px; align-items: center; font-size: 13px; }
</style>
