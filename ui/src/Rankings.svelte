<script lang="ts">
  import { commands as ipc } from './bindings';
  import { tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { scope, current } from './scope.svelte';

  // The official MMO's leaderboards. World: control points put into controllers this season; Power: power processed
  // this season. Seasons are months. The list opens with your bot in the middle and loads 20 more places at a time
  // while it is scrolled; answers are kept for 5 minutes.
  type Entry = { rank: number; username: string; score: number; gcl: number | null; color: string | null };
  type Page = { count: number; entries: Entry[] };
  type Standing = { season: string; rank: number; score: number };
  type View = {
    seasons: { id: string; name: string }[]; season: string; username: string; me: Standing | null;
    history: Standing[]; offset: number; page: Page; top: Entry[];
  };
  type Mode = 'world' | 'power';

  const BOARDS: { id: Mode; label: string; unit: string; text: string }[] = [
    { id: 'world', label: 'World', unit: 'control points', text: 'Control points this season: the energy your creeps put into controllers.' },
    { id: 'power', label: 'Power', unit: 'power', text: 'Power processed this season in power spawns.' },
  ];

  const p = $derived(current());
  const mmo = $derived(p?.kind === 'mmo');
  const profile = $derived(mmo && p?.login ? scope.profile : '');
  // Badges come through the app (srv:// scheme); the demo in a plain browser has none.
  const badges = !(import.meta.env.DEV && location.search.includes('mock'));
  const BADGE = navigator.userAgent.includes('Windows') ? 'http://srv.localhost/badge/' : 'srv://localhost/badge/';
  const broken = new SvelteSet<string>();

  let mode = $state<Mode>('world');
  let season = $state<string | null>(null);
  let view = $state<View | null>(null);
  let rows = $state<Entry[]>([]);
  let loading = $state(false);
  let more = $state<'' | 'up' | 'down'>('');
  let error = $state('');
  let list = $state<HTMLDivElement>();
  // Where your row is while scrolling: in view, or above or below it (then a strip pinned to that edge).
  let meWhere = $state<'in' | 'above' | 'below'>('in');
  let loadId = 0;

  const board = $derived(BOARDS.find((b) => b.id === mode)!);
  const me = $derived(view?.me ?? null);
  const count = $derived(view?.page.count ?? 0);
  const leader = $derived(view?.top[0]?.score ?? 0);
  const seasonName = $derived(view?.seasons.find((s) => s.id === view?.season)?.name ?? view?.season ?? '');
  // Your row comes from the page the board opened with when it is no longer loaded (after a jump to the top).
  const around = (rank: number) => rows.find((r) => r.rank === rank) ?? view?.page.entries.find((r) => r.rank === rank);
  // The top list takes the room left in the sidebar: 26 px a line.
  let topH = $state(0);
  const topFits = $derived(Math.max(3, Math.min(10, Math.floor(topH / 26))));
  const prev = $derived(me && view ? [...view.history].reverse().find((h) => h.season < me.season) : undefined);
  const meRow = $derived(me ? around(me.rank) : undefined);

  async function load(fresh = false) {
    if (!profile) return;
    const id = ++loadId;
    loading = true;
    error = '';
    try {
      const v = await ipc.rankingsGet(profile, mode, season, fresh);
      if (id !== loadId) return;
      view = v;
      season = v.season;
      rows = v.page.entries;
      await tick();
      showMe('instant');
      fill();
    } catch (e) {
      if (id !== loadId) return;
      error = String(e);
      view = null;
      rows = [];
    } finally {
      if (id === loadId) loading = false;
    }
  }

  async function page(offset: number) {
    return ipc.rankingsPage(profile, mode, view!.season, offset);
  }

  async function loadUp() {
    if (more || loading || !view || !rows.length || rows[0].rank <= 1 || !list) return;
    const id = loadId;
    const first = rows[0].rank;
    more = 'up';
    try {
      const p = await page(Math.max(0, first - 1 - 20));
      if (id !== loadId) return;
      // Keep what is on screen where it is while rows are put in above it.
      const h = list.scrollHeight;
      const t = list.scrollTop;
      rows = [...p.entries.filter((e) => e.rank < first), ...rows];
      await tick();
      list.scrollTop = t + (list.scrollHeight - h);
    } catch (e) {
      if (id === loadId) error = String(e);
    } finally {
      more = '';
    }
  }

  async function loadDown() {
    if (more || loading || !view || !rows.length) return;
    const last = rows[rows.length - 1].rank;
    if (last >= count) return;
    const id = loadId;
    more = 'down';
    try {
      const p = await page(last);
      if (id !== loadId) return;
      rows = [...rows, ...p.entries.filter((e) => e.rank > last)];
    } catch (e) {
      if (id === loadId) error = String(e);
    } finally {
      more = '';
    }
  }

  /** Near an edge (or a list too short to scroll): load the next places there. */
  async function fill() {
    if (!list) return;
    whereIsMe();
    if (list.scrollTop < 240) await loadUp();
    if (list && list.scrollHeight - list.scrollTop - list.clientHeight < 240) await loadDown();
  }

  function whereIsMe() {
    if (!list || !me) return;
    const el = list.querySelector<HTMLElement>('.row.me');
    if (!el) {
      meWhere = rows.length && rows[0].rank > me.rank ? 'above' : 'below';
      return;
    }
    const l = list.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    meWhere = r.bottom < l.top + 4 ? 'above' : r.top > l.bottom - 4 ? 'below' : 'in';
  }

  /** Your row to the middle; when it is no longer loaded, the board opens around it again. */
  function showMe(behavior: ScrollBehavior = 'smooth') {
    const el = list?.querySelector<HTMLElement>('.row.me');
    if (el) {
      el.scrollIntoView({ block: 'center', behavior });
      meWhere = 'in';
    } else if (me) load();
  }

  async function toTop() {
    if (!view || !list) return;
    if (rows[0]?.rank === 1) {
      list.scrollTo({ top: 0, behavior: 'smooth' });
      return;
    }
    const id = ++loadId;
    loading = true;
    try {
      const p = await page(0);
      if (id !== loadId) return;
      rows = p.entries;
      await tick();
      list.scrollTop = 0;
      whereIsMe();
    } catch (e) {
      error = String(e);
    } finally {
      if (id === loadId) loading = false;
    }
  }

  // A new profile or board: open it (season stays: all boards share the months).
  $effect(() => {
    profile;
    mode;
    untrack(() => {
      loadId++;
      loading = false;
      view = null;
      rows = [];
      load();
    });
  });

  // Bars against the leader. Log (the default) shows the order of magnitude: linear, everyone past the first hundred
  // places is a dot, but the bar is the true share. The choice is kept.
  const SCALE = 'stillsuit.rankings.scale';
  let scale = $state<'log' | 'linear'>(localStorage.getItem(SCALE) === 'linear' ? 'linear' : 'log');
  $effect(() => localStorage.setItem(SCALE, scale));
  const barWidth = (score: number) => {
    if (leader <= 1 || score <= 0) return 0;
    const f = scale === 'log' ? Math.log(Math.max(1, score)) / Math.log(leader) : score / leader;
    return Math.max(scale === 'log' ? 1 : 0.3, f * 100);
  };
  const full = (n: number) => Math.round(n).toLocaleString();
  const pct = (rank: number) => {
    const v = (rank / Math.max(1, count)) * 100;
    return v < 10 ? v.toFixed(1) : Math.round(v).toString();
  };
  const short = (id: string) => {
    const [y, m] = id.split('-').map(Number);
    return new Date(y, m - 1, 1).toLocaleString('en', { month: 'short' }) + ' ’' + String(y).slice(2);
  };
  const MEDAL = ['#f0c040', '#c4ccd6', '#d08a4c'];

  // The history chart: your place per season, best at the top, on a log scale so #3 and #30 are as far apart as
  // #30 and #300.
  let cw = $state(280);
  const CH = 130;
  const PAD = { l: 42, r: 10, t: 10, b: 20 };
  const hist = $derived((view?.history ?? []).slice(-18));
  const chart = $derived.by(() => {
    if (hist.length < 2) return null;
    const lo = Math.max(1, Math.min(...hist.map((h) => h.rank)));
    const hi = Math.max(lo + 1, ...hist.map((h) => h.rank));
    const w = Math.max(60, cw - PAD.l - PAD.r);
    const h = CH - PAD.t - PAD.b;
    const x = (i: number) => PAD.l + (i / (hist.length - 1)) * w;
    const y = (r: number) => PAD.t + ((Math.log(r) - Math.log(lo)) / (Math.log(hi) - Math.log(lo))) * h;
    const pts = hist.map((s, i) => ({ s, x: x(i), y: y(s.rank) }));
    return { lo, hi, pts, line: pts.map((q, i) => `${i ? 'L' : 'M'}${q.x.toFixed(1)},${q.y.toFixed(1)}`).join(' ') };
  });
</script>

{#snippet badge(e: Entry, size: number)}
  {#if badges && profile && !broken.has(e.username)}
    <img class="badge" src="{BADGE}{profile}/{encodeURIComponent(e.username)}.svg" alt="" loading="lazy" width={size} height={size} onerror={() => broken.add(e.username)} />
  {:else}
    <span class="badge dot" style:width="{size}px" style:height="{size}px" style:background={e.color ?? 'var(--line)'}>{e.username[0]?.toUpperCase()}</span>
  {/if}
{/snippet}

{#snippet row(e: Entry, pinned = false)}
  <div class="row" class:me={e.username === view?.username} class:pinned data-rank={e.rank}>
    <span class="rank" class:medal={e.rank <= 3} style:--medal={MEDAL[e.rank - 1]}>{e.rank <= 3 ? '' : '#'}{e.rank}</span>
    {@render badge(e, 24)}
    <span class="who">
      <span class="name">{e.username}{#if e.username === view?.username}<small>you</small>{/if}</span>
      <span class="bar" title="Against the leader ({scale === 'log' ? 'log scale: the order of magnitude' : 'linear: the share of the leader\'s points'})"><i style:width="{barWidth(e.score)}%"></i></span>
    </span>
    {#if mode === 'world' && e.gcl != null}<span class="gcl" title="Global control level">GCL {e.gcl}</span>{:else}<span></span>{/if}
    <span class="score">{full(e.score)}</span>
  </div>
{/snippet}

<div class="rankings">
  <div class="head">
    <h2>Rankings</h2>
    <div class="chips" role="radiogroup" aria-label="Leaderboard">
      {#each BOARDS as b (b.id)}
        <button role="radio" aria-checked={mode === b.id} class:on={mode === b.id} onclick={() => (mode = b.id)} disabled={!profile}>{b.label}</button>
      {/each}
    </div>
    {#if view}
      <select bind:value={season} onchange={() => load()} aria-label="Season">
        {#each view.seasons as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
      </select>
    {/if}
    <div class="chips" role="radiogroup" aria-label="Bar scale" title="How the bars compare each player with the leader">
      <span class="muted small">Bars</span>
      <button role="radio" aria-checked={scale === 'log'} class:on={scale === 'log'} onclick={() => (scale = 'log')}>Log</button>
      <button role="radio" aria-checked={scale === 'linear'} class:on={scale === 'linear'} onclick={() => (scale = 'linear')}>Linear</button>
    </div>
    <button onclick={() => load(true)} disabled={loading || !profile}>{loading ? 'Loading…' : 'Refresh'}</button>
  </div>
  <p class="small muted">{board.text} The official MMO only; the boards are recounted now and then, answers are kept for 5 minutes.</p>
  {#if !mmo}
    <p class="muted">Rankings exist on the official MMO. Pick an MMO profile in the sidebar.</p>
  {:else if !profile}
    <p class="muted">This profile has no login (Settings → Profiles).</p>
  {/if}
  {#if error}<p class="fail small">{error}</p>{/if}

  {#if view}
    <div class="panes">
      <div class="board">
        <div class="cols" aria-hidden="true"><span>Place</span><span></span><span>Player</span><span></span><span class="num">{board.unit}</span></div>
        {#if me && meRow && meWhere === 'above'}
          <button class="pin top" onclick={() => showMe()} title="Show your place">{@render row(meRow, true)}</button>
        {/if}
        <div class="list" bind:this={list} onscroll={fill}>
          {#if rows[0]?.rank > 1}<div class="edge muted">{more === 'up' ? 'Loading…' : '↑ more above'}</div>{/if}
          {#each rows as e (e.rank)}{@render row(e)}{/each}
          {#if rows.length && rows[rows.length - 1].rank < count}<div class="edge muted">{more === 'down' ? 'Loading…' : '↓ more below'}</div>
          {:else if rows.length}<div class="edge muted">End of the board · {full(count)} players</div>{/if}
        </div>
        {#if me && meRow && meWhere === 'below'}
          <button class="pin bottom" onclick={() => showMe()} title="Show your place">{@render row(meRow, true)}</button>
        {/if}
      </div>

      <aside>
        <section class="you">
          <h3>{view.username} <span class="muted">· {board.label} · {seasonName}</span></h3>
          {#if me}
            <div class="place">
              <span class="big">#{me.rank}</span>
              <span class="of">of {full(count)}<br /><b>top {pct(me.rank)} %</b></span>
              {#if prev}
                {@const d = prev.rank - me.rank}
                <span class="move" class:up={d > 0} class:down={d < 0} title="{short(prev.season)}: #{prev.rank}">
                  {d > 0 ? '▲' : d < 0 ? '▼' : '='} {d === 0 ? 'same place' : `${Math.abs(d)} place${Math.abs(d) === 1 ? '' : 's'}`}<br /><small>since {short(prev.season)}</small>
                </span>
              {/if}
            </div>
            <dl>
              <dt>{board.unit}</dt><dd>{full(me.score)}</dd>
              {#if leader > 0}<dt>of the leader</dt><dd>{((me.score / leader) * 100).toFixed(me.score / leader < 0.1 ? 2 : 1)} %</dd>{/if}
            </dl>
            <div class="btns">
              <button onclick={() => showMe()}>Show my place</button>
              <button onclick={toTop}>Top</button>
            </div>
          {:else}
            <p class="muted small">Not on the {board.label} board in {seasonName}.{mode === 'power' ? ' It counts power processed in a power spawn.' : ''}</p>
            <div class="btns"><button onclick={toTop}>Top</button></div>
          {/if}
        </section>

        <section>
          <h4>Your place by season</h4>
          <div class="chart" bind:clientWidth={cw}>
            {#if chart}
              <svg width={cw} height={CH} role="img" aria-label="Your place per season">
                <line x1={PAD.l} x2={cw - PAD.r} y1={PAD.t} y2={PAD.t} class="grid" />
                <line x1={PAD.l} x2={cw - PAD.r} y1={CH - PAD.b} y2={CH - PAD.b} class="grid" />
                <text x={PAD.l - 6} y={PAD.t + 4} class="lab" text-anchor="end">#{chart.lo}</text>
                <text x={PAD.l - 6} y={CH - PAD.b + 4} class="lab" text-anchor="end">#{chart.hi}</text>
                <path d={chart.line} class="line" />
                {#each chart.pts as q (q.s.season)}
                  <circle cx={q.x} cy={q.y} r={q.s.season === view.season ? 4.5 : 2.5} class:cur={q.s.season === view.season}>
                    <title>{short(q.s.season)}: #{q.s.rank} · {full(q.s.score)}</title>
                  </circle>
                {/each}
                <text x={PAD.l} y={CH - 4} class="lab">{short(chart.pts[0].s.season)}</text>
                <text x={cw - PAD.r} y={CH - 4} class="lab" text-anchor="end">{short(chart.pts[chart.pts.length - 1].s.season)}</text>
              </svg>
            {:else}
              <p class="muted small">Needs two seasons on this board.</p>
            {/if}
          </div>
        </section>
        {#if view.top.length}
          <!-- As many of the top ten as the window has room for (at least three). -->
          <section class="top">
            <h4>Top of {seasonName}</h4>
            <div class="fit" bind:clientHeight={topH}>
              <ol class="podium">
                {#each view.top.slice(0, topFits) as t (t.rank)}
                  <li style:--medal={MEDAL[t.rank - 1]} class:me={t.username === view.username}>
                    <span class="rank" class:medal={t.rank <= 3}>{t.rank}</span>{@render badge(t, 20)}<span class="name">{t.username}</span><span class="score">{full(t.score)}</span>
                  </li>
                {/each}
              </ol>
            </div>
          </section>
        {/if}
      </aside>
    </div>
  {:else if loading}
    <p class="muted">Loading the board…</p>
  {/if}
</div>

<style>
  .rankings { display: flex; flex-direction: column; gap: 10px; height: 100%; min-height: 0; }
  .head { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  h2 { font-size: 18px; margin: 0; }
  h3 { margin: 0 0 8px; font-size: 15px; }
  h3 .muted { font-weight: 400; font-size: 13px; }
  h4 { margin: 0 0 8px; font-size: 13px; }
  .small { font-size: 12.5px; margin: 0; }
  .chips { display: flex; gap: 4px; align-items: center; }
  .chips .small { margin-right: 2px; }
  .chips button { padding: 3px 12px; }
  .chips button.on { border-color: var(--accent); color: var(--accent); }
  .panes { display: grid; grid-template-columns: minmax(0, 1fr) 320px; gap: 12px; flex: 1; min-height: 0; }

  .board { position: relative; display: flex; flex-direction: column; min-height: 0; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; overflow: hidden; }
  .cols, .row { display: grid; grid-template-columns: 58px 26px minmax(0, 1fr) 64px 130px; align-items: center; gap: 10px; padding: 0 14px; }
  .cols { font-size: 10.5px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); padding-top: 8px; padding-bottom: 6px; border-bottom: 1px solid var(--line); }
  .num { text-align: right; }
  .list { flex: 1; overflow: auto; min-height: 0; scroll-behavior: auto; }
  .row { height: 38px; border-left: 3px solid transparent; }
  .row:nth-child(even) { background: color-mix(in srgb, var(--text) 2.5%, transparent); }
  .row.me { background: color-mix(in srgb, var(--accent) 14%, transparent); border-left-color: var(--accent); }
  .rank { font: 13px var(--mono); color: var(--muted); text-align: right; }
  .rank.medal { justify-self: end; display: inline-grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: var(--medal); color: #1b1e23; font-weight: 700; font-size: 12px; box-shadow: 0 0 0 2px color-mix(in srgb, var(--medal) 35%, transparent); }
  .row.me .rank { color: var(--accent); font-weight: 700; }
  .badge { border-radius: 50%; display: inline-block; flex: none; }
  .badge.dot { display: inline-grid; place-items: center; font-size: 11px; font-weight: 700; color: #fff; text-shadow: 0 1px 1px #0008; }
  .who { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
  .name small { margin-left: 6px; padding: 0 5px; border-radius: 3px; background: var(--accent); color: var(--accent-text); font-size: 10px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.04em; }
  .bar { height: 3px; border-radius: 2px; background: color-mix(in srgb, var(--text) 7%, transparent); overflow: hidden; }
  .bar i { display: block; height: 100%; background: color-mix(in srgb, var(--muted) 70%, transparent); border-radius: 2px; }
  .row.me .bar i { background: var(--accent); }
  .gcl { font-size: 11.5px; color: var(--muted); white-space: nowrap; }
  .score { font: 13px var(--mono); font-variant-numeric: tabular-nums; text-align: right; white-space: nowrap; }
  .edge { text-align: center; font-size: 12px; padding: 8px; }

  /* Your row, pinned to the edge it went out of. */
  .pin { position: absolute; left: 0; right: 0; z-index: 2; padding: 0; border: 0; border-radius: 0; background: var(--panel); color: inherit; text-align: left; cursor: pointer; }
  .pin.top { top: 29px; box-shadow: 0 4px 10px #0006; }
  .pin.bottom { bottom: 0; box-shadow: 0 -4px 10px #0006; }
  .pin .row { background: color-mix(in srgb, var(--accent) 20%, var(--panel)); }
  .pin:hover .row { background: color-mix(in srgb, var(--accent) 28%, var(--panel)); }

  aside { display: flex; flex-direction: column; gap: 10px; overflow: auto; min-height: 0; }
  aside > section { flex: none; }
  aside > section.top { flex: 1 1 0; min-height: 120px; display: flex; flex-direction: column; }
  .fit { flex: 1; min-height: 0; overflow: hidden; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; }
  .place { display: flex; align-items: center; gap: 14px; margin-bottom: 10px; }
  .big { font-size: 40px; font-weight: 700; line-height: 1; color: var(--accent); font-variant-numeric: tabular-nums; }
  .of { font-size: 12.5px; color: var(--muted); line-height: 1.4; }
  .of b { color: var(--text); font-weight: 600; }
  .move { margin-left: auto; text-align: right; font-size: 13px; font-weight: 600; line-height: 1.3; }
  .move small { font-weight: 400; color: var(--muted); }
  .move.up { color: var(--ok); }
  .move.down { color: var(--fail); }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 3px 12px; margin: 0 0 10px; font-size: 12.5px; }
  dt { color: var(--muted); }
  dd { margin: 0; text-align: right; font-family: var(--mono); font-variant-numeric: tabular-nums; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .btns { display: flex; gap: 6px; }
  .podium { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .podium li { height: 22px; display: grid; grid-template-columns: 24px 20px minmax(0, 1fr) auto; align-items: center; gap: 8px; }
  .podium .rank:not(.medal) { font-size: 12px; text-align: center; }
  .podium li.me .name { color: var(--accent); font-weight: 600; }
  .podium .score { font-size: 12px; color: var(--muted); }
  .chart { width: 100%; }
  svg { display: block; }
  .grid { stroke: var(--line); }
  .lab { font-size: 10.5px; fill: var(--muted); font-family: var(--mono); }
  .line { fill: none; stroke: var(--accent); stroke-width: 1.8; stroke-linejoin: round; }
  circle { fill: var(--panel); stroke: var(--accent); stroke-width: 1.5; }
  circle.cur { fill: var(--accent); }
</style>
