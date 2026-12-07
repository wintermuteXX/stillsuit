<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import { api, fishbowl, openExternal, type ConsoleEvent } from './api';
  import { consoleHtml } from './consoleHtml';
  import { invoke } from '@tauri-apps/api/core';
  import { scope, inUse, multi, colorOf, target } from './scope.svelte';
  import { fill, hint, PLACEHOLDERS } from './placeholders';

  let { profile, canLogin, oncpu }: { profile: string; canLogin: boolean; oncpu: (cpu: number, memory: number) => void } =
    $props();

  type Line = { id: number; time: string; kind: 'log' | 'result' | 'error' | 'info' | 'input'; text: string; html?: string; shard?: string | null };
  const MAX_LINES = 1000;

  let lines = $state<Line[]>([]);
  let conn = $state<'off' | 'connecting' | 'live'>('off');
  let expression = $state('');
  let follow = $state(true);
  let box: HTMLDivElement | undefined = $state();
  let nextId = 0;
  let unlisten: UnlistenFn | undefined;
  let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
  let current = '';

  // Lines arrive unescaped from Rust. Logs and results are shown as the Screeps client shows them (bots format them
  // with HTML), through a sanitiser (consoleHtml.ts); errors, input and notes stay plain text.
  let paused = $state(false);
  let held = $state<Line[]>([]);
  let input: HTMLInputElement | undefined = $state();
  // Structured bot events with type "stats" arrive every few ticks; they feed the tiles, not the console.
  const isStats = (s: string) => /^@stillsuit \{"type":"stats"/.test(s);

  // Several shards in use (MMO): each line shows its shard; the chips show one shard's lines (they follow the
  // sidebar's pick until changed here), and commands go to the shard picked next to the input.
  let filter = $state('');
  let runOn = $state('');
  $effect(() => {
    filter = scope.shard;
    runOn = target() ?? '';
  });
  const visible = $derived(filter && multi() ? lines.filter((l) => !l.shard || l.shard === filter) : lines);

  async function push(kind: Line['kind'], texts: string[], shard: string | null = null) {
    const time = new Date().toLocaleTimeString();
    const made = texts.map((t) => ({ id: nextId++, time, kind, text: t, shard, html: kind === 'log' || kind === 'result' ? consoleHtml(t) : undefined }));
    // While paused, the bot's log lines wait; your own input, results, errors and notes still show.
    if (paused && kind === 'log') {
      held.push(...made);
      if (held.length > MAX_LINES) held.splice(0, held.length - MAX_LINES);
      return;
    }
    lines.push(...made);
    if (lines.length > MAX_LINES) lines.splice(0, lines.length - MAX_LINES);
    if (follow) {
      await tick();
      box?.scrollTo({ top: box.scrollHeight });
    }
  }

  async function connect(name: string) {
    clearTimeout(reconnectTimer);
    current = name;
    conn = 'connecting';
    try {
      const user = await api.consoleStart(name);
      if (current === name) push('info', [`connected to ${name} as ${user}`]);
    } catch (e) {
      conn = 'off';
      push('error', [`console: ${e}`]);
    }
  }

  async function onEvent(e: ConsoleEvent) {
    if (e.profile !== current) return;
    const ev = e.event;
    switch (ev.kind) {
      case 'connected': conn = 'live'; break;
      case 'log': {
        const shown = ev.lines.filter((l) => !isStats(l));
        if (shown.length) push('log', shown, ev.shard);
        break;
      }
      case 'result': push('result', ev.lines, ev.shard); break;
      case 'error': push('error', [ev.message], ev.shard); break;
      // The tile shows the CPU of the shard acted on.
      case 'cpu': if (!ev.shard || ev.shard === (target() ?? ev.shard)) oncpu(ev.cpu, ev.memory); break;
      case 'disconnected':
        conn = 'off';
        push('info', [`disconnected (${ev.reason}); reconnecting in 5 s`]);
        reconnectTimer = setTimeout(() => connect(current), 5000);
        break;
    }
  }

  listen<ConsoleEvent>('console', (e) => onEvent(e.payload)).then((u) => (unlisten = u));

  // Reconnect when the profile changes. Only `profile` and `canLogin` are dependencies: the work runs
  // untracked, because `push` reads and writes `lines` (tracking it looped the effect forever).
  $effect(() => {
    const name = profile;
    const login = canLogin;
    untrack(() => {
      lines = [];
      if (login) connect(name);
      else {
        api.consoleStop();
        conn = 'off';
        current = name;
        push('info', [`profile ${name} has no login; console needs one (stillsuit profile login ${name})`]);
      }
    });
  });

  onDestroy(() => {
    clearTimeout(reconnectTimer);
    unlisten?.();
    api.consoleStop();
  });

  // ---- history, own and shipped commands, placeholders ----
  type Cmd = { name: string; code: string; about?: string };
  const HISTORY_KEY = 'stillsuit.console.history';
  const HISTORY_MAX = 200;
  const readHistory = (): string[] => {
    try {
      const h = JSON.parse(localStorage.getItem(HISTORY_KEY) ?? '[]');
      return Array.isArray(h) ? h.filter((x) => typeof x === 'string') : [];
    } catch {
      return [];
    }
  };
  let history = $state<string[]>(readHistory());
  const keepHistory = () => localStorage.setItem(HISTORY_KEY, JSON.stringify(history));
  function remember(expr: string) {
    history = [expr, ...history.filter((h) => h !== expr)].slice(0, HISTORY_MAX);
    keepHistory();
  }
  function forget(expr: string) {
    history = history.filter((h) => h !== expr);
    keepHistory();
  }
  // ↑/↓ in the input walk the history; -1 is what was being typed.
  let histPos = -1;
  let typed = '';
  async function onKey(e: KeyboardEvent) {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    if (!history.length) return;
    e.preventDefault();
    if (histPos === -1) typed = expression;
    histPos = e.key === 'ArrowUp' ? Math.min(history.length - 1, histPos + 1) : Math.max(-1, histPos - 1);
    expression = histPos === -1 ? typed : history[histPos];
    await tick();
    input?.setSelectionRange(expression.length, expression.length);
  }

  let shipped = $state<Cmd[]>([]);
  let own = $state<Cmd[]>([]);
  let panel = $state(false);
  let panelMsg = $state<{ text: string; error: boolean } | null>(null);
  let saveName = $state<string | null>(null);
  async function loadCommands() {
    try {
      const c = await invoke<{ shipped: Cmd[]; own: Cmd[] }>('commands_get');
      shipped = c.shipped;
      own = c.own;
    } catch (e) {
      panelMsg = { text: String(e), error: true };
    }
  }
  loadCommands();
  async function saveOwn(next: Cmd[], done: string) {
    try {
      await invoke('commands_save', { own: next });
      own = next;
      panelMsg = { text: done, error: false };
    } catch (e) {
      panelMsg = { text: String(e), error: true };
    }
  }
  function startSave(code: string) {
    expression = code;
    saveName = own.find((c) => c.code === code)?.name ?? '';
    panel = true;
  }
  function saveCommand(ev: SubmitEvent) {
    ev.preventDefault();
    const name = (saveName ?? '').trim();
    const code = expression.trim();
    if (!name || !code) return;
    const exists = own.some((c) => c.name === name);
    const next = exists ? own.map((c) => (c.name === name ? { ...c, code } : c)) : [...own, { name, code }];
    saveName = null;
    saveOwn(next, exists ? `"${name}" changed.` : `"${name}" saved.`);
  }
  function removeOwn(c: Cmd) {
    if (!confirm(`Remove your command "${c.name}"?`)) return;
    saveOwn(own.filter((o) => o !== c), `"${c.name}" removed.`);
  }
  async function exportCommands() {
    panelMsg = null;
    try {
      const path = await invoke<string | null>('commands_export');
      if (path) panelMsg = { text: `${own.length} command${own.length === 1 ? '' : 's'} saved to ${path}.`, error: false };
    } catch (e) {
      panelMsg = { text: String(e), error: true };
    }
  }
  async function importCommands() {
    panelMsg = null;
    try {
      const r = await invoke<{ added: number; replaced: number; own: Cmd[] } | null>('commands_import');
      if (!r) return;
      own = r.own;
      panelMsg = { text: `Imported: ${r.added} new, ${r.replaced} replaced (same name).`, error: false };
    } catch (e) {
      panelMsg = { text: String(e), error: true };
    }
  }
  async function insert(code: string) {
    expression = code;
    histPos = -1;
    panel = false;
    await tick();
    input?.focus();
  }

  // What will run: the placeholders filled in from the room view and the shard picked here.
  const filled = $derived(fill(expression.trim(), scope.view, multi() ? runOn || null : null));

  async function runCode(code: string) {
    const f = fill(code.trim(), scope.view, multi() ? runOn || null : null);
    if (f.missing.length) {
      push('error', [`Not run: ${f.missing.map((m) => `<${m}>: ${hint(m)}`).join('; ')}`]);
      return;
    }
    remember(code.trim());
    panel = false; // show the result
    await execute(f.code);
  }

  async function run(ev: SubmitEvent) {
    ev.preventDefault();
    const expr = expression.trim();
    if (!expr || filled.missing.length) return;
    expression = '';
    histPos = -1;
    await runCode(expr);
  }

  async function togglePause() {
    paused = !paused;
    if (!paused && held.length) {
      lines.push(...held);
      held = [];
      if (lines.length > MAX_LINES) lines.splice(0, lines.length - MAX_LINES);
      follow = true;
      await tick();
      box?.scrollTo({ top: box.scrollHeight });
    }
  }

  async function execute(expr: string, shard: string | null = runOn || null) {
    push('input', [`> ${expr}`], multi() ? shard : null);
    try {
      await api.consoleExec(profile, expr, shard);
    } catch (e) {
      push('error', [String(e)]);
    }
  }

  // Links in bot output (see consoleHtml.ts): run or fill in a command, open a room, open a web page.
  async function onClick(ev: MouseEvent) {
    const a = (ev.target as Element).closest('a');
    if (!a) return;
    ev.preventDefault();
    const d = a.dataset;
    // A link acts on the shard of its line.
    const lineShard = (a.closest('[data-shard]') as HTMLElement | null)?.dataset.shard || null;
    if (d.run != null) {
      if (conn === 'live') execute(d.run, lineShard ?? (runOn || null));
    } else if (d.fill != null) {
      expression = d.fill;
      await tick();
      input?.focus();
    } else if (d.room) {
      try {
        const st = await fishbowl.status().catch(() => null);
        if (lineShard && (st?.profile !== profile || st?.shard !== lineShard)) await invoke('fishbowl_start', { name: profile, shard: lineShard });
        await api.fishbowlOpen(profile);
        await fishbowl.pick(d.room);
      } catch (e) {
        push('error', [`room view: ${e}`]);
      }
    } else if (d.url) openExternal(d.url);
  }

  function onScroll() {
    if (!box) return;
    follow = box.scrollHeight - box.scrollTop - box.clientHeight < 30;
  }
</script>

<section class="console">
  <header>
    <h2>Console</h2>
    <span class="state {conn}">{conn === 'live' ? '● live' : conn === 'connecting' ? '○ connecting' : '○ off'}</span>
    {#if multi()}
      <div class="chips" role="group" aria-label="Show the lines of">
        <button class="chip" class:on={filter === ''} aria-pressed={filter === ''} onclick={() => (filter = '')}>All</button>
        {#each inUse() as s (s.name)}
          <button class="chip" class:on={filter === s.name} aria-pressed={filter === s.name} style:--c={s.color} onclick={() => (filter = s.name)}><i class="sdot" style:background={s.color}></i>{s.name}</button>
        {/each}
      </div>
    {/if}
    <span class="spacer"></span>
    <button onclick={togglePause} class:on={paused} aria-pressed={paused} title="Hold new log lines (your commands and errors still show)">
      {paused ? `▶ Resume${held.length ? ` (${held.length} new)` : ''}` : '❚❚ Pause'}
    </button>
    <button onclick={() => { lines = []; held = []; }}>Clear</button>
    {#if conn === 'off' && canLogin}<button onclick={() => connect(profile)}>Connect</button>{/if}
  </header>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <div class="lines" hidden={panel} bind:this={box} onscroll={onScroll} onclick={onClick} role="log" aria-live={paused ? 'off' : 'polite'}>
    {#each visible as l (l.id)}
      <div class="line {l.kind}" data-shard={l.shard ?? ''}><span class="time">{l.time}</span>{#if l.shard && multi()}<span class="shard" title={l.shard}><i class="sdot" style:background={colorOf(l.shard)}></i>{l.shard.replace('shard', 's')}</span>{/if}{#if l.html != null}<span class="text html">{@html l.html}</span>{:else}<span class="text">{l.text}</span>{/if}</div>
    {/each}
    {#if paused}<div class="paused">Paused{held.length ? ` · ${held.length} new line${held.length === 1 ? '' : 's'} waiting` : ''}</div>{/if}
  </div>
  {#if panel}
    <div class="cmds">
      <div class="cmd-bar">
        {#if saveName === null}
          <button onclick={() => startSave(expression.trim())} disabled={!expression.trim()} title="Save what is in the input as your own command">Save the input…</button>
        {:else}
          <form class="save" onsubmit={saveCommand}>
            <!-- svelte-ignore a11y_autofocus -->
            <input bind:value={saveName} placeholder="Name" maxlength="80" autofocus aria-label="Command name" />
            <button type="submit" disabled={!saveName?.trim() || !expression.trim()}>Save</button>
            <button type="button" onclick={() => (saveName = null)}>Cancel</button>
          </form>
        {/if}
        <span class="spacer"></span>
        <button onclick={importCommands} title="Add commands from a file (same name: replaced)">Import…</button>
        <button onclick={exportCommands} disabled={!own.length} title="Your commands into a file">Export…</button>
      </div>
      {#if panelMsg}<p class="small {panelMsg.error ? 'fail' : 'ok'}">{panelMsg.text}</p>{/if}
      <div class="cmd-cols">
        <section>
          <h3>History <span class="muted">{history.length}</span>
            {#if history.length}<button class="link" onclick={() => confirm('Forget the whole history?') && ((history = []), keepHistory())}>clear</button>{/if}</h3>
          {#each history as h (h)}
            <div class="cmd">
              <code title={h}>{h}</code>
              <button onclick={() => runCode(h)} disabled={conn !== 'live'} title="Run">▶</button>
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
              <button onclick={() => runCode(c.code)} disabled={conn !== 'live'} title="Run">▶</button>
              <button onclick={() => insert(c.code)} title="Into the input (to change it, save it again under the same name)">↵</button>
              <button onclick={() => removeOwn(c)} title="Remove">×</button>
            </div>
          {:else}<p class="small muted">Save a command from the input or the history (★).</p>{/each}
          <h3>From STILLSUIT <span class="muted">read only</span></h3>
          {#each shipped as c (c.name)}
            <div class="cmd">
              <span class="name" title={(c.about ? c.about + '\n' : '') + c.code}>{c.name}</span>
              <button onclick={() => runCode(c.code)} disabled={conn !== 'live'} title="Run">▶</button>
              <button onclick={() => insert(c.code)} title="Into the input">↵</button>
            </div>
          {/each}
          <p class="small muted">Placeholders: {#each PLACEHOLDERS as p, i (p.name)}<code title={p.what}>&lt;{p.name}&gt;</code>{i < PLACEHOLDERS.length - 1 ? ' ' : ''}{/each}</p>
        </section>
      </div>
    </div>
  {/if}
  <form onsubmit={run}>
    {#if multi()}
      <select bind:value={runOn} aria-label="Run on shard" title="Run on this shard" style:border-color={colorOf(runOn)}>
        {#each inUse() as s (s.name)}<option value={s.name}>{s.name}</option>{/each}
      </select>
    {/if}
    <input bind:this={input} bind:value={expression} onkeydown={onKey} placeholder="Game.time   (↑ ↓ history, <room> and more fill in)" disabled={conn !== 'live'} aria-label="Console expression" />
    <button type="submit" disabled={conn !== 'live' || !expression.trim() || filled.missing.length > 0}>Run</button>
    <button type="button" onclick={() => (panel = !panel)} aria-pressed={panel} class:on={panel} title="History, your commands and the ones STILLSUIT ships">Commands</button>
  </form>
  {#if filled.used.length && expression.trim()}
    <p class="preview" class:fail={filled.missing.length > 0}>
      {#if filled.missing.length}Needs {filled.missing.map((m) => `<${m}> (${hint(m)})`).join(', ')}{:else}→ {filled.code}{/if}
    </p>
  {/if}
</section>

<style>
  .console { display: flex; flex-direction: column; min-height: 0; height: 100%; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; }
  header { display: flex; align-items: center; gap: 8px; padding: 8px 12px; border-bottom: 1px solid var(--line); }
  h2 { font-size: 14px; margin: 0; }
  .spacer { flex: 1; }
  .state { font-size: 12px; color: var(--muted); }
  .state.live { color: var(--ok); }
  .lines { flex: 1; overflow: auto; padding: 6px 12px; font: 12.5px/1.5 var(--mono); }
  .line { display: flex; gap: 10px; white-space: pre-wrap; word-break: break-word; }
  .time { color: var(--muted); flex: none; }
  .result .text { color: var(--accent); }
  .error .text { color: var(--fail); }
  .info .text { color: var(--muted); font-style: italic; }
  .input .text { color: var(--muted); }
  button.on { border-color: var(--accent); color: var(--accent); }
  .paused { position: sticky; bottom: 0; margin-top: 4px; padding: 3px 8px; font: 12px var(--mono); color: var(--accent); background: var(--panel-2); border: 1px solid var(--accent); border-radius: 4px; text-align: center; }
  /* Bot HTML, as in the Screeps client: links underlined and clickable, tables compact, images inline. */
  .html :global(a) { color: inherit; text-decoration: underline; cursor: pointer; }
  .html :global(a[data-run]), .html :global(a[data-fill]), .html :global(a[data-room]) { color: #8ab4f8; }
  .html :global(table) { border-collapse: collapse; margin: 2px 0; }
  .html :global(td), .html :global(th) { padding: 0 6px; vertical-align: top; text-align: left; }
  .html :global(img) { vertical-align: middle; max-height: 32px; }
  .html :global(p), .html :global(div), .html :global(pre), .html :global(ul), .html :global(ol) { margin: 0; }
  .html :global(h1), .html :global(h2), .html :global(h3), .html :global(h4) { font-size: 1em; margin: 2px 0; }
  form { display: flex; gap: 8px; padding: 8px 12px; border-top: 1px solid var(--line); }
  form input { flex: 1; font-family: var(--mono); }
  .preview { margin: -4px 12px 6px; font: 12px var(--mono); color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .preview.fail { color: var(--fail); font-family: inherit; }
  /* The commands take the place of the lines while open (running or inserting one closes them). */
  .cmds { flex: 1; min-height: 0; border-top: 1px solid var(--line); padding: 8px 12px; display: flex; flex-direction: column; gap: 6px; overflow: auto; }
  .lines[hidden] { display: none; }
  .cmd-bar { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  form.save { padding: 0; border: none; gap: 6px; }
  form.save input { font-family: inherit; width: 200px; flex: none; }
  .cmd-cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 12px; }
  .cmd-cols h3 { font-size: 12.5px; margin: 4px 0; display: flex; gap: 6px; align-items: baseline; }
  .cmd { display: flex; gap: 4px; align-items: center; padding: 1px 0; border-top: 1px solid var(--line); font-size: 12.5px; }
  .cmd code, .cmd .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .cmd code { font: 12px var(--mono); }
  .cmd button { padding: 0 6px; font-size: 12px; line-height: 1.6; }
  .small { font-size: 12px; margin: 0; }
  .link { background: none; border: none; padding: 0; color: var(--muted); font-size: 11.5px; text-decoration: underline; cursor: pointer; }
  .chips { display: flex; gap: 4px; flex-wrap: wrap; }
  .chip { font-size: 12px; padding: 1px 8px; border-radius: 999px; background: none; display: inline-flex; align-items: center; gap: 5px; }
  .chip.on { border-color: var(--c, var(--accent)); color: var(--text); background: var(--panel-2); }
  .sdot { width: 8px; height: 8px; border-radius: 50%; display: inline-block; flex: none; }
  .shard { flex: none; display: inline-flex; align-items: center; gap: 4px; color: var(--muted); min-width: 3ch; }
</style>
