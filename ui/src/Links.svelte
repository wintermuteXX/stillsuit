<script lang="ts">
  import { commands as ipc } from './bindings';
  import { openExternal } from './api';

  type Link = { title: string; url: string; about: string; tags?: string[] };
  const LABEL: Record<string, string> = { tip: 'Tip', active: 'active', archive: 'archive' };
  type Group = { name: string; link: Link[] };
  type View = { groups: { name: string; links: Link[] }[]; user_file: string; problem: string | null };

  let view = $state<View | null>(null);
  let q = $state('');

  ipc.linksList().then((v) => (view = v)).catch(() => {});

  const shown = $derived.by((): Group[] => {
    const needle = q.trim().toLowerCase();
    return (view?.groups ?? [])
      .map((g) => ({ name: g.name, link: g.links.filter((l) => !needle || `${l.title} ${l.about} ${l.url}`.toLowerCase().includes(needle)) }))
      .filter((g) => g.link.length);
  });
</script>

<div class="links">
  <input class="search" type="search" bind:value={q} placeholder="Search links" aria-label="Search links" />
  {#if view?.problem}<p class="fail small">Your links.toml has a problem: {view.problem}</p>{/if}
  {#each shown as g (g.name)}
    <section>
      <h3>{g.name}</h3>
      <ul>
        {#each g.link as l (l.url)}
          <li>
            <button class="link" onclick={() => openExternal(l.url)} title={l.url}>{l.title}</button>
            <span class="muted small">{l.about}
              {#each l.tags ?? [] as t (t)}<span class="tag {LABEL[t] ? t : 'lang'}">{LABEL[t] ?? t}</span>{/each}
            </span>
          </li>
        {/each}
      </ul>
    </section>
  {:else}
    <p class="muted">No links match.</p>
  {/each}
  {#if view}<p class="muted small">Add your own in <code>{view.user_file}</code> (same format as the shipped list: groups with links, https only).</p>{/if}
</div>

<style>
  .links { display: flex; flex-direction: column; gap: 12px; max-width: 760px; }
  .search { max-width: 320px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  h3 { font-size: 13.5px; margin: 0 0 6px; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  li { display: grid; grid-template-columns: 240px 1fr; gap: 10px; align-items: baseline; }
  .link { background: none; border: none; padding: 0; color: var(--accent); text-align: left; cursor: pointer; text-decoration: underline; overflow-wrap: anywhere; }
  .small { font-size: 12.5px; }
  .tag { display: inline-block; font: 500 10.5px/1 var(--mono); padding: 3px 6px; border-radius: 4px; margin-left: 6px; vertical-align: 1px; white-space: nowrap; }
  .tag.tip { background: color-mix(in srgb, var(--accent) 18%, transparent); color: var(--accent); }
  .tag.active { background: color-mix(in srgb, var(--ok) 18%, transparent); color: var(--ok); }
  .tag.archive { background: var(--panel-2); color: var(--muted); }
  .tag.lang { border: 1px solid var(--line); color: var(--muted); }
  code { font-family: var(--mono); font-size: 12px; word-break: break-all; }
  @media (max-width: 640px) { li { grid-template-columns: 1fr; gap: 2px; } }
</style>
