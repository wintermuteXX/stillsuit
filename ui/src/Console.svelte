<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import { api, fishbowl, openExternal, type ConsoleEvent } from './api';
  import { consoleHtml } from './consoleHtml';

  let { profile, canLogin, oncpu }: { profile: string; canLogin: boolean; oncpu: (cpu: number, memory: number) => void } =
    $props();

  type Line = { id: number; time: string; kind: 'log' | 'result' | 'error' | 'info' | 'input'; text: string; html?: string };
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

  async function push(kind: Line['kind'], texts: string[]) {
    const time = new Date().toLocaleTimeString();
    const made = texts.map((t) => ({ id: nextId++, time, kind, text: t, html: kind === 'log' || kind === 'result' ? consoleHtml(t) : undefined }));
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
        if (shown.length) push('log', shown);
        break;
      }
      case 'result': push('result', ev.lines); break;
      case 'error': push('error', [ev.message]); break;
      case 'cpu': oncpu(ev.cpu, ev.memory); break;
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

  async function run(ev: SubmitEvent) {
    ev.preventDefault();
    const expr = expression.trim();
    if (!expr) return;
    expression = '';
    await execute(expr);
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

  async function execute(expr: string) {
    push('input', [`> ${expr}`]);
    try {
      await api.consoleExec(profile, expr);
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
    if (d.run != null) {
      if (conn === 'live') execute(d.run);
    } else if (d.fill != null) {
      expression = d.fill;
      await tick();
      input?.focus();
    } else if (d.room) {
      try {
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
    <span class="spacer"></span>
    <button onclick={togglePause} class:on={paused} aria-pressed={paused} title="Hold new log lines (your commands and errors still show)">
      {paused ? `▶ Resume${held.length ? ` (${held.length} new)` : ''}` : '❚❚ Pause'}
    </button>
    <button onclick={() => { lines = []; held = []; }}>Clear</button>
    {#if conn === 'off' && canLogin}<button onclick={() => connect(profile)}>Connect</button>{/if}
  </header>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <div class="lines" bind:this={box} onscroll={onScroll} onclick={onClick} role="log" aria-live={paused ? 'off' : 'polite'}>
    {#each lines as l (l.id)}
      <div class="line {l.kind}"><span class="time">{l.time}</span>{#if l.html != null}<span class="text html">{@html l.html}</span>{:else}<span class="text">{l.text}</span>{/if}</div>
    {/each}
    {#if paused}<div class="paused">Paused{held.length ? ` · ${held.length} new line${held.length === 1 ? '' : 's'} waiting` : ''}</div>{/if}
  </div>
  <form onsubmit={run}>
    <input bind:this={input} bind:value={expression} placeholder="Game.time" disabled={conn !== 'live'} aria-label="Console expression" />
    <button type="submit" disabled={conn !== 'live' || !expression.trim()}>Run</button>
  </form>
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
</style>
