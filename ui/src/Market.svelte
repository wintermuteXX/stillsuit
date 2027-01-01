<script lang="ts">
  import { commands as ipc } from './bindings';
  import { untrack } from 'svelte';
  import { scope, current, multi, colorOf, target } from './scope.svelte';
  import { groupStore, resourceName } from './fishbowl/objectInfo';
  import LineChart from './LineChart.svelte';
  import Credits from './Credits.svelte';
  import Trade, { type Action } from './Trade.svelte';
  import { short as n, full, price, priceDigits, wholePrice } from './format';
  import { latest } from './latest';

  // The market: what is traded, one resource's prices and orders, your orders and credits; and trading by hand (a
  // deal on an order, a new order, changing or cancelling yours: Trade.svelte). The MMO allows 60 market requests an hour each, so answers are reused for 5 minutes and
  // only asked for when needed; Refresh asks again (at most once a minute).
  // Private servers count orders (and buying/selling); the MMO sends the amount on offer and an average price.
  type IndexEntry = { resource: string; count: number; buying: number | null; selling: number | null; avg_price: number | null };
  // A resource's order book on the official server leaves out resourceType; deals fill it in from the resource shown.
  type Order = { _id: string; shard?: string; type: 'buy' | 'sell'; price: number; amount?: number; remainingAmount: number; totalAmount?: number; roomName?: string; resourceType: string; active?: boolean; user?: string; created?: number };
  type Stat = { date: string; transactions: number; volume: number; avgPrice: number; stddevPrice?: number };
  type Money = import('./Credits.svelte').Money;
  type Overview = { index: IndexEntry[] | null; my_orders: Order[] | null; credits: number | null; money: Money[] | null; money_more: boolean; rooms: string[] };

  const ICONS = 'https://s3.amazonaws.com/static.screeps.com/upload/mineral-icons/';

  // Profile and shard from the sidebar. Prices and orders are per shard (all shards: the start shard); credits and
  // your own orders are the account's, with each order's shard.
  const profile = $derived(current()?.login ? scope.profile : '');
  const shard = $derived(target());
  let overview = $state<Overview | null>(null);
  let resource = $state<string | null>(null);
  let detail = $state<{ orders: Order[] | null; stats: Stat[] | null } | null>(null);
  let filter = $state('');
  let error = $state('');
  let loading = $state('');
  let act = $state<Action | null>(null);
  let actKey = $state(0);
  function open(a: Action) {
    act = a;
    actKey++;
  }
  // After a trade the kept answers are gone; read again once the game had a tick or two to act.
  let againTimer: ReturnType<typeof setTimeout> | undefined;
  function traded() {
    clearTimeout(againTimer);
    againTimer = setTimeout(() => {
      loadOverview(false);
      if (resource) loadResource(resource, false);
    }, 4000);
  }

  const overviewAsked = latest();
  const resourceAsked = latest();
  async function loadOverview(fresh: boolean) {
    if (!profile) return;
    const mine = overviewAsked.next();
    loading = 'overview';
    error = '';
    try {
      // The orders and money are the server's JSON as it is (`Value` on the Rust side).
      const got = (await ipc.marketOverview(profile, fresh, shard)) as unknown as Overview;
      if (mine()) overview = got;
    } catch (e) {
      if (!mine()) return;
      error = String(e);
      overview = null;
    } finally {
      if (mine()) loading = '';
    }
  }
  async function loadResource(r: string, fresh: boolean) {
    const mine = resourceAsked.next();
    resource = r;
    loading = 'resource';
    error = '';
    try {
      const got = (await ipc.marketResource(profile, r, fresh, shard)) as unknown as { orders: Order[] | null; stats: Stat[] | null };
      if (mine()) detail = got;
    } catch (e) {
      if (!mine()) return;
      error = String(e);
      detail = null;
    } finally {
      if (mine()) loading = '';
    }
  }
  let lastProfile = '';
  $effect(() => {
    shard;
    profile;
    untrack(() => {
      // Answers still on their way are of the profile or shard before, and so is an open trade.
      overviewAsked.drop();
      resourceAsked.drop();
      loading = '';
      act = null;
      // Another profile: start over; another shard: the same resource there.
      if (profile !== lastProfile) {
        overview = null;
        resource = null;
        detail = null;
      }
      lastProfile = profile;
      loadOverview(false);
      if (resource) loadResource(resource, false);
    });
  });
  /** An own order: its resource on the order's shard. */
  function openOrder(o: Order) {
    if (o.shard && o.shard !== shard) {
      resource = o.resourceType;
      scope.shard = o.shard;
    } else loadResource(o.resourceType, false);
  }


  // The index in the game's order of resources, filtered by code or name.
  const groups = $derived.by(() => {
    const list = overview?.index ?? [];
    const q = filter.trim().toLowerCase();
    const held = list.filter((e) => !q || e.resource.toLowerCase().includes(q) || resourceName(e.resource).toLowerCase().includes(q)).map((e) => ({ res: e.resource, amount: e.count }));
    const byRes = new Map(list.map((e) => [e.resource, e]));
    return groupStore(held).map((g) => ({ label: g.label, items: g.items.map((h) => byRes.get(h.res)!) }));
  });
  const myIds = $derived(new Set((overview?.my_orders ?? []).map((o) => o._id)));
  const sells = $derived((detail?.orders ?? []).filter((o) => o.type === 'sell' && o.remainingAmount > 0).sort((a, b) => a.price - b.price));
  const buys = $derived((detail?.orders ?? []).filter((o) => o.type === 'buy' && o.remainingAmount > 0).sort((a, b) => b.price - a.price));
  const days = $derived(
    [...(detail?.stats ?? [])].map((s) => ({ ...s, t: Math.floor(Date.parse(`${s.date}T12:00:00Z`) / 1000) })).filter((s) => !isNaN(s.t)).sort((a, b) => a.t - b.t),
  );
  // Whole prices, but not where a resource is so cheap that its orders would all look the same.
  const cheap = $derived(Math.min(sells[0]?.price ?? Infinity, buys[0]?.price ?? Infinity) < 10);
  const axisDigits = $derived(priceDigits(days.map((d) => d.avgPrice)));
  const span = $derived(days.length ? { from: days[0].t - 43200, to: days[days.length - 1].t + 43200 } : null);
</script>

{#snippet orders(list: Order[])}
  <table>
    <thead><tr><th></th>{#if multi()}<th>Shard</th>{/if}<th>Resource</th><th class="num">Price</th><th class="num">Remaining</th><th>Room</th><th></th></tr></thead>
    <tbody>
      {#each list as o (o._id)}
        <tr class:inactive={o.active === false}>
          <td class={o.type}>{o.type}</td>
          {#if multi()}<td class="nowrap">{#if o.shard}<i class="sdot" style:background={colorOf(o.shard)}></i>{o.shard}{/if}</td>{/if}
          <td><button class="link" onclick={() => openOrder(o)}><img src="{ICONS}{encodeURIComponent(o.resourceType)}.png" alt="" /> {resourceName(o.resourceType)}</button></td>
          <td class="num">{price(o.price)}</td>
          <td class="num">{n(o.remainingAmount)}{o.totalAmount ? ` / ${n(o.totalAmount)}` : ''}</td>
          <td class="mono">{o.roomName ?? '—'}</td>
          <td class="acts">
            {#if o.active !== false}
              <button class="act" onclick={() => open({ kind: 'change_price', order: o })} title="Change the price">Price</button>
              <button class="act" onclick={() => open({ kind: 'extend', order: o })} title="Add to the amount">Add</button>
            {/if}
            <button class="act" onclick={() => open({ kind: 'cancel', order: o })} title="Cancel the order">Cancel</button>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
{/snippet}

<div class="market">
  <div class="head">
    <h2>Market</h2>
    {#if shard && multi()}<span class="shard"><i class="sdot" style:background={colorOf(shard)}></i>{shard}{scope.shard ? '' : ' (start shard; pick another in the sidebar)'}</span>{/if}
    <button onclick={() => { loadOverview(true); if (resource) loadResource(resource, true); }} disabled={!!loading || !profile}>{loading ? 'Loading…' : 'Refresh'}</button>
    {#if overview?.credits != null}<span class="credits">Credits <b>{overview.credits.toLocaleString(undefined, { maximumFractionDigits: 3 })}</b></span>{/if}
  </div>
  <p class="small muted">Click Buy or Sell on an order to trade, or place your own; every trade shows what it costs first and runs in the
    game's console. The MMO allows few market requests an hour, so answers are kept for 5 minutes.</p>
  {#if !profile}<p class="muted">The market needs a profile with a login (pick one in the sidebar; Settings → Profiles).</p>{/if}
  {#if error}<p class="fail small">{error}</p>{/if}

  {#if overview}
    <div class="panes">
      <div class="list">
        <input type="search" bind:value={filter} placeholder="Find a resource" aria-label="Find a resource" />
        {#each groups as g (g.label)}
          <div class="group">{g.label}</div>
          {#each g.items as e (e.resource)}
            <button class="res" class:sel={resource === e.resource} onclick={() => loadResource(e.resource, false)} title={resourceName(e.resource)}>
              <img src="{ICONS}{encodeURIComponent(e.resource)}.png" alt="" />
              <span class="name">{resourceName(e.resource)}</span>
              {#if e.selling != null && e.buying != null}
                <span class="counts"><span class="sell" title="Sell orders">{e.selling}</span> / <span class="buy" title="Buy orders">{e.buying}</span></span>
              {:else if e.avg_price != null}
                <span class="counts" title={`Average price: ${price(e.avg_price)}`}>⌀ {wholePrice(e.avg_price)}</span>
              {/if}
            </button>
          {/each}
        {:else}<p class="muted small">{overview.index ? 'No orders on this server.' : 'This server has no market.'}</p>{/each}
      </div>

      <div class="detail">
        {#if act}
          {#key actKey}
            <Trade {profile} {shard} action={act} credits={overview.credits} rooms={overview.rooms ?? []} onclose={() => (act = null)} ondone={traded} />
          {/key}
        {/if}
        {#if resource}
          <h3><img src="{ICONS}{encodeURIComponent(resource)}.png" alt="" /> {resourceName(resource)} <span class="muted small">{resource}</span>
            <span class="new">
              <button onclick={() => open({ kind: 'create', buy: true, resource: resource!, price: buys[0]?.price ?? sells[0]?.price ?? null })}>New buy order</button>
              <button onclick={() => open({ kind: 'create', buy: false, resource: resource!, price: sells[0]?.price ?? buys[0]?.price ?? null })}>New sell order</button>
            </span>
          </h3>
          {#if loading === 'resource'}<p class="muted small">Loading…</p>{/if}
          {#if span && days.length > 1}
            <div class="charts">
              <section><h4>Average price per day</h4>
                <LineChart points={days.map((d) => [d.t, d.avgPrice] as [number, number])} from={span.from} to={span.to} format={(v) => price(v)} axis={(v) => full(v, axisDigits)} gap={2 * 86400 + 60} /></section>
              <section><h4>Volume per day</h4>
                <LineChart points={days.map((d) => [d.t, d.volume] as [number, number])} from={span.from} to={span.to} format={(v) => n(v)} gap={2 * 86400 + 60} color="#64b5f6" /></section>
            </div>
          {:else if detail}<p class="muted small">No daily statistics for this resource.</p>{/if}
          <div class="books">
            {#each [{ title: 'Sell orders', list: sells, cls: 'sell' }, { title: 'Buy orders', list: buys, cls: 'buy' }] as book (book.title)}
              <section>
                <h4 class={book.cls}>{book.title} <span class="muted small">{book.list.length}</span></h4>
                <table>
                  <thead><tr><th class="num">Price</th><th class="num">Amount</th><th>Room</th><th></th></tr></thead>
                  <tbody>
                    {#each book.list.slice(0, 50) as o (o._id)}
                      <tr class:mine={myIds.has(o._id)}><td class="num" title={`Price: ${price(o.price)}`}>{cheap ? price(o.price) : wholePrice(o.price)}</td><td class="num">{n(o.remainingAmount)}</td><td class="mono">{o.roomName ?? '—'}{myIds.has(o._id) ? ' · yours' : ''}</td>
                        <td class="acts">{#if !myIds.has(o._id)}<button class="act {book.cls}" onclick={() => open({ kind: 'deal', order: { ...o, resourceType: o.resourceType ?? resource!, shard: shard ?? undefined } })}>{book.cls === 'sell' ? 'Buy' : 'Sell'}</button>{/if}</td></tr>
                    {:else}<tr><td colspan="4" class="muted">none</td></tr>{/each}
                  </tbody>
                </table>
                {#if book.list.length > 50}<p class="muted small">First 50 of {book.list.length}.</p>{/if}
              </section>
            {/each}
          </div>
        {:else}
          <p class="muted">Pick a resource to see its prices and orders.</p>
        {/if}

        <section class="mine-box">
          <h4>Your orders</h4>
          {#if overview.my_orders?.length}
            {@const active = overview.my_orders.filter((o) => o.active !== false)}
            {@const inactive = overview.my_orders.filter((o) => o.active === false)}
            {#if active.length}{@render orders(active)}{:else}<p class="muted small">No active orders.</p>{/if}
            {#if inactive.length}
              <details class="inactive-orders">
                <summary>Inactive ({inactive.length})</summary>
                {@render orders(inactive)}
              </details>
            {/if}
          {:else}<p class="muted small">{overview.my_orders ? 'None.' : 'Could not be read.'}</p>{/if}
        </section>

        {#if overview.money?.length}
          <Credits {profile} first={overview.money} more={overview.money_more} orders={overview.my_orders ?? []} />
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .inactive-orders { margin-top: 6px; }
  .acts { text-align: right; white-space: nowrap; }
  .act { padding: 0 7px; font-size: 11.5px; margin-left: 3px; }
  .act.sell { color: #7fd4a0; }
  .act.buy { color: #ef8a80; }
  .new { margin-left: auto; display: inline-flex; gap: 6px; }
  .new button { font-size: 12px; padding: 2px 8px; }
  .inactive-orders summary { cursor: pointer; font-size: 13px; color: var(--muted); }
  h2 { font-size: 18px; margin: 0; }
  .shard { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; }
  .sdot { width: 9px; height: 9px; border-radius: 50%; display: inline-block; margin-right: 5px; }
  .nowrap { white-space: nowrap; }
  .market { display: flex; flex-direction: column; gap: 10px; height: 100%; min-height: 0; }
  .head { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .credits { margin-left: auto; }
  .small { font-size: 12.5px; margin: 0; }
  .mono { font-family: var(--mono); }
  .panes { display: grid; grid-template-columns: 280px minmax(0, 1fr); gap: 12px; flex: 1; min-height: 0; }
  .list, .detail { overflow: auto; min-height: 0; }
  .list { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px; display: flex; flex-direction: column; gap: 2px; }
  .list input { margin-bottom: 6px; }
  .group { font-size: 10.5px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); margin: 6px 0 2px; }
  .res { display: flex; align-items: center; gap: 6px; width: 100%; background: none; border: 1px solid transparent; padding: 2px 6px; text-align: left; color: var(--text); }
  .res.sel { border-color: var(--accent); background: var(--panel-2); }
  .res .name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
  .counts { font: 11.5px var(--mono); color: var(--muted); }
  img { height: 16px; width: auto; vertical-align: middle; }
  .detail { display: flex; flex-direction: column; gap: 10px; }
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; }
  h3 { margin: 0; font-size: 15px; display: flex; align-items: center; gap: 6px; }
  h4 { margin: 0 0 6px; font-size: 13px; }
  .charts, .books { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 10px; }
  table { width: 100%; border-collapse: collapse; font-size: 12.5px; }
  /* Numbers are right-aligned, and so are their headers. */
  th.num { text-align: right; }
  th { text-align: left; color: var(--muted); font-weight: 400; border-bottom: 1px solid var(--line); padding: 2px 6px; }
  td { padding: 2px 6px; border-bottom: 1px solid color-mix(in srgb, var(--line) 50%, transparent); }
  .num { text-align: right; font-variant-numeric: tabular-nums; font-family: var(--mono); }
  tr.mine td { color: var(--accent); }
  tr.inactive td { opacity: 0.55; }
  .sell { color: #ef8a80; }
  .buy { color: #7fd4a0; }
  .link { background: none; border: none; padding: 0; color: var(--text); cursor: pointer; font: inherit; display: inline-flex; align-items: center; gap: 4px; }
  .link:hover { color: var(--accent); }
  @media (max-width: 860px) { .panes { grid-template-columns: 1fr; } }
</style>
