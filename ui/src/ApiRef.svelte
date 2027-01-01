<script lang="ts">
  import { commands as ipc } from './bindings';
  import { tick } from 'svelte';
  import { ago, openExternal } from './api';
  import { blocks, highlight } from './doc';

  type Kind = 'interface' | 'method' | 'property' | 'constant' | 'function' | 'type' | 'global';
  type Entry = { n: string; k: Kind; p: string | null; s: string[]; d: string; dep: boolean; a: string | null };
  type Ref = { source: string; docs: string; entries: Entry[] };

  const KINDS: { id: 'all' | Kind; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'interface', label: 'Classes' },
    { id: 'method', label: 'Methods' },
    { id: 'property', label: 'Properties' },
    { id: 'constant', label: 'Constants' },
    { id: 'type', label: 'Types' },
  ];
  const MAX = 200;

  let ref = $state<Ref | null>(null);
  let q = $state('');
  let kind = $state<'all' | Kind>('all');
  let selected = $state<Entry | null>(null);
  let input: HTMLInputElement | undefined = $state();

  // Loaded on first use: about 300 KB of JSON, generated from @types/screeps at build time.
  // Can only fail in development (the dev server was stopped or restarted); a failed import may be remembered by
  // the browser, so "Reload" reloads the page.
  let loadError = $state('');
  function loadRef() {
    import('./generated/api-ref.json')
      .then((m) => {
        ref = m.default as Ref;
        selected = ref.entries.find((e) => e.n === 'Game') ?? null;
      })
      .catch((e) => (loadError = String(e)));
  }
  loadRef();

  // Examples from docs.screeps.com, read by the app at runtime (the documentation has no licence, so none ship).
  type Examples = { examples: Record<string, string[]>; fetched: number; problem?: string | null };
  let ex = $state<Examples | null>(null);
  let exLoading = $state(false);
  async function loadExamples(refresh: boolean) {
    exLoading = true;
    ex = await ipc.apiExamples(refresh).catch((e) => ({ examples: {}, fetched: 0, problem: String(e) }));
    exLoading = false;
  }
  loadExamples(false);
  const examples = $derived((selected?.a && ex?.examples[selected.a]) || []);

  const byName = $derived(new Map((ref?.entries ?? []).map((e) => [e.n, e])));
  // The entry's own section in the official docs, or its class's.
  const docsAnchor = $derived(selected?.a ?? (selected?.p ? byName.get(selected.p)?.a : null) ?? null);
  const kindName = (k: Kind) => (k === 'interface' ? 'class' : k);
  const loaded = (at: number) => (Date.now() / 1000 - at < 60 ? 'just now' : ago(at));

  function rank(e: Entry, needle: string): number {
    const n = e.n.toLowerCase();
    if (n === needle) return 0;
    const last = n.slice(n.lastIndexOf('.') + 1);
    if (last === needle) return 1;
    if (n.startsWith(needle)) return 2;
    if (last.startsWith(needle)) return 3;
    if (n.includes(needle)) return 4;
    if (needle.length >= 4 && e.d.toLowerCase().includes(needle)) return 6;
    return -1;
  }

  const results = $derived.by(() => {
    if (!ref) return [] as Entry[];
    const needle = q.trim().toLowerCase();
    const pool = ref.entries.filter((e) => kind === 'all' || e.k === kind);
    if (!needle) return pool.filter((e) => e.k === 'interface' || kind !== 'all').slice(0, MAX);
    return pool
      .map((e) => [rank(e, needle), e] as const)
      .filter(([r]) => r >= 0)
      .sort((a, b) => a[0] - b[0] || a[1].n.length - b[1].n.length || a[1].n.localeCompare(b[1].n))
      .slice(0, MAX)
      .map(([, e]) => e);
  });

  const members = $derived(selected?.k === 'interface' && ref ? ref.entries.filter((e) => e.p === selected!.n) : []);

  async function select(e: Entry | undefined | null) {
    if (!e) return;
    selected = e;
    await tick();
    document.getElementById('api-detail')?.scrollTo({ top: 0 });
  }

  function onKey(ev: KeyboardEvent) {
    if (ev.key === '/' && document.activeElement !== input) {
      ev.preventDefault();
      input?.focus();
    }
    if (ev.key === 'Enter' && document.activeElement === input && results[0]) select(results[0]);
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet badge(k: Kind)}<span class="kind k-{k}">{kindName(k)}</span>{/snippet}

<div class="api">
  <div class="list">
    <input bind:this={input} type="search" bind:value={q} placeholder="Search the API ( / )" aria-label="Search the API" />
    <div class="kinds" role="radiogroup" aria-label="Kind">
      {#each KINDS as k (k.id)}
        <button role="radio" aria-checked={kind === k.id} class:on={kind === k.id} onclick={() => (kind = k.id)}>{k.label}</button>
      {/each}
    </div>
    {#if loadError}
      <p class="fail small">The API reference could not be loaded: {loadError}</p>
      <button onclick={() => location.reload()}>Reload</button>
    {:else if !ref}<p class="muted small">Loading…</p>{/if}
    <ul>
      {#each results as e (e.n)}
        <li>
          <button class:sel={selected?.n === e.n} onclick={() => select(e)}>
            <span class="name" class:dep={e.dep}>{e.n}</span>{@render badge(e.k)}
          </button>
        </li>
      {/each}
    </ul>
    {#if ref && results.length === MAX}<p class="muted small">First {MAX} shown; type more to narrow down.</p>{/if}
  </div>

  <div class="detail" id="api-detail">
    {#if selected}
      <div class="head">
        <h2>{selected.n}</h2>
        {@render badge(selected.k)}
        {#if selected.dep}<span class="depmark">deprecated</span>{/if}
        <span class="grow"></span>
        {#if docsAnchor}
          <button class="docs" title={`Opens ${ref?.docs}#${docsAnchor} in your browser`} onclick={() => openExternal(`${ref?.docs}#${docsAnchor}`)}>Official docs ↗</button>
        {:else}<span class="muted small" title="This name exists only in the type definitions">Not in the official docs</span>{/if}
      </div>
      {#if selected.p}
        <p class="small">Member of <button class="link" onclick={() => select(byName.get(selected!.p!))}>{selected.p}</button></p>
      {/if}
      {#each selected.s as s, i (i)}<pre class="sig">{s}</pre>{/each}
      {#if selected.d}
        {#each blocks(selected.d) as b, i (i)}
          {#if b.kind === 'text'}<p class="doc">{b.text}</p>
          {:else if b.kind === 'code'}<pre class="code"><code>{@html highlight(b.code, b.lang)}</code></pre>
          {:else}
            <table class="tbl">
              {#if b.head}<thead><tr>{#each b.head as h, j (j)}<th>{h}</th>{/each}</tr></thead>{/if}
              <tbody>{#each b.rows as r, j (j)}<tr>{#each r as c, k (k)}<td>{c}</td>{/each}</tr>{/each}</tbody>
            </table>
          {/if}
        {/each}
      {:else}<p class="muted small">No description in the type definitions.</p>{/if}
      {#if examples.length}
        <h3>Examples <span class="muted small">from docs.screeps.com</span></h3>
        {#each examples as code, i (i)}<pre class="code"><code>{@html highlight(code)}</code></pre>{/each}
      {/if}
      {#if members.length}
        <h3>Members</h3>
        <ul class="members">
          {#each members as m (m.n)}
            <li>
              <button class="link" class:dep={m.dep} onclick={() => select(m)}>{m.n.slice(selected.n.length + 1)}</button>
              <span>{@render badge(m.k)}</span>
              <span class="muted small">{m.d.split('\n')[0].slice(0, 110)}</span>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
    {#if ref}
      <dl class="credit small">
        <dt>Reference</dt>
        <dd>{ref.source}</dd>
        <dt>Examples</dt>
        <dd>
          <span class="dot" class:good={!!ex?.fetched && !ex.problem} class:bad={!!ex?.problem} aria-hidden="true"></span>
          <button class="link" onclick={() => openExternal(ref!.docs)}>docs.screeps.com</button>
          {#if ex?.problem}<span class="fail">{ex.problem}</span>{/if}
        </dd>
        <dt>Loaded</dt>
        <dd>
          {ex?.fetched ? loaded(ex.fetched) : exLoading ? '…' : 'not yet'} ·
          <button class="link" onclick={() => loadExamples(true)} disabled={exLoading}>{exLoading ? 'Loading…' : 'Reload'}</button>
        </dd>
      </dl>
    {/if}
  </div>
</div>

<style>
  .api { display: grid; grid-template-columns: 320px minmax(0, 1fr); gap: 12px; height: 100%; min-height: 0; }
  .list, .detail { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; min-height: 0; overflow: auto; }
  .list { display: flex; flex-direction: column; gap: 8px; }
  .kinds { display: flex; flex-wrap: wrap; gap: 4px; }
  .kinds button { padding: 2px 8px; font-size: 12px; }
  .kinds button.on { border-color: var(--accent); color: var(--accent); }
  ul { list-style: none; margin: 0; padding: 0; }
  .list li button { display: flex; justify-content: space-between; align-items: center; gap: 8px; width: 100%; background: none; border: 1px solid transparent; padding: 3px 6px; text-align: left; }
  .list li button.sel { border-color: var(--accent); background: var(--panel-2); }
  .name { font-family: var(--mono); font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dep { text-decoration: line-through; opacity: 0.7; }
  /* What an entry is: a quiet colour each, the word says it too. */
  .kind { --k: var(--muted); flex: none; font-size: 11px; line-height: 1.5; padding: 0 7px; border-radius: 10px; color: var(--k); background: color-mix(in srgb, var(--k) 14%, transparent); }
  .k-interface, .k-global { --k: #b3a6f5; }
  .k-method, .k-function { --k: #82b6f0; }
  .k-property { --k: #6cc9ad; }
  .k-constant { --k: #e0ac6c; }
  .k-type { --k: #d99bbd; }
  :global([data-theme='light']) .k-interface, :global([data-theme='light']) .k-global { --k: #5b4bb5; }
  :global([data-theme='light']) .k-method, :global([data-theme='light']) .k-function { --k: #1a5c9e; }
  :global([data-theme='light']) .k-property { --k: #0f6650; }
  :global([data-theme='light']) .k-constant { --k: #855010; }
  :global([data-theme='light']) .k-type { --k: #94365f; }
  .head { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  h2 { font: 600 17px var(--mono); margin: 0; color: var(--accent); }
  h3 { font-size: 13px; margin: 14px 0 6px; }
  .grow { flex: 1; }
  .depmark { font-size: 11px; color: var(--warn); border: 1px solid var(--warn); border-radius: 10px; padding: 0 6px; }
  .sig { font: 12.5px/1.5 var(--mono); background: var(--panel-2); border-radius: 6px; padding: 8px 10px; white-space: pre-wrap; word-break: break-word; margin: 8px 0; }
  .doc { white-space: pre-wrap; line-height: 1.5; }
  .code { font: 12.5px/1.5 var(--mono); background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; padding: 8px 10px; margin: 8px 0; overflow-x: auto; }
  .tbl { border-collapse: collapse; margin: 8px 0; font-size: 13px; }
  .tbl th, .tbl td { border: 1px solid var(--line); padding: 4px 10px; text-align: left; vertical-align: top; white-space: pre-line; }
  .tbl td:first-child { color: var(--muted); }
  /* highlight.js tokens, in the app's colours */
  .code :global(.hljs-keyword), .code :global(.hljs-literal) { color: #c792ea; }
  .code :global(.hljs-string), .code :global(.hljs-regexp) { color: #9ccc65; }
  .code :global(.hljs-number) { color: #f78c6c; }
  .code :global(.hljs-comment) { color: var(--muted); font-style: italic; }
  .code :global(.hljs-title), .code :global(.hljs-title.function_) { color: #82aaff; }
  .code :global(.hljs-built_in), .code :global(.hljs-variable.constant_) { color: var(--accent); }
  .code :global(.hljs-attr), .code :global(.hljs-property) { color: #7fdbca; }
  .code :global(.hljs-params) { color: var(--text); }
  :global([data-theme='light']) .code :global(.hljs-keyword), :global([data-theme='light']) .code :global(.hljs-literal) { color: #7c3aed; }
  :global([data-theme='light']) .code :global(.hljs-string), :global([data-theme='light']) .code :global(.hljs-regexp) { color: #2e7d32; }
  :global([data-theme='light']) .code :global(.hljs-number) { color: #c2410c; }
  :global([data-theme='light']) .code :global(.hljs-title), :global([data-theme='light']) .code :global(.hljs-title.function_) { color: #1d4ed8; }
  :global([data-theme='light']) .code :global(.hljs-attr), :global([data-theme='light']) .code :global(.hljs-property) { color: #0f766e; }
  .members li { display: grid; grid-template-columns: 180px 76px minmax(0, 1fr); align-items: center; gap: 8px; padding: 4px 0; border-top: 1px solid var(--line); }
  .members .link { font-family: var(--mono); font-size: 12.5px; }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; text-align: left; }
  .small { font-size: 12.5px; }
  .docs { padding: 3px 10px; font-size: 13px; }
  .credit { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 4px 16px; margin: 20px 0 0; padding-top: 10px; border-top: 1px solid var(--line); }
  .credit dt { color: var(--muted); }
  .credit dd { margin: 0; }
  .dot { display: inline-block; width: 8px; height: 8px; margin-right: 4px; border-radius: 50%; background: var(--muted); }
  .dot.good { background: var(--ok); }
  .dot.bad { background: var(--fail); }
  @media (max-width: 760px) { .api { grid-template-columns: 1fr; grid-template-rows: 40% 1fr; } }
</style>
