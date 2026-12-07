<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { scope } from './scope.svelte';
  import type { ProfileView } from './api';

  // The voice rules of a profile, edited here instead of in TOML: which events are spoken, what is said, how often,
  // and the voice itself. Saved for this profile alone (rules/<profile>.toml) or for all profiles (rules.toml);
  // voice that runs uses them at once. A file written by hand is kept once as .toml.bak.
  type Rule = {
    name: string; event?: string | null; pattern?: string | null; say: string; say_many?: string | null;
    priority: number; merge: number; cooldown: number; urgent: boolean;
  };
  type VoiceConfig = { backend: string; voice?: string | null; rate?: number | null };
  type RuleFile = { quiet_hours?: string | null; voice: VoiceConfig; rule: Rule[] };
  type Editable = { file: RuleFile; scope: 'profile' | 'all' | 'default'; path: string | null };
  type Hit = { line: string; groups: [string, string][] };

  let { profiles }: { profiles: ProfileView[] } = $props();

  const BACKENDS = ['auto', 'piper', 'speech-dispatcher', 'espeak', 'say', 'windows', 'none'];
  const EVENTS = [
    ['attack', 'an attack in one of your rooms'], ['nuke', 'a nuke launched at you'], ['rcl', 'a room reached a new level'],
    ['room-lost', 'a room lost'], ['room-gained', 'a new room'], ['server-down', 'the server is not reachable'],
    ['server-up', 'the server is back'], ['error', 'an error in the console'], ['log', 'any console line'],
    ['say', 'your bot: @stillsuit say'], ['focus', 'your bot: @stillsuit focus'],
  ];

  let profile = $state(untrack(() => scope.profile || profiles[0]?.name || ''));
  let ed = $state<Editable | null>(null);
  let file = $state<RuleFile | null>(null);
  let saved = $state('');
  let all = $state(false);
  let open = $state<number | null>(null);
  let quiet = $state(false);
  let quietFrom = $state('23:00');
  let quietTo = $state('07:00');
  let msg = $state<{ text: string; error: boolean } | null>(null);
  let busy = $state(false);
  let tryMsg = $state<Record<number, string>>({});
  let pat = $state<{ i: number; sample: string; recent: number; hits: Hit[] | null; error: string } | null>(null);

  const snapshot = () => JSON.stringify([file, quiet, quietFrom, quietTo]);
  const dirty = $derived(!!file && snapshot() !== saved);

  function take(f: RuleFile) {
    for (const r of f.rule) {
      r.event ??= null;
      r.pattern ??= null;
      r.say_many ??= null;
    }
    f.voice.voice ??= null;
    f.voice.rate ??= null;
    file = f;
    const q = /^(\d\d:\d\d)-(\d\d:\d\d)$/.exec(f.quiet_hours ?? '');
    quiet = !!q;
    if (q) [quietFrom, quietTo] = [q[1], q[2]];
    open = null;
    pat = null;
    tryMsg = {};
  }

  // Downloaded Piper voices, for the voice field when speech is "piper" (kept current by the Piper section).
  let piperVoices = $state<{ id: string; name: string; quality: string; language: string }[]>([]);
  const onPiper = (e: Event) => (piperVoices = ((e as CustomEvent).detail?.voices ?? []).filter((v: { installed: boolean }) => v.installed));
  window.addEventListener('piper-changed', onPiper);
  onDestroy(() => window.removeEventListener('piper-changed', onPiper));

  async function load() {
    if (!profile) return;
    msg = null;
    try {
      ed = await invoke<Editable>('rules_get', { name: profile });
      take(ed.file);
      all = ed.scope === 'all';
      saved = snapshot();
    } catch (e) {
      ed = null;
      file = null;
      msg = { text: String(e), error: true };
    }
  }
  $effect(() => {
    void profile;
    load();
  });

  async function defaults() {
    take(await invoke<RuleFile>('rules_defaults'));
    msg = { text: 'The built-in rules are loaded; save to use them.', error: false };
  }

  /** The file as the server side takes it: empty fields left out. */
  function out(): RuleFile {
    const f = $state.snapshot(file!) as RuleFile;
    const blank = (v: string | null | undefined) => (v && v.trim() ? v : null);
    f.quiet_hours = quiet ? `${quietFrom}-${quietTo}` : null;
    f.voice = { backend: f.voice.backend, voice: blank(f.voice.voice), rate: f.voice.rate === null || Number.isNaN(Number(f.voice.rate)) ? null : Number(f.voice.rate) };
    f.rule = f.rule.map((r) => ({ ...r, name: r.name.trim(), event: blank(r.event)?.trim() ?? null, pattern: blank(r.pattern), say_many: blank(r.say_many),
      priority: Number(r.priority), merge: Number(r.merge), cooldown: Number(r.cooldown) }));
    return f;
  }

  async function save() {
    if (!file) return;
    busy = true;
    msg = null;
    try {
      const forAll = all;
      const path = await invoke<string>('rules_save', { name: profile, all: forAll, file: out() });
      await load();
      msg = { text: `Saved to ${path}${forAll ? ' (all profiles without rules of their own)' : ''}. Voice that runs uses them now.`, error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      busy = false;
    }
  }

  function add() {
    if (!file) return;
    let n = file.rule.length + 1;
    while (file.rule.some((r) => r.name === `rule ${n}`)) n++;
    file.rule.push({ name: `rule ${n}`, event: 'log', pattern: 'Claimed (?P<room>[WE]\\d+[NS]\\d+)', say: 'Claimed {room}', say_many: null, priority: 5, merge: 5, cooldown: 0, urgent: false });
    open = file.rule.length - 1;
  }
  function move(i: number, d: number) {
    if (!file) return;
    const j = i + d;
    if (j < 0 || j >= file.rule.length) return;
    [file.rule[i], file.rule[j]] = [file.rule[j], file.rule[i]];
    if (open === i) open = j;
  }
  function remove(i: number) {
    if (!file) return;
    file.rule.splice(i, 1);
    open = null;
    pat = null;
  }

  async function tryRule(i: number) {
    const f = out();
    try {
      const said = await invoke<string>('rules_try', { rule: f.rule[i], line: pat?.i === i && pat.sample.trim() ? pat.sample : null, config: f.voice });
      tryMsg = { ...tryMsg, [i]: `Says: “${said}”` };
    } catch (e) {
      tryMsg = { ...tryMsg, [i]: String(e) };
    }
  }

  async function testPattern(i: number) {
    const r = file?.rule[i];
    if (!r?.pattern) return;
    const sample = pat?.i === i ? pat.sample : '';
    pat = { i, sample, recent: 0, hits: null, error: '' };
    try {
      const v = await invoke<{ recent: number; hits: Hit[] }>('rules_pattern', { name: profile, pattern: r.pattern, extra: sample ? [sample] : [] });
      pat = { i, sample, recent: v.recent, hits: v.hits, error: '' };
    } catch (e) {
      pat = { i, sample, recent: 0, hits: null, error: String(e) };
    }
  }

  const when = (r: Rule) => [r.event ? `on ${r.event}` : '', r.pattern ? `matching /${r.pattern}/` : ''].filter(Boolean).join(', ') || 'never (needs an event or a pattern)';
  const from = $derived(!ed ? '' : ed.scope === 'profile' ? `this profile's own rules (${ed.path})` : ed.scope === 'all' ? `the rules for all profiles (${ed.path})` : 'the built-in rules (no file yet)');
</script>

<div class="vr">
  <section class="top">
    <label>Profile
      <select bind:value={profile}>{#each profiles as p (p.name)}<option value={p.name}>{p.name}</option>{/each}</select>
    </label>
    <p class="small muted">Which events STILLSUIT speaks and what it says. {#if ed}Uses {from}.{/if}
      Placeholders in what is said: <code>{'{room}'}</code>, <code>{'{count}'}</code>, <code>{'{text}'}</code>, the event's fields
      (e.g. <code>{'{owner}'}</code>, <code>{'{level}'}</code>) and named groups of a pattern (<code>(?P&lt;room&gt;…)</code>).</p>
  </section>

  {#if file}
    <section>
      <h3>Voice</h3>
      <div class="row">
        <label>Speech <select bind:value={file.voice.backend}>{#each BACKENDS as b (b)}<option value={b}>{b}</option>{/each}</select></label>
        {#if file.voice.backend === 'piper'}
          <label>Voice
            <select bind:value={file.voice.voice}>
              <option value={null}>{piperVoices.length ? 'the first downloaded' : 'none downloaded yet'}</option>
              {#each piperVoices as v (v.id)}<option value={v.id}>{v.name} ({v.quality}, {v.language})</option>{/each}
              {#if file.voice.voice && !piperVoices.some((v) => v.id === file?.voice.voice)}<option value={file.voice.voice}>{file.voice.voice} (not downloaded)</option>{/if}
            </select>
          </label>
        {:else}
          <label>Voice or language <input bind:value={file.voice.voice} placeholder="e.g. en, de" /></label>
        {/if}
        <label>Speed <input type="number" bind:value={file.voice.rate} placeholder="default" class="num" /></label>
      </div>
      <div class="row">
        <label class="check"><input type="checkbox" bind:checked={quiet} /> Quiet hours</label>
        {#if quiet}
          <label>from <input type="time" bind:value={quietFrom} /></label><label>to <input type="time" bind:value={quietTo} /></label>
          <span class="small muted">only rules marked urgent speak then</span>
        {/if}
      </div>
    </section>

    <section>
      <h3>Rules <span class="muted small">{file.rule.length}</span></h3>
      <ul class="rules">
        {#each file.rule as r, i (i)}
          <li class:open={open === i}>
            <button class="sum" onclick={() => (open = open === i ? null : i)} aria-expanded={open === i}>
              <b>{r.name || 'unnamed'}</b><span class="muted">{when(r)}</span><span class="say">“{r.say}”</span>
              <span class="pri" title="Priority">{r.priority}</span>{#if r.urgent}<span class="urgent">urgent</span>{/if}
            </button>
            {#if open === i}
              <div class="edit">
                <div class="row">
                  <label>Name <input bind:value={r.name} /></label>
                  <label>On event <input bind:value={r.event} list="vr-events" placeholder="any event" /></label>
                  <label class="grow">Pattern (on the event's text, regex) <input class="mono" bind:value={r.pattern} placeholder="optional, e.g. Claimed (?P<room>[WE]\d+[NS]\d+)" /></label>
                </div>
                <div class="row">
                  <label class="grow">Say <input bind:value={r.say} /></label>
                  <label class="grow">Say when merged <input bind:value={r.say_many} placeholder={'e.g. {count} attacks in {room}'} /></label>
                </div>
                <div class="row">
                  <label>Priority (0–10) <input type="number" min="0" max="10" bind:value={r.priority} class="num" /></label>
                  <label>Merge repeats within (s) <input type="number" min="0" bind:value={r.merge} class="num" /></label>
                  <label>Then quiet for (s) <input type="number" min="0" bind:value={r.cooldown} class="num" /></label>
                  <label class="check"><input type="checkbox" bind:checked={r.urgent} /> Urgent (speaks in quiet hours)</label>
                </div>
                <div class="row">
                  <button onclick={() => tryRule(i)}>Try it</button>
                  {#if r.pattern}<button onclick={() => testPattern(i)}>Test the pattern</button>{/if}
                  <span class="spacer"></span>
                  <button onclick={() => move(i, -1)} disabled={i === 0} title="Move up">↑</button>
                  <button onclick={() => move(i, 1)} disabled={i === file.rule.length - 1} title="Move down">↓</button>
                  <button onclick={() => remove(i)} title="Remove this rule">Remove</button>
                </div>
                {#if tryMsg[i]}<p class="small">{tryMsg[i]}</p>{/if}
                {#if pat?.i === i}
                  <div class="pat">
                    <label>A line to test (optional) <input class="mono" bind:value={pat.sample} placeholder="paste a console line" onkeydown={(e) => e.key === 'Enter' && testPattern(i)} /></label>
                    {#if pat.error}<p class="fail small">{pat.error}</p>
                    {:else if pat.hits}
                      <p class="small muted">{pat.recent ? `Tried the last ${pat.recent} lines of ${profile}'s console` : `No recent console lines (they are kept while voice runs for ${profile})`}{pat.sample ? ' and your line' : ''}: {pat.hits.length ? `${pat.hits.length} match` + (pat.hits.length === 1 ? '' : 'es') : 'no match'}.</p>
                      {#each pat.hits as h, k (k)}
                        <p class="hit mono">{h.line}{#each h.groups as [g, v] (g)} <span class="grp">{g} = {v}</span>{/each}</p>
                      {/each}
                    {/if}
                  </div>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
      <datalist id="vr-events">{#each EVENTS as [e, about] (e)}<option value={e}>{about}</option>{/each}</datalist>
      <div class="row"><button onclick={add}>Add a rule</button><button onclick={defaults}>Start from the built-in rules</button></div>
    </section>

    <div class="row sticky">
      <label class="check"><input type="radio" bind:group={all} value={false} /> For {profile} only</label>
      <label class="check"><input type="radio" bind:group={all} value={true} /> For all profiles (without rules of their own)</label>
      <button class="primary" onclick={save} disabled={busy}>{busy ? 'Saving…' : 'Save rules'}</button>
      {#if dirty}<span class="small muted">changed, not saved</span>{/if}
    </div>
  {/if}
  {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</p>{/if}
</div>

<style>
  .vr { display: flex; flex-direction: column; gap: 12px; max-width: 860px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; display: flex; flex-direction: column; gap: 8px; }
  section.top { background: none; border: none; padding: 0; }
  h3 { font-size: 13.5px; margin: 0; }
  .small { font-size: 12.5px; margin: 0; }
  .row { display: flex; gap: 10px; align-items: end; flex-wrap: wrap; }
  label { display: flex; flex-direction: column; gap: 3px; font-size: 12.5px; color: var(--muted); }
  label.check { flex-direction: row; align-items: center; gap: 6px; color: var(--text); }
  .grow { flex: 1; min-width: 220px; }
  .grow input { width: 100%; box-sizing: border-box; }
  .num { width: 80px; }
  .mono { font-family: var(--mono); }
  .rules { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .rules li { border: 1px solid var(--line); border-radius: 6px; }
  .rules li.open { border-color: var(--accent, var(--warn)); }
  .sum { display: flex; gap: 10px; align-items: baseline; width: 100%; text-align: left; background: none; border: none; padding: 6px 8px; cursor: pointer; font-size: 13px; color: inherit; }
  .sum .say { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pri { font-family: var(--mono); color: var(--muted); }
  .urgent { font-size: 11px; color: var(--warn); }
  .edit { padding: 4px 8px 8px; display: flex; flex-direction: column; gap: 8px; }
  .spacer { flex: 1; }
  .pat { display: flex; flex-direction: column; gap: 4px; }
  .pat input { width: 100%; box-sizing: border-box; }
  .hit { font-size: 12px; margin: 0; overflow-wrap: anywhere; }
  .grp { color: var(--ok); margin-left: 8px; }
  .sticky { position: sticky; bottom: 0; background: var(--bg); padding: 8px 0; align-items: center; }
</style>
