<script lang="ts">
  import { commands as ipc } from './bindings';
  import { tick, untrack } from 'svelte';
  import { latest } from './latest';
  import { scope, current, colorOf } from './scope.svelte';

  // The account's global power level (GPL) and its power creeps, to look at: creating, upgrading, renaming and
  // deleting stay with the game. Read when the tab opens and with Refresh.
  type Power = { id: number; name: string; level: number };
  type Creep = {
    id: string; name: string; class: string; level: number; powers: Power[]; shard: string | null; room: string | null;
    age_time: number | null; hits: number | null; hits_max: number | null; spawn_cooldown: number | null; delete_time: number | null;
  };
  type View = { power: number; level: number; progress: number; used: number; creeps: Creep[]; game_times: Record<string, number> };

  let { onshow }: { onshow?: (profile: string, room: string, shard: string | null) => void } = $props();
  const profile = $derived(current()?.login ? scope.profile : '');
  let view = $state<View | null>(null);
  let loading = $state(false);
  let error = $state('');
  let at = $state<Date | null>(null);

  const asked = latest();
  async function load() {
    if (!profile || loading) return;
    const name = profile;
    const mine = asked.next();
    loading = true;
    error = '';
    try {
      const got = await ipc.powerGet(name);
      if (!mine()) return;
      view = got;
      at = new Date();
    } catch (e) {
      if (mine()) error = String(e);
    } finally {
      if (mine()) loading = false;
    }
  }
  $effect(() => {
    profile;
    untrack(() => {
      // Another profile: its own is read at once, without waiting for the answer of the one before.
      asked.drop();
      loading = false;
      view = null;
      picked = '';
      load();
    });
  });

  // One to show, clicked in the room view: marked and scrolled to once the list is there.
  let picked = $state('');
  $effect(() => {
    const name = scope.powerCreep;
    if (!name || !view) return;
    untrack(async () => {
      scope.powerCreep = null;
      picked = name;
      await tick();
      grid?.querySelector('.picked')?.scrollIntoView({ block: 'nearest' });
    });
  });
  let grid = $state<HTMLDivElement>();

  // With one shard picked in the sidebar, power creeps on other shards are dimmed (not spawned ones are everywhere).
  const shown = $derived((view?.creeps ?? []).map((c) => ({ c, dim: !!scope.shard && !!c.shard && c.shard !== scope.shard })));
  const free = $derived(view ? view.level - view.used : 0);
  const n = (v: number) => Math.round(v).toLocaleString();
  const nextAt = (level: number) => 1000 * (level + 1) ** 2;

  /** "in 3 h 20 min" for a time in unix milliseconds, or null when it is past. */
  function until(ms: number | null): string | null {
    if (!ms) return null;
    const s = Math.round((ms - Date.now()) / 1000);
    if (s <= 0) return null;
    const d = Math.floor(s / 86400);
    const h = Math.floor((s % 86400) / 3600);
    const m = Math.floor((s % 3600) / 60);
    return d ? `${d} d ${h} h` : h ? `${h} h ${m} min` : `${Math.max(1, m)} min`;
  }
  const ttl = (c: Creep) => (c.shard && c.age_time && view?.game_times[c.shard] ? c.age_time - view.game_times[c.shard] : null);
  const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
</script>

<div class="power">
  <div class="head">
    <h2>Power creeps</h2>
    <span class="muted small">{scope.profile}</span>
    <button onclick={load} disabled={loading || !profile}>{loading ? 'Loading…' : 'Refresh'}</button>
    {#if at}<span class="muted small">updated {at.toLocaleTimeString()}</span>{/if}
  </div>
  <p class="small muted">To look at: creating, upgrading, renaming and deleting power creeps stay with the game.</p>
  {#if !profile}<p class="muted">Power creeps need a profile with a login (pick one in the sidebar; Settings → Profiles).</p>{/if}
  {#if error}<p class="fail small">{error}</p>{/if}

  {#if view}
    <section class="gpl">
      <div class="big">
        <span class="label">Global power level</span>
        <span class="value">{view.level}</span>
      </div>
      <div class="progress">
        <div class="bar" title="{Math.round(view.progress * 100)} % to level {view.level + 1}"><div style="width: {view.progress * 100}%"></div></div>
        <span class="muted small">{n(view.power)} of {n(nextAt(view.level))} power for level {view.level + 1}</span>
      </div>
      <dl>
        <dt>Levels used</dt><dd>{view.used}</dd>
        <dt>Free</dt><dd class:ok={free > 0}>{free}</dd>
      </dl>
      <p class="small muted hint">A new power creep takes one level, each of its levels one more.</p>
    </section>

    {#if !view.creeps.length}
      <p class="muted">No power creeps yet{view.level ? `; with ${free} free level${free === 1 ? '' : 's'} you can create one in the game.` : '. They need a global power level of 1, which comes from processing power.'}</p>
    {/if}
    {#if picked && !view.creeps.some((c) => c.name === picked)}<p class="warn small">{picked} is not among the power creeps the server lists.</p>{/if}
    <div class="grid" bind:this={grid}>
      {#each shown as { c, dim } (c.id)}
        {@const left = ttl(c)}
        {@const cool = until(c.spawn_cooldown)}
        {@const del = until(c.delete_time)}
        <section class="creep" class:dim class:picked={c.name === picked} class:deleting={!!del}>
          <div class="top">
            <span class="name">{c.name}</span>
            <span class="muted small">{cap(c.class)} · level {c.level}</span>
          </div>
          {#if c.shard}
            <p class="where">
              <i class="sdot" style:background={colorOf(c.shard)}></i>{c.shard}
              {#if c.room}
                · {#if onshow}<button class="link mono" onclick={() => onshow(profile, c.room!, c.shard)} title="Show {c.room} in the room view">{c.room}</button>{:else}<span class="mono">{c.room}</span>{/if}
              {/if}
              {#if left != null}<span class="muted"> · {n(left)} ticks to live</span>{/if}
            </p>
            {#if c.hits != null && c.hits_max}
              <div class="bar hits" title="Hits {n(c.hits)} / {n(c.hits_max)}"><div style="width: {(c.hits / c.hits_max) * 100}%"></div></div>
            {/if}
          {:else}
            <p class="where muted">Not spawned{cool ? ` · can spawn again in ${cool}` : ''}</p>
          {/if}
          {#if del}<p class="warn small">Deleted in {del}</p>{/if}
          {#if c.powers.length}
            <ul class="powers">
              {#each c.powers as p (p.id)}
                <li><span>{p.name}</span><span class="lv" title="Level {p.level} of 5">{#each [1, 2, 3, 4, 5] as i (i)}<i class:on={i <= p.level}></i>{/each}</span></li>
              {/each}
            </ul>
          {:else}
            <p class="small muted">No powers learned yet.</p>
          {/if}
        </section>
      {/each}
    </div>
  {/if}
</div>

<style>
  .power { display: flex; flex-direction: column; gap: 10px; }
  .head { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  h2 { font-size: 18px; margin: 0; }
  .small { font-size: 12.5px; }
  p { margin: 0; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  .gpl { display: grid; grid-template-columns: auto 1fr auto; gap: 6px 24px; align-items: center; max-width: 900px; }
  .big { display: flex; flex-direction: column; }
  .label { font-size: 11px; letter-spacing: 0.08em; text-transform: uppercase; color: var(--muted); }
  .value { font: 700 30px var(--mono); color: var(--accent); line-height: 1.1; }
  .progress { display: flex; flex-direction: column; gap: 4px; }
  .hint { grid-column: 1 / -1; }
  .bar { height: 5px; background: var(--panel-2); border-radius: 3px; overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); }
  .bar.hits div { background: var(--ok); }
  dl { display: grid; grid-template-columns: auto auto; gap: 1px 12px; margin: 0; font-size: 13px; }
  dt { color: var(--muted); }
  dd { margin: 0; font-family: var(--mono); text-align: right; }
  .ok { color: var(--ok); }
  .warn { color: var(--warn); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); gap: 10px; }
  .creep { display: flex; flex-direction: column; gap: 6px; }
  .creep.dim { opacity: 0.5; }
  .creep.picked { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); opacity: 1; }
  .creep.deleting { border-color: var(--warn); }
  .top { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; }
  .name { font: 600 16px var(--mono); color: var(--accent); overflow-wrap: anywhere; }
  .where { font-size: 13px; display: flex; align-items: center; gap: 4px; flex-wrap: wrap; }
  .sdot { width: 9px; height: 9px; border-radius: 50%; display: inline-block; margin-right: 2px; }
  .mono { font-family: var(--mono); }
  .where .link { background: none; border: none; padding: 0; color: var(--accent); text-decoration: underline; cursor: pointer; font-size: 13px; }
  .powers { list-style: none; margin: 0; padding: 0; display: grid; gap: 3px; font-size: 13px; }
  .powers li { display: flex; justify-content: space-between; gap: 8px; }
  .lv { display: inline-flex; gap: 3px; align-items: center; }
  .lv i { width: 8px; height: 8px; border-radius: 2px; background: var(--panel-2); border: 1px solid var(--line); }
  .lv i.on { background: var(--accent); border-color: var(--accent); }
  @media (max-width: 640px) { .gpl { grid-template-columns: 1fr; } }
</style>
