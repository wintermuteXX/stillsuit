<script lang="ts" module>
  import { commands as ipc } from './bindings';
  export type Money = {
    _id?: string; date: string; tick?: number; shard?: string; type: string; change: number; balance: number;
    // Deals carry the deal; fees carry what the fee was for (Screeps server, market fees):
    // createOrder {type, resourceType, price, totalAmount, roomName}, extendOrder {orderId, addAmount},
    // changeOrderPrice {orderId, oldPrice, newPrice}.
    market?: {
      resourceType?: string; amount?: number; price?: number; roomName?: string; targetRoomName?: string; npc?: boolean;
      createOrder?: { type?: string; resourceType?: string; price?: number; totalAmount?: number; roomName?: string };
      extendOrder?: { orderId?: string; addAmount?: number };
      changeOrderPrice?: { orderId?: string; oldPrice?: number; newPrice?: number };
    };
  };
  /** The changes kept for a profile, newest first; after those in `gaps` some are missing. */
  export type MoneyHistory = { list: Money[]; gaps: string[]; more: boolean; wait: number | null };
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { ago } from './api';
  import { resourceName } from './fishbowl/objectInfo';
  import { multi, colorOf, roomView } from './scope.svelte';
  import { balanceLine, changeKey, parts } from './creditOrder';
  import LineChart from './LineChart.svelte';
  import { short as n, full, price } from './format';
  import { latest } from './latest';

  // The credit history: balance over time, a summary and the deals per resource for a period, and the changes
  // themselves with filters. The server sends 20 changes a page (one market request each); what was read is kept on
  // disk (core's credits.rs). Older pages are read by themselves as far as the server's limit allows; "Load more" reads
  // one at once. Summaries say what is missing.
  type OwnOrder = { _id: string; type?: string; resourceType: string; roomName?: string; remainingAmount?: number; totalAmount?: number; price?: number };
  let { profile, first, orders = [] }: { profile: string; first: MoneyHistory; orders?: OwnOrder[] } = $props();

  const ICONS = 'https://s3.amazonaws.com/static.screeps.com/upload/mineral-icons/';
  const PERIODS = [
    { id: '24h', label: '24 h', secs: 86400 },
    { id: '7d', label: '7 days', secs: 7 * 86400 },
    { id: 'all', label: 'All loaded', secs: Infinity },
  ];
  type Kind = 'sale' | 'purchase' | 'fee' | 'other';
  const KINDS: { id: Kind | ''; label: string }[] = [
    { id: '', label: 'All' }, { id: 'sale', label: 'Sales' }, { id: 'purchase', label: 'Purchases' }, { id: 'fee', label: 'Fees' }, { id: 'other', label: 'Other' },
  ];

  /** Rows shown at first, and with each click more. */
  const ROWS = 100;

  let read = $state.raw<MoneyHistory | null>(null);
  const kept = $derived(read ?? first);
  let loading = $state(false);
  let error = $state('');
  let period = $state(PERIODS[1]);
  let kindFilter = $state<Kind | ''>('');
  let resFilter = $state('');
  let shown = $state(ROWS);
  /** When reading goes on by itself (unix seconds): the server's limit is nearly used up until then. */
  let waits = $state<number | null>(null);
  // New overview (refresh, another profile): start from it, and read on by itself as far as the server allows.
  const asked = latest();
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    first;
    untrack(() => {
      read = null;
      readAll();
    });
    // Gone from the screen: no more requests.
    return () => {
      asked.drop();
      clearTimeout(timer);
      loading = false;
    };
  });

  /** One call; false when it is out of date or nothing came of it. */
  async function step(mine: () => boolean, auto: boolean): Promise<boolean> {
    const before = kept;
    try {
      const v = (await ipc.marketMoney(profile, auto)) as unknown as MoneyHistory;
      if (!mine()) return false;
      read = v;
      if (auto) waits = v.wait;
      return v.list.length !== before.list.length || v.gaps.join() !== before.gaps.join() || v.more !== before.more;
    } catch (e) {
      if (mine()) error = String(e);
      return false;
    }
  }
  /** Everything the server has (and STILLSUIT keeps): gaps first, then older ones. Goes on when the limit is over. */
  async function readAll() {
    clearTimeout(timer);
    const mine = asked.next();
    waits = null;
    error = '';
    loading = true;
    while (mine() && (kept.gaps.length || kept.more) && (await step(mine, true)) && !waits);
    if (!mine()) return;
    loading = false;
    if (waits) timer = setTimeout(readAll, Math.max(5, waits + 5 - Date.now() / 1000) * 1000);
  }
  /** One page by hand, also from what the limit keeps for it. */
  async function loadMore() {
    shown += ROWS;
    const mine = asked.next();
    error = '';
    loading = true;
    await step(mine, false);
    if (mine()) loading = false;
  }
  const clock = (s: number) => new Date(s * 1000).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });

  const kindOf = (m: Money): Kind =>
    m.type === 'market.sell' ? 'sale' : m.type === 'market.buy' ? 'purchase' : m.type === 'market.fee' ? 'fee' : 'other';
  const t = (m: Money) => Math.floor(Date.parse(m.date) / 1000);
  const signed = (v: number) => `${v > 0 ? '+' : ''}${n(v, 1)}`;
  const signedFull = (v: number) => `${v > 0 ? '+' : ''}${full(v, 1)}`;
  const exact = (m: Money) => `${new Date(m.date).toLocaleString()}${m.tick ? ` · tick ${m.tick.toLocaleString()}` : ''}`;

  const split = $derived(parts(kept.list, kept.gaps));
  const all = $derived(split.flat());
  /** Changes are missing below these. */
  const gapAfter = $derived(new Set(split.slice(0, -1).map((p) => changeKey(p[p.length - 1]))));
  // "Now" again whenever more changes come in.
  const now = $derived.by(() => {
    void all.length;
    return Math.floor(Date.now() / 1000);
  });
  const oldest = $derived(all.length ? t(all[all.length - 1]) : now);
  const inPeriod = $derived(period.secs === Infinity ? all : all.filter((m) => t(m) >= now - period.secs));
  /** The loaded changes do not reach back over the whole period. */
  const short = $derived(period.secs !== Infinity && kept.more && oldest > now - period.secs);
  /** Changes are missing within the period. */
  const holes = $derived(inPeriod.some((m) => gapAfter.has(changeKey(m))));

  const summary = $derived.by(() => {
    let earned = 0, spent = 0, fees = 0, other = 0;
    for (const m of inPeriod) {
      const k = kindOf(m);
      if (k === 'fee') fees += m.change;
      else if (k === 'other') other += m.change;
      else if (m.change >= 0) earned += m.change;
      else spent += m.change;
    }
    return { earned, spent, fees, other, net: earned + spent + fees + other };
  });

  type PerRes = { res: string; sold: number; bought: number; credits: number; worth: number; amount: number };
  const perResource = $derived.by(() => {
    const by = new Map<string, PerRes>();
    for (const m of inPeriod) {
      const k = kindOf(m);
      const r = m.market?.resourceType;
      if (!r || (k !== 'sale' && k !== 'purchase')) continue;
      const e = by.get(r) ?? { res: r, sold: 0, bought: 0, credits: 0, worth: 0, amount: 0 };
      const amount = m.market?.amount ?? 0;
      if (k === 'sale') e.sold += amount;
      else e.bought += amount;
      e.credits += m.change;
      e.worth += amount * (m.market?.price ?? 0);
      e.amount += amount;
      by.set(r, e);
    }
    return [...by.values()].sort((a, b) => Math.abs(b.credits) - Math.abs(a.credits));
  });

  const balance = $derived(balanceLine(split, now));
  const chartFrom = $derived(balance.points.length ? Math.max(balance.points[0][0], now - period.secs) : now);
  const resources = $derived([...new Set(all.map((m) => view(m).res).filter((r): r is string => !!r))].sort());
  const rows = $derived(all.filter((m) => (!kindFilter || kindOf(m) === kindFilter) && (!resFilter || view(m).res === resFilter)));

  /** One row's cells. A fee names an order by id: its resource and room come from your open orders. */
  type View = { what: string; amount?: number; res?: string; price?: number; room?: string; target?: string; note: string };
  function view(m: Money): View {
    const mk = m.market ?? {};
    const k = kindOf(m);
    if (k === 'sale' || k === 'purchase') {
      return { what: k === 'sale' ? 'sold' : 'bought', amount: mk.amount, res: mk.resourceType, price: mk.price, room: mk.roomName, target: mk.targetRoomName, note: mk.npc ? 'NPC' : '' };
    }
    if (k === 'fee') {
      const order = (id?: string) => orders.find((o) => o._id === id);
      if (mk.createOrder) {
        const c = mk.createOrder;
        return { what: 'fee', amount: c.totalAmount, res: c.resourceType, price: c.price, room: c.roomName, note: `new ${c.type ?? ''} order`.replace('  ', ' ') };
      }
      if (mk.changeOrderPrice) {
        const c = mk.changeOrderPrice;
        const o = order(c.orderId);
        const was = c.oldPrice != null ? `${price(c.oldPrice)} → ` : '';
        return { what: 'fee', amount: o?.remainingAmount, res: o?.resourceType, price: c.newPrice, room: o?.roomName,
          note: `price changed ${was}${c.newPrice != null ? price(c.newPrice) : '?'}${o ? '' : ' (order no longer open)'}` };
      }
      if (mk.extendOrder) {
        const c = mk.extendOrder;
        const o = order(c.orderId);
        return { what: 'fee', amount: c.addAmount, res: o?.resourceType, price: o?.price, room: o?.roomName,
          note: `order extended${c.addAmount != null ? ` by ${full(c.addAmount)}` : ''}${o ? '' : ' (order no longer open)'}` };
      }
      return { what: 'fee', amount: mk.amount, res: mk.resourceType, price: mk.price, room: mk.roomName, note: '' };
    }
    return { what: m.type.replace(/^market\./, '').replace(/[._]/g, ' '), note: '' };
  }

  /** The other player's room (or yours) in the room view, on the deal's shard. */
  async function showRoom(room: string, shard: string | undefined) {
    try {
      await roomView.show(profile, room, shard ?? null);
    } catch (e) {
      error = `room view: ${e}`;
    }
  }
</script>

<section class="box" aria-label="Credits">
  <div class="top">
    <h4>Credits</h4>
    <div class="chips" role="radiogroup" aria-label="Period">
      {#each PERIODS as p (p.id)}
        <button role="radio" aria-checked={period.id === p.id} class:on={period.id === p.id} onclick={() => (period = p)}>{p.label}</button>
      {/each}
    </div>
  </div>

  <div class="tiles">
    <div class="tile"><span class="lbl">Earned</span><b class="plus">{signed(summary.earned)}</b></div>
    <div class="tile"><span class="lbl">Spent</span><b class="minus">{signed(summary.spent)}</b></div>
    <div class="tile"><span class="lbl">Fees</span><b class="minus">{signed(summary.fees)}</b></div>
    {#if summary.other}<div class="tile"><span class="lbl">Other</span><b>{signed(summary.other)}</b></div>{/if}
    <div class="tile"><span class="lbl">Net</span><b class:plus={summary.net > 0} class:minus={summary.net < 0}>{signed(summary.net)}</b></div>
  </div>
  <p class="small muted">
    {inPeriod.length} of {all.length} loaded changes{all.length ? `, back to ${ago(oldest)}` : ''}.
    {#if loading}<span>Reading {kept.gaps.length ? 'what is missing' : 'older ones'}…</span>
    {:else if waits && (kept.gaps.length || kept.more)}<span>The server's limit for now is reached; reading goes on at {clock(waits)} while this page is open.</span>
    {:else if holes}<span class="warn">Some changes in between are missing; load more in History to fill the gap.</span>
    {:else if short}<span class="warn">The loaded changes do not cover the whole {period.label}; load more in History for all of it.</span>{/if}
  </p>

  <div class="split">
    {#if all.length > 1}
      <div class="chart">
        <div class="lbl">Balance</div>
        <LineChart points={balance.points} breaks={balance.breaks} from={chartFrom} to={Math.max(now, balance.points[balance.points.length - 1][0])} format={(v) => n(v)} gap={Infinity} height={130} />
      </div>
    {/if}
    {#if perResource.length}
      <table class="per-res">
        <thead><tr><th>Resource</th><th class="num">Sold</th><th class="num">Bought</th><th class="num">Avg price</th><th class="num">Credits</th></tr></thead>
        <tbody>
          {#each perResource as r (r.res)}
            <tr>
              <td><button class="link name" onclick={() => (resFilter = resFilter === r.res ? '' : r.res)} title="Show only {resourceName(r.res)} in History"><img src="{ICONS}{encodeURIComponent(r.res)}.png" alt="" /><span>{resourceName(r.res)}</span></button></td>
              <td class="num">{r.sold ? full(r.sold) : '—'}</td>
              <td class="num">{r.bought ? full(r.bought) : '—'}</td>
              <td class="num">{r.amount ? price(r.worth / r.amount) : '—'}</td>
              <td class="num" class:plus={r.credits > 0} class:minus={r.credits < 0}>{signedFull(r.credits)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</section>

<section class="box" aria-label="History">
  <div class="top">
    <h4>History</h4>
    <div class="chips" role="radiogroup" aria-label="Kind of change">
      {#each KINDS as k (k.id)}
        <button role="radio" aria-checked={kindFilter === k.id} class:on={kindFilter === k.id} onclick={() => (kindFilter = k.id)}>{k.label}</button>
      {/each}
    </div>
    <select bind:value={resFilter} aria-label="Resource">
      <option value="">All resources</option>
      {#each resources as r (r)}<option value={r}>{resourceName(r)}</option>{/each}
    </select>
  </div>

  <!-- One column per part, so amounts, icons and prices stand under each other; numbers in full, right-aligned,
       so their length shows their size. -->
  <table class="rows">
    <thead>
      <tr>
        <th>When</th>{#if multi()}<th>Shard</th>{/if}<th class="num">Credits</th><th>What</th><th class="num">Amount</th><th></th>
        <th class="num">Price</th><th>Room</th><th></th><th>Other room</th><th></th><th class="num">Balance</th>
      </tr>
    </thead>
    <tbody>
      {#each rows.slice(0, shown) as m, i (m._id ?? i)}
        {@const v = view(m)}
        <tr>
          <td class="muted nowrap" title={exact(m)}>{ago(t(m))}</td>
          {#if multi()}<td class="nowrap muted">{#if m.shard}<i class="sdot" style:background={colorOf(m.shard)}></i>{m.shard}{/if}</td>{/if}
          <td class="num nowrap" class:plus={m.change > 0} class:minus={m.change < 0}>{signedFull(m.change)}</td>
          <td class="muted nowrap">{v.what}</td>
          <td class="num">{v.amount != null ? full(v.amount) : ''}</td>
          <td class="icon">{#if v.res}<img src="{ICONS}{encodeURIComponent(v.res)}.png" alt={v.res} title={resourceName(v.res)} />{/if}</td>
          <td class="num">{v.price != null ? price(v.price) : ''}</td>
          <td>{#if v.room}<button class="link mono" onclick={() => showRoom(v.room!, m.shard)} title="Show {v.room} in the room view">{v.room}</button>{/if}</td>
          <td class="muted">{v.target ? '→' : ''}</td>
          <td>{#if v.target}<button class="link mono" onclick={() => showRoom(v.target!, m.shard)} title="Show {v.target} in the room view">{v.target}</button>{/if}</td>
          <td class="muted small-cell">{v.note}</td>
          <td class="num muted nowrap">{full(m.balance)}</td>
        </tr>
        {#if !kindFilter && !resFilter && gapAfter.has(changeKey(m))}
          <tr class="gap"><td colspan={multi() ? 12 : 11}>Changes are missing here.</td></tr>
        {/if}
      {/each}
    </tbody>
  </table>
  {#if !rows.length}<p class="small muted">No changes of this kind loaded.</p>{/if}
  {#if error}<p class="small fail">{error}</p>{/if}
  {#if rows.length > shown}
    <button onclick={() => (shown += ROWS)}>Show more ({full(rows.length - shown)} kept)</button>
  {/if}
  {#if kept.gaps.length || (kept.more && rows.length <= shown)}
    <button onclick={loadMore} disabled={loading}>{loading ? 'Loading…' : kept.gaps.length ? 'Load missing changes (20)' : 'Load more (20 older changes)'}</button>
  {/if}
</section>

<style>
  .box { display: flex; flex-direction: column; gap: 8px; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; }
  .top { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  h4 { margin: 0; }
  .chips { display: flex; gap: 4px; flex-wrap: wrap; }
  .chips button { padding: 2px 9px; font-size: 12px; }
  .chips button.on { border-color: var(--accent); color: var(--accent); }
  .tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(110px, 1fr)); gap: 6px; }
  .tile { background: var(--panel-2); border-radius: 6px; padding: 6px 8px; display: flex; flex-direction: column; }
  .tile b { font-size: 16px; font-variant-numeric: tabular-nums; }
  .lbl { font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
  .small { font-size: 12.5px; margin: 0; }
  .warn { color: var(--warn); }
  .chart { background: var(--panel-2); border-radius: 6px; padding: 6px 8px; }
  table { border-collapse: collapse; width: 100%; font-size: 12.5px; }
  th { text-align: left; font-weight: 500; color: var(--muted); font-size: 11.5px; }
  th, td { padding: 3px 6px 3px 0; }
  .rows td { vertical-align: middle; padding-right: 10px; }
  .rows th { padding-right: 10px; white-space: nowrap; }
  .rows tbody tr:hover { background: var(--panel-2); }
  .gap td { text-align: center; color: var(--warn); border-block: 1px dashed var(--line); }
  .icon { width: 18px; padding-right: 4px !important; }
  .small-cell { font-size: 11.5px; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .nowrap { white-space: nowrap; }
  .plus { color: var(--ok); }
  .minus { color: var(--fail); }
  img { width: 16px; height: 16px; vertical-align: middle; }
  .link { background: none; border: none; padding: 0; color: var(--accent); cursor: pointer; font: inherit; }
  /* A long name that needs two lines stays beside its icon. */
  .name { display: flex; align-items: center; gap: 4px; text-align: left; }
  .name img { flex: none; }
  .per-res td:first-child { width: 40%; }
  .link.mono { font-family: var(--mono); }
  /* The balance next to the resources where there is room, else above them. */
  .split { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 360px), 1fr)); gap: 8px 14px; align-items: start; }
  .chart { min-width: 0; }
  .sdot { width: 8px; height: 8px; border-radius: 50%; display: inline-block; margin-right: 4px; }
</style>
