<script lang="ts" module>
  import { commands as ipc, type Value } from './bindings';
  // Kept while the app runs, so leaving the tab and coming back neither loses the view nor reads Memory again:
  // per profile, what was loaded last.
  type Loaded = { base: string; data: unknown; open: Set<string> };
  const loadedFor = new Map<string, Loaded>();
  let lastProfile = '';
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { scope, current, multi, colorOf, target } from './scope.svelte';
  import { latest } from './latest';

  // Memory and memory segments of a profile's player. Read once when a profile is first shown, then only on request:
  // the MMO allows few memory reads per day (about one a minute on average) and fewer writes. Writes act in the player's next tick and are confirmed
  // first, showing exactly what will be written.
  type Section = 'memory' | 'segments';
  type Hit = { path: string; preview: string };
  const MAX_CHILDREN = 300;
  const MAX_HITS = 200;

  // Profile and shard from the sidebar. Each MMO shard has its own Memory and segments: with all shards picked,
  // the start shard's are shown. What was loaded is kept per profile and shard.
  const profile = $derived(current()?.login ? scope.profile : '');
  const shard = $derived(target());
  const key = $derived(profile ? `${profile}@${shard ?? ''}` : '');
  const where = $derived(shard ? `${profile} · ${shard}` : profile);
  let section = $state<Section>('memory');

  // ---- memory ----
  let base = $state('');
  let loadedBase = $state('');
  let data = $state<unknown>(undefined);
  let loading = $state(false);
  let error = $state('');
  let open = $state<Set<string>>(new Set());
  let more = $state<Record<string, number>>({});
  let query = $state('');
  let selected = $state<string | null>(null);
  let editText = $state('');
  let editError = $state('');
  // `changed`: the value on the server now, if it differs from what was loaded (read again just before asking).
  // `create`: a new key, not one picked in the tree (`changed` then means it exists by now).
  let confirm = $state<{ kind: 'save' | 'delete'; path: string; value?: unknown; changed?: { now: unknown }; create?: boolean } | null>(null);
  // The API path of a key being created (it is not in the loaded tree), and the name typed for a new child key.
  let newPath = $state<string | null>(null);
  let newKey = $state('');
  let checking = $state(false);
  let notice = $state<{ text: string; error: boolean } | null>(null);

  const join = (parent: string, key: string) => (parent ? `${parent}.${key}` : key);
  const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object';
  const short = (v: unknown) => {
    if (Array.isArray(v)) return `[${v.length}]`;
    if (isObj(v)) return `{${Object.keys(v).length}}`;
    const t = JSON.stringify(v);
    return t === undefined ? 'undefined' : t.length > 80 ? `${t.slice(0, 80)}…` : t;
  };
  /** The value at a path relative to the loaded part. */
  function at(rel: string): unknown {
    if (!rel) return data;
    let v: unknown = data;
    for (const k of rel.split('\u0000')) v = isObj(v) ? (v as Record<string, unknown>)[k] : undefined;
    return v;
  }
  // Inside the tree, keys are joined with \0 (keys may contain dots); the API path joins them with dots.
  const relKey = (parent: string, key: string) => (parent ? `${parent}\u0000${key}` : key);
  const apiPath = (rel: string) => join(loadedBase, rel.split('\u0000').filter(Boolean).join('.'));
  const writable = (rel: string) => !!apiPath(rel) && rel.split('\u0000').filter(Boolean).every((k) => !k.includes('.'));

  const asked = latest();
  async function load() {
    if (!profile) return;
    const mine = asked.next();
    const of = key;
    loading = true;
    error = '';
    notice = null;
    try {
      const path = base.trim();
      const got = await ipc.memoryGet(profile, path, shard);
      const first = new Set(['']);
      // Kept for its profile also when another one shows by now: the MMO allows few reads.
      if (mine() || of !== key) loadedFor.set(of, { base: path, data: got, open: first });
      if (!mine()) return;
      data = got;
      loadedBase = path;
      open = first;
      more = {};
      selected = null;
      newPath = null;
      confirm = null;
    } catch (e) {
      if (mine()) error = String(e);
    } finally {
      if (mine()) loading = false;
    }
  }

  function toggle(rel: string) {
    const s = new Set(open);
    if (s.has(rel)) s.delete(rel);
    else s.add(rel);
    open = s;
    const l = loadedFor.get(key);
    if (l) l.open = s;
  }

  // A profile shown for the first time is read at once; one read before is shown as it was (load again for news).
  // Only `profile` is a dependency: the rest runs untracked (load() reads the path field, which must not re-trigger).
  $effect(() => {
    const k = key;
    if (!k) return;
    untrack(() => showProfile(k));
  });
  function showProfile(k: string) {
    lastProfile = k;
    // Nothing begun on the profile before goes on here: a write confirmed now goes to this one.
    asked.drop();
    checked.drop();
    segAsked.drop();
    loading = checking = segLoading = false;
    confirm = null;
    selected = null;
    newPath = null;
    notice = null;
    error = '';
    segText = null;
    segEdit = '';
    segMsg = null;
    segConfirm = false;
    const l = loadedFor.get(k);
    if (l) {
      base = l.base;
      loadedBase = l.base;
      data = l.data;
      open = l.open;
    } else {
      data = undefined;
      base = takeJump() ?? '';
      load();
    }
  }

  /** A path the room view asked to show here, if it is for what this tab shows; taken once. */
  function takeJump(): string | null {
    const j = scope.jump;
    if (!j || j.profile !== profile || (j.shard ?? null) !== (shard ?? null)) return null;
    scope.jump = null;
    return j.path;
  }
  // A jump while this profile's memory is already shown: read the path (a first show takes it in showProfile).
  $effect(() => {
    if (!scope.jump || !key) return;
    untrack(() => {
      if (lastProfile !== key || !loadedFor.has(key)) return;
      const path = takeJump();
      if (path == null) return;
      section = 'memory';
      base = path;
      load();
    });
  });

  function select(rel: string) {
    selected = rel;
    newPath = null;
    newKey = '';
    notice = null;
    editText = JSON.stringify(at(rel), null, 2) ?? '';
    editError = '';
    confirm = null;
  }

  // Search over keys and simple values of the loaded part.
  const hits = $derived.by((): Hit[] => {
    const q = query.trim().toLowerCase();
    if (!q || data === undefined) return [];
    const out: Hit[] = [];
    const walk = (v: unknown, rel: string, key: string) => {
      if (out.length >= MAX_HITS) return;
      const simple = !isObj(v);
      if (key.toLowerCase().includes(q) || (simple && String(v).toLowerCase().includes(q))) out.push({ path: rel, preview: short(v) });
      if (isObj(v)) for (const [k, c] of Object.entries(v)) walk(c, relKey(rel, k), k);
    };
    if (isObj(data)) for (const [k, c] of Object.entries(data)) walk(c, k, k);
    return out;
  });

  function reveal(rel: string) {
    const parts = rel.split('\u0000');
    const s = new Set(open);
    for (let i = 0; i <= parts.length; i++) s.add(parts.slice(0, i).join('\u0000'));
    open = s;
    select(rel);
  }

  /** JSON with sorted keys, so the same data compares equal whatever order the server sends it in. */
  function stable(v: unknown): string {
    if (Array.isArray(v)) return `[${v.map(stable).join(',')}]`;
    if (isObj(v)) return `{${Object.keys(v).sort().map((k) => `${JSON.stringify(k)}:${stable((v as Record<string, unknown>)[k])}`).join(',')}}`;
    return JSON.stringify(v) ?? 'undefined';
  }

  // Before writing or deleting, read the path again: if the bot changed it since it was loaded, the confirmation
  // says so and shows the value now, so an old copy does not overwrite newer data unnoticed.
  const checked = latest();
  async function ask(kind: 'save' | 'delete', value?: unknown) {
    if (selected === null) return;
    const mine = checked.next();
    const rel = selected;
    const path = apiPath(rel);
    checking = true;
    notice = null;
    try {
      const now = await ipc.memoryGet(profile, path, shard);
      if (!mine()) return;
      const changed = stable(now) !== stable(at(rel)) ? { now } : undefined;
      confirm = { kind, path, value, changed };
    } catch (e) {
      if (mine()) notice = { text: `Could not check the current value: ${e}`, error: true };
    } finally {
      if (mine()) checking = false;
    }
  }

  function askSave() {
    if (selected === null) return;
    try {
      const value = JSON.parse(editText);
      editError = '';
      ask('save', value);
    } catch (e) {
      editError = `Not valid JSON: ${(e as Error).message}`;
    }
  }

  /** Starts a new key at `path` (an API path): the editor is empty, the tree stays as it is. */
  function startNew(path: string) {
    selected = null;
    newPath = path;
    editText = '';
    editError = '';
    confirm = null;
    notice = null;
  }

  /** A new key inside the selected object (or at the top of what is loaded). */
  function addChild() {
    const name = newKey.trim();
    if (!name || name.includes('.')) {
      editError = name ? 'A key name cannot have a dot: the API reads dots as levels.' : 'Type a key name.';
      return;
    }
    const parent = selected === null ? loadedBase : apiPath(selected);
    if (isObj(at(selected ?? '')) && name in (at(selected ?? '') as Record<string, unknown>)) {
      editError = `${name} exists already; click it in the tree to edit it.`;
      return;
    }
    startNew(parent ? `${parent}.${name}` : name);
  }

  // Before creating, read the path: if it exists by now (the bot wrote it), the confirmation says so.
  async function askCreate() {
    if (newPath === null) return;
    let value: unknown;
    try {
      value = JSON.parse(editText);
    } catch (e) {
      editError = `Not valid JSON: ${(e as Error).message}`;
      return;
    }
    editError = '';
    const mine = checked.next();
    checking = true;
    try {
      const now = await ipc.memoryGet(profile, newPath, shard);
      if (!mine()) return;
      confirm = { kind: 'save', path: newPath, value, create: true, changed: now === null || now === undefined ? undefined : { now } };
    } catch (e) {
      if (mine()) notice = { text: `Could not check the current value: ${e}`, error: true };
    } finally {
      if (mine()) checking = false;
    }
  }

  /** Takes the server's current value into the editor (and into the loaded tree). */
  function useCurrent() {
    if (!confirm?.changed || selected === null) return;
    const now = confirm.changed.now;
    const parts = selected.split('\u0000').filter(Boolean);
    if (!parts.length) data = now;
    else {
      let parent: unknown = data;
      for (const k of parts.slice(0, -1)) parent = isObj(parent) ? (parent as Record<string, unknown>)[k] : undefined;
      if (isObj(parent)) (parent as Record<string, unknown>)[parts[parts.length - 1]] = now;
      data = data;
    }
    editText = JSON.stringify(now, null, 2) ?? '';
    confirm = null;
    notice = { text: 'Took the current value from the server; edit it and save again.', error: false };
  }

  async function doConfirm() {
    if (!confirm) return;
    const c = confirm;
    confirm = null;
    const of = key;
    try {
      await ipc.memorySet(profile, c.path, c.kind === 'save' ? (c.value as Value) : null, shard);
      if (of !== key) return;
      notice = { text: `${c.create ? 'Created' : c.kind === 'save' ? 'Written' : 'Deleted'}: ${c.path}. The game applies it in your bot's next tick; load again to see it.`, error: false };
      if (c.create) newPath = null;
    } catch (e) {
      if (of === key) notice = { text: String(e), error: true };
    }
  }

  // ---- segments ----
  let segment = $state(0);
  let segText = $state<string | null>(null);
  let segEdit = $state('');
  let segLoading = $state(false);
  let segMsg = $state<{ text: string; error: boolean } | null>(null);
  let segConfirm = $state(false);
  const segBytes = $derived(new TextEncoder().encode(segEdit).length);

  const segAsked = latest();
  async function loadSegment() {
    const mine = segAsked.next();
    segLoading = true;
    segMsg = null;
    segConfirm = false;
    try {
      const got = (await ipc.segmentGet(profile, segment, shard)) ?? '';
      if (!mine()) return;
      segText = got;
      try {
        segEdit = JSON.stringify(JSON.parse(segText), null, 2);
      } catch {
        segEdit = segText;
      }
    } catch (e) {
      if (mine()) segMsg = { text: String(e), error: true };
    } finally {
      if (mine()) segLoading = false;
    }
  }

  async function saveSegment() {
    segConfirm = false;
    // JSON is written compact again, as bots usually parse it; other text as it is.
    let out = segEdit;
    try {
      out = JSON.stringify(JSON.parse(segEdit));
    } catch {}
    const mine = segAsked.next();
    try {
      await ipc.segmentSet(profile, segment, out, shard);
      if (!mine()) return;
      segText = out;
      segMsg = { text: `Segment ${segment} written.`, error: false };
    } catch (e) {
      if (mine()) segMsg = { text: String(e), error: true };
    }
  }
</script>

<div class="memory">
  <div class="head">
    <h2>Memory</h2>
    {#if shard}<span class="shard" title="Each shard has its own Memory and segments"><i class="sdot" style:background={colorOf(shard)}></i>{shard}{scope.shard || !multi() ? '' : ' (start shard; pick another in the sidebar)'}</span>{/if}
    <div class="sections" role="tablist">
      <button role="tab" aria-selected={section === 'memory'} class:active={section === 'memory'} onclick={() => (section = 'memory')}>Memory</button>
      <button role="tab" aria-selected={section === 'segments'} class:active={section === 'segments'} onclick={() => (section = 'segments')}>Segments</button>
    </div>
  </div>
  {#if !profile}<p class="muted">Memory needs a profile with a login (pick one in the sidebar; Settings → Profiles).</p>{/if}

  {#if section === 'memory' && profile}
    <div class="row">
      <input class="path" bind:value={base} placeholder="Path, e.g. creeps or rooms.W1N1 (empty: all of Memory)" aria-label="Memory path"
        onkeydown={(e) => e.key === 'Enter' && load()} />
      <button class="primary" onclick={load} disabled={loading || !profile}>{loading ? 'Loading…' : 'Load'}</button>
    </div>
    <p class="small muted">Read once when you open a profile here, after that only with Load: the MMO allows few memory reads per day. Load a smaller path to keep it quick.</p>
    {#if error}<p class="fail small">{error}</p>{/if}

    {#if data !== undefined}
      <div class="panes">
        <div class="tree-pane">
          <input type="search" bind:value={query} placeholder="Search keys and values" aria-label="Search memory" />
          {#if query.trim()}
            <ul class="hits">
              {#each hits as h (h.path)}
                <li><button class="link" onclick={() => reveal(h.path)}>{h.path.replaceAll('\u0000', '.')}</button> <span class="muted">{h.preview}</span></li>
              {:else}<li class="muted">No match.</li>{/each}
              {#if hits.length === MAX_HITS}<li class="muted">First {MAX_HITS} shown.</li>{/if}
            </ul>
          {/if}
          <div class="tree">
            {#if isObj(data)}
              {@render node('', loadedBase || 'Memory', data)}
            {:else if data === null && loadedBase}
              <p><span class="mono">{loadedBase}</span> <span class="muted">is not set.</span></p>
              <button onclick={() => startNew(loadedBase)}>Create it…</button>
            {:else}
              <p class="mono">{loadedBase || 'Memory'} = {short(data)}</p>
            {/if}
          </div>
        </div>

        <div class="edit-pane">
          {#if newPath !== null}
            <h3 class="mono">{newPath} <span class="muted small">new</span></h3>
            <textarea bind:value={editText} spellcheck="false" aria-label="Value as JSON" placeholder={'The value as JSON, e.g. 5, "text", [1, 2] or {"role": "scout"}'}></textarea>
            {#if editError}<p class="fail small">{editError}</p>{/if}
            <p class="small muted">Missing levels on the way are created too; nothing that exists is changed.</p>
            <div class="row">
              <button class="primary" onclick={askCreate} disabled={checking || !editText.trim()}>{checking ? 'Checking…' : 'Create…'}</button>
              <button onclick={() => { newPath = null; editError = ''; confirm = null; }}>Cancel</button>
            </div>
          {:else if selected !== null}
            <h3 class="mono">{apiPath(selected) || 'Memory'}</h3>
            <textarea bind:value={editText} spellcheck="false" aria-label="Value as JSON"></textarea>
            {#if editError}<p class="fail small">{editError}</p>{/if}
            {#if writable(selected)}
              <div class="row">
                <button class="primary" onclick={askSave} disabled={checking}>{checking ? 'Checking…' : 'Save…'}</button>
                <button class="danger" onclick={() => ask('delete')} disabled={checking}>Delete…</button>
                <button onclick={() => select(selected!)}>Revert</button>
              </div>
            {:else}
              <p class="small muted">{apiPath(selected) ? 'A key with a dot in its name cannot be written through the API.' : 'All of Memory cannot be replaced from here; pick a key.'}</p>
            {/if}
            {#if !Array.isArray(at(selected)) && isObj(at(selected)) && (writable(selected) || !apiPath(selected))}
              <div class="row newkey">
                <input bind:value={newKey} placeholder="New key in here" aria-label="Name of a new key" onkeydown={(e) => e.key === 'Enter' && addChild()} />
                <button onclick={addChild}>Add key…</button>
              </div>
            {/if}
          {:else}
            <p class="muted small">Click a key to see and edit its value, or to add a key in it.</p>
          {/if}
          {#if confirm}
            <div class="confirm">
              <p class="small">
                {confirm.create ? 'Create' : confirm.kind === 'save' ? 'Write' : 'Delete'} <b class="mono">Memory.{confirm.path}</b> on <b>{where}</b>? It acts on your
                running bot in its next tick and cannot be undone from here.
              </p>
              {#if confirm.kind === 'save'}<pre class="preview">{short(confirm.value)}</pre>{/if}
              {#if confirm.changed && confirm.create}
                <div class="changed">
                  <p class="small"><b>It exists by now.</b> Your bot wrote this path meanwhile; creating replaces what it has now:</p>
                  <pre class="preview">{short(confirm.changed.now)}</pre>
                </div>
              {:else if confirm.create}
                <p class="small ok">Not set yet.</p>
              {:else if confirm.changed}
                <div class="changed">
                  <p class="small"><b>Changed since you loaded it.</b> Your bot wrote to this path meanwhile; {confirm.kind === 'save' ? 'writing' : 'deleting'}
                    now replaces what it has now:</p>
                  <pre class="preview">{short(confirm.changed.now)}</pre>
                  <button onclick={useCurrent}>Use the current value instead</button>
                </div>
              {:else}
                <p class="small ok">Unchanged since you loaded it.</p>
              {/if}
              <div class="row">
                <button class={confirm.kind === 'save' ? 'primary' : 'danger'} onclick={doConfirm}>{confirm.create ? 'Create' : confirm.kind === 'save' ? 'Write' : 'Delete'}</button>
                <button onclick={() => (confirm = null)}>Cancel</button>
              </div>
            </div>
          {/if}

          {#if notice}<p class="small {notice.error ? 'fail' : 'ok'}">{notice.text}</p>{/if}
        </div>
      </div>
    {/if}
  {/if}

  {#if section === 'segments' && profile}
    <div class="row">
      <label>Segment <input type="number" min="0" max="99" bind:value={segment} class="num" /></label>
      <button class="primary" onclick={loadSegment} disabled={segLoading || !profile}>{segLoading ? 'Loading…' : 'Load'}</button>
      {#if segText !== null}<span class="small muted">{segBytes.toLocaleString()} of 102,400 bytes</span>{/if}
    </div>
    {#if segText !== null}
      <textarea class="segment" bind:value={segEdit} spellcheck="false" aria-label="Segment content"></textarea>
      <div class="row">
        <button class="primary" onclick={() => (segConfirm = true)} disabled={segBytes > 102400}>Save…</button>
        <button onclick={loadSegment}>Reload</button>
      </div>
      {#if segConfirm}
        <div class="confirm">
          <p class="small">Overwrite segment <b>{segment}</b> on <b>{where}</b>? Your bot reads it as it is; this cannot be undone from here.</p>
          <div class="row"><button class="primary" onclick={saveSegment}>Overwrite</button><button onclick={() => (segConfirm = false)}>Cancel</button></div>
        </div>
      {/if}
    {/if}
    {#if segMsg}<p class="small {segMsg.error ? 'fail' : 'ok'}">{segMsg.text}</p>{/if}
  {/if}
</div>

{#snippet node(rel: string, label: string, value: unknown)}
  {@const container = isObj(value)}
  {@const isOpen = open.has(rel)}
  <div class="node">
    <div class="line" class:sel={selected === rel}>
      {#if container}
        <button class="twist" onclick={() => toggle(rel)} aria-label={isOpen ? 'Collapse' : 'Expand'}>{isOpen ? '▾' : '▸'}</button>
      {:else}<span class="twist"></span>{/if}
      <button class="key" onclick={() => select(rel)}>{label}</button>
      <span class="val" class:muted={container}>{short(value)}</span>
    </div>
    {#if container && isOpen}
      {@const entries = Object.entries(value as Record<string, unknown>)}
      {@const shown = more[rel] ?? MAX_CHILDREN}
      <div class="children">
        {#each entries.slice(0, shown) as [k, v] (k)}
          {@render node(relKey(rel, k), k, v)}
        {/each}
        {#if entries.length > shown}
          <button class="link small" onclick={() => (more = { ...more, [rel]: shown + MAX_CHILDREN })}>{entries.length - shown} more…</button>
        {/if}
      </div>
    {/if}
  </div>
{/snippet}

<style>
  h2 { font-size: 18px; margin: 0; }
  .shard { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; }
  .sdot { width: 9px; height: 9px; border-radius: 50%; display: inline-block; }
  .memory { display: flex; flex-direction: column; gap: 10px; height: 100%; min-height: 0; }
  .head { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  .sections { display: flex; gap: 4px; }
  .sections button { background: none; border: 1px solid var(--line); padding: 3px 10px; }
  .sections button.active { border-color: var(--accent); background: var(--panel-2); color: var(--accent); }
  .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .path { flex: 1; min-width: 260px; font-family: var(--mono); }
  .num { width: 70px; }
  .small { font-size: 12.5px; margin: 0; }
  .mono { font-family: var(--mono); }
  .panes { display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 2fr); gap: 12px; flex: 1; min-height: 300px; }
  .tree-pane, .edit-pane { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; overflow: auto; min-height: 0; display: flex; flex-direction: column; gap: 8px; }
  .tree { font: 12.5px/1.5 var(--mono); }
  .node .children { padding-left: 16px; border-left: 1px solid var(--line); margin-left: 6px; }
  .line { display: flex; gap: 6px; align-items: baseline; white-space: nowrap; }
  .line.sel .key { color: var(--accent); }
  .twist { width: 14px; display: inline-block; background: none; border: none; padding: 0; color: var(--muted); cursor: pointer; }
  .key { background: none; border: none; padding: 0; color: var(--text); cursor: pointer; font: inherit; }
  .key:hover { text-decoration: underline; }
  .val { overflow: hidden; text-overflow: ellipsis; color: #9ccc65; }
  .hits { list-style: none; margin: 0; padding: 0; font: 12px var(--mono); max-height: 180px; overflow: auto; border-bottom: 1px solid var(--line); }
  .hits li { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; font: inherit; }
  h3 { font-size: 13px; margin: 0; word-break: break-all; }
  textarea { flex: 1; min-height: 180px; font: 12.5px/1.45 var(--mono); resize: vertical; }
  textarea.segment { min-height: 320px; }
  .newkey { margin-top: 10px; }
  .newkey input { flex: 1; min-width: 140px; font-family: var(--mono); }
  .confirm { padding: 8px 10px; border: 1px solid var(--warn); border-radius: 6px; display: grid; gap: 6px; }
  .changed { border-left: 3px solid var(--warn); padding-left: 8px; display: grid; gap: 4px; justify-items: start; }
  .preview { font: 12px var(--mono); background: var(--panel-2); padding: 4px 6px; border-radius: 4px; margin: 0; white-space: pre-wrap; word-break: break-all; }
  @media (max-width: 860px) { .panes { grid-template-columns: 1fr; } }
</style>
