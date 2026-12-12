<script lang="ts">
  import { ask } from './ask';
  import { tick } from 'svelte';
  import { commands, type ConsoleCommand } from './api';
  import { PLACEHOLDERS } from './placeholders';

  // The console's Commands panel: the history, the user's own commands (saved, imported, exported) and the ones
  // STILLSUIT ships. Running or inserting is the console's work (`run`, `insert`).
  let {
    history,
    expression = $bindable(),
    live,
    run,
    insert,
    forget,
    clear,
  }: {
    history: string[];
    expression: string;
    live: boolean;
    run: (code: string) => void;
    insert: (code: string) => void;
    forget: (h: string) => void;
    clear: () => void;
  } = $props();

  let shipped = $state<ConsoleCommand[]>([]);
  let own = $state<ConsoleCommand[]>([]);
  let msg = $state<{ text: string; error: boolean } | null>(null);
  // The name being typed for "Save"; null while not saving.
  let saveName = $state<string | null>(null);
  let nameInput = $state<HTMLInputElement>();

  async function attempt(fn: () => Promise<string | null | void>) {
    msg = null;
    try {
      const text = await fn();
      if (text) msg = { text, error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }

  attempt(async () => {
    ({ shipped, own } = await commands.get());
  });

  const saveOwn = (next: ConsoleCommand[], done: string) =>
    attempt(async () => {
      await commands.save(next);
      own = next;
      return done;
    });

  async function startSave(code: string) {
    expression = code;
    saveName = own.find((c) => c.code === code)?.name ?? '';
    await tick();
    nameInput?.focus();
  }

  function saveCommand(ev: SubmitEvent) {
    ev.preventDefault();
    const name = (saveName ?? '').trim();
    const code = expression.trim();
    if (!name || !code) return;
    const exists = own.some((c) => c.name === name);
    saveName = null;
    saveOwn(exists ? own.map((c) => (c.name === name ? { ...c, code } : c)) : [...own, { name, code }], `"${name}" ${exists ? 'changed' : 'saved'}.`);
  }

  async function remove(c: ConsoleCommand) {
    if (await ask(`Remove your command "${c.name}"?`, 'Remove')) saveOwn(own.filter((o) => o !== c), `"${c.name}" removed.`);
  }

  const exportFile = () =>
    attempt(async () => {
      const path = await commands.export();
      return path && `${own.length} command${own.length === 1 ? '' : 's'} saved to ${path}.`;
    });

  const importFile = () =>
    attempt(async () => {
      const r = await commands.import();
      if (!r) return;
      own = r.own;
      return `Imported: ${r.added} new, ${r.replaced} replaced (same name).`;
    });
</script>

<div class="cmds">
  <div class="bar">
    {#if saveName === null}
      <button onclick={() => startSave(expression.trim())} disabled={!expression.trim()} title="Save what is in the input as your own command">Save the input…</button>
    {:else}
      <form class="save" onsubmit={saveCommand}>
        <input bind:this={nameInput} bind:value={saveName} placeholder="Name" maxlength="80" aria-label="Command name" />
        <button type="submit" disabled={!saveName?.trim() || !expression.trim()}>Save</button>
        <button type="button" onclick={() => (saveName = null)}>Cancel</button>
      </form>
    {/if}
    <span class="spacer"></span>
    <button onclick={importFile} title="Add commands from a file (same name: replaced)">Import…</button>
    <button onclick={exportFile} disabled={!own.length} title="Your commands into a file">Export…</button>
  </div>
  {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</p>{/if}
  <div class="cols">
    <section>
      <h3>History <span class="muted">{history.length}</span>
        {#if history.length}<button class="link" onclick={async () => (await ask('Forget the whole history?', 'Forget')) && clear()}>clear</button>{/if}</h3>
      {#each history as h (h)}
        <div class="cmd">
          <code title={h}>{h}</code>
          <button onclick={() => run(h)} disabled={!live} title="Run">▶</button>
          <button onclick={() => insert(h)} title="Into the input">↵</button>
          <button onclick={() => startSave(h)} title="Save as your own command">★</button>
          <button onclick={() => forget(h)} title="Remove from the history">×</button>
        </div>
      {:else}<p class="small muted">Commands you run show here.</p>{/each}
    </section>
    <section>
      <h3>Yours <span class="muted">{own.length}</span></h3>
      {#each own as c (c.name)}
        <div class="cmd">
          <span class="name" title={c.code}>{c.name}</span>
          <button onclick={() => run(c.code)} disabled={!live} title="Run">▶</button>
          <button onclick={() => insert(c.code)} title="Into the input (to change it, save it again under the same name)">↵</button>
          <button onclick={() => remove(c)} title="Remove">×</button>
        </div>
      {:else}<p class="small muted">Save a command from the input or the history (★).</p>{/each}
      <h3>From STILLSUIT <span class="muted">read only</span></h3>
      {#each shipped as c (c.name)}
        <div class="cmd">
          <span class="name" title={(c.about ? c.about + '\n' : '') + c.code}>{c.name}</span>
          <button onclick={() => run(c.code)} disabled={!live} title="Run">▶</button>
          <button onclick={() => insert(c.code)} title="Into the input">↵</button>
        </div>
      {/each}
      <p class="small muted">Placeholders: {#each PLACEHOLDERS as p, i (p.name)}<code title={p.what}>&lt;{p.name}&gt;</code>{i < PLACEHOLDERS.length - 1 ? ' ' : ''}{/each}</p>
    </section>
  </div>
</div>

<style>
  /* The commands take the place of the console's lines while open (running or inserting one closes them). */
  .cmds { flex: 1; min-height: 0; border-top: 1px solid var(--line); padding: 8px 12px; display: flex; flex-direction: column; gap: 6px; overflow: auto; }
  .bar { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .spacer { flex: 1; }
  form.save { display: flex; gap: 6px; }
  form.save input { width: 200px; }
  .cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 12px; }
  h3 { font-size: 12.5px; margin: 4px 0; display: flex; gap: 6px; align-items: baseline; }
  .cmd { display: flex; gap: 4px; align-items: center; padding: 1px 0; border-top: 1px solid var(--line); font-size: 12.5px; }
  .cmd code, .cmd .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .cmd code { font: 12px var(--mono); }
  .cmd button { padding: 0 6px; font-size: 12px; line-height: 1.6; }
  .small { font-size: 12px; margin: 0; }
  .link { background: none; border: none; padding: 0; color: var(--muted); font-size: 11.5px; text-decoration: underline; cursor: pointer; }
</style>
