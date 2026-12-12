<script lang="ts">
  // Edits one scenario (TOML) and its test code files, checked as you type; read only for scenarios outside your folder.
  import { ask } from './ask';
  import { onDestroy } from 'svelte';
  import { api, type ScenarioFile } from './api';

  let { path, oncopy, onclose }: { path: string; oncopy: (path: string) => void; onclose: (changed: boolean) => void } = $props();

  type Doc = { file: string; path: string | null; text: string; saved: string; editable: boolean };
  let docs = $state<Doc[]>([]);
  let current = $state(0);
  let scenario = $state<ScenarioFile | null>(null);
  let problem = $state<string | null>(null);
  let checking = $state(false);
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let reference = $state('');
  let changed = false;

  const doc = $derived(docs[current]);
  const dirty = $derived(docs.some((d) => d.text !== d.saved));

  async function load() {
    try {
      const f = await api.scenarioRead(path);
      scenario = f;
      const dir = f.path.slice(0, f.path.length - f.file.length);
      const list: Doc[] = [{ file: f.file, path: f.path, text: f.text, saved: f.text, editable: f.editable }];
      for (const [code, exists] of f.code) {
        if (exists) {
          const c = await api.scenarioRead(dir + code);
          list.push({ file: code, path: c.path, text: c.text, saved: c.text, editable: c.editable });
        } else {
          // Missing test code: a new, empty file of yours (saved when you save it).
          list.push({ file: code, path: null, text: '', saved: '', editable: f.editable });
        }
      }
      docs = list;
      check();
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }
  load();
  api.scenarioTemplates().then((t) => (reference = t.reference)).catch(() => {});

  // Checked like the runner would, a moment after typing stops.
  let timer: ReturnType<typeof setTimeout> | undefined;
  function check() {
    clearTimeout(timer);
    const d = docs[0];
    if (!d) return;
    checking = true;
    timer = setTimeout(async () => {
      problem = await api.scenarioCheck(d.text).catch((e) => String(e));
      checking = false;
    }, 350);
  }
  onDestroy(() => clearTimeout(timer));

  function edited() {
    if (current === 0) check();
  }

  async function save() {
    msg = null;
    try {
      for (const d of docs.filter((d) => d.editable && d.text !== d.saved)) {
        const p = await api.scenarioSave(d.file, d.text);
        d.saved = d.text;
        if (d === docs[0]) problem = p;
      }
      changed = true;
      msg = problem ? { text: `Saved, but it does not run yet: ${problem}`, error: true } : { text: 'Saved.', error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }

  async function close() {
    if (dirty && !(await ask('Close without saving your changes?', 'Close without saving'))) return;
    onclose(changed);
  }

  function keydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === 's') {
      e.preventDefault();
      if (doc?.editable) save();
    } else if (e.key === 'Escape') {
      close();
    } else if (e.key === 'Tab' && e.target instanceof HTMLTextAreaElement && doc?.editable) {
      // Two spaces instead of leaving the field.
      e.preventDefault();
      const t = e.target;
      const at = t.selectionStart;
      doc.text = doc.text.slice(0, at) + '  ' + doc.text.slice(t.selectionEnd);
      requestAnimationFrame(() => t.setSelectionRange(at + 2, at + 2));
      edited();
    }
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Scenario editor">
    <header>
      <h2>{scenario?.file ?? 'Scenario'}</h2>
      {#if scenario && !scenario.editable}<span class="muted small">read only (shipped with STILLSUIT)</span>{/if}
      <span class="grow"></span>
      {#if scenario && !scenario.editable}
        <button class="primary" onclick={() => oncopy(scenario!.path)}>Copy to edit</button>
      {:else}
        <button class="primary" onclick={save} disabled={!dirty} title="Ctrl+S">Save</button>
      {/if}
      <button onclick={close} title="Esc">Close</button>
    </header>
    {#if docs.length > 1}
      <div class="tabs" role="tablist">
        {#each docs as d, i (d.file)}
          <button role="tab" aria-selected={i === current} class:active={i === current} onclick={() => (current = i)}>
            {d.file}{d.text !== d.saved ? ' •' : ''}{d.path == null ? ' (new)' : ''}</button>
        {/each}
      </div>
    {/if}
    <div class="body">
      <div class="editor">
        {#if doc}
          <textarea bind:value={doc.text} oninput={edited} readonly={!doc.editable} spellcheck="false" aria-label="Content of {doc.file}"
            placeholder={current > 0 ? 'Test code: a main loop, e.g. module.exports.loop = function () { … }' : ''}></textarea>
          {#if current === 0}
            <p class="status small {checking ? 'muted' : problem ? 'fail' : 'ok'}">{checking ? 'Checking…' : problem ? problem : '✓ Runs as it is'}</p>
          {:else}
            <p class="status small muted">JavaScript the player runs instead of a bot (its main module).</p>
          {/if}
        {/if}
        {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</p>{/if}
      </div>
      <aside>
        <h3>Reference</h3>
        <pre>{reference}</pre>
        <p class="small muted">All of it in docs/SCENARIOS.md. Runs need a local profile with a code folder.</p>
      </aside>
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.45); display: flex; align-items: center; justify-content: center; z-index: 50; }
  .dialog { background: var(--bg); border: 1px solid var(--line); border-radius: 10px; width: min(1200px, 94vw); height: min(820px, 90vh);
    display: flex; flex-direction: column; padding: 12px 14px; gap: 8px; }
  header { display: flex; align-items: center; gap: 8px; }
  h2 { margin: 0; font-size: 15px; font-family: var(--mono); }
  h3 { margin: 0 0 6px; font-size: 13px; }
  .grow { flex: 1; }
  .tabs { display: flex; gap: 4px; }
  .tabs button { font-family: var(--mono); font-size: 12px; }
  .tabs button.active { border-color: var(--accent); color: var(--accent-dark); }
  .body { flex: 1; display: flex; gap: 12px; min-height: 0; }
  .editor { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  textarea { flex: 1; resize: none; font: 12.5px/1.5 var(--mono); tab-size: 2; padding: 8px; background: var(--panel-2); color: var(--text);
    border: 1px solid var(--line); border-radius: 6px; }
  textarea[readonly] { opacity: 0.85; }
  .status { margin: 6px 0 0; white-space: pre-wrap; font-family: var(--mono); }
  aside { width: 470px; display: flex; flex-direction: column; min-height: 0; }
  aside pre { flex: 1; overflow: auto; margin: 0; font: 11.5px/1.45 var(--mono); background: var(--panel); border: 1px solid var(--line);
    border-radius: 6px; padding: 8px; color: var(--muted); font-size: 11px; }
  .small { font-size: 12.5px; }
  .ok { color: var(--ok); }
  .fail { color: var(--fail); }
  .muted { color: var(--muted); }
  @media (max-width: 900px) { aside { display: none; } }
</style>
