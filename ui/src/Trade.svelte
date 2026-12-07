<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import type { ConsoleEvent } from './api';
  import { resourceName } from './fishbowl/objectInfo';

  // One trade by hand, shown with what it costs before it is sent: a deal on someone's order, a new order, or a
  // change to one of yours. It runs Game.market.* in the console (the server has no other way); the game's answer
  // arrives as a console line "[STILLSUIT market] …", which is shown here when the console is connected.
  export type Order = { _id: string; shard?: string; type: 'buy' | 'sell'; price: number; remainingAmount: number; roomName?: string; resourceType: string };
  export type Action =
    | { kind: 'deal'; order: Order }
    | { kind: 'create'; buy: boolean; resource: string; price: number | null }
    | { kind: 'change_price' | 'extend' | 'cancel'; order: Order };

  let { profile, shard, action, credits, rooms, onclose, ondone }: {
    profile: string; shard: string | null; action: Action; credits: number | null; rooms: string[];
    onclose: () => void; ondone: () => void;
  } = $props();

  const FEE = 0.05;
  const init = (() => {
    const a = action;
    if (a.kind === 'deal') return { amount: Math.min(a.order.remainingAmount, 1000), price: a.order.price };
    if (a.kind === 'create') return { amount: 1000, price: a.price ?? 1 };
    if (a.kind === 'change_price') return { amount: 0, price: a.order.price };
    return { amount: 1000, price: a.order.price };
  })();
  let amount = $state(init.amount);
  let price = $state(init.price);
  // The own room nearest to the order (the cheapest to send from), else the first.
  let room = $state(untrack(() => {
    const target = action.kind === 'deal' && action.order.roomName ? xy(action.order.roomName) : null;
    const dist = (r: string) => {
      const a = xy(r);
      return a && target ? Math.max(Math.abs(a.x - target.x), Math.abs(a.y - target.y)) : 0;
    };
    return [...rooms].sort((a, b) => dist(a) - dist(b))[0] ?? '';
  }));
  let sending = $state(false);
  /** Sent once: no second send from the same panel. */
  let sent = $state(false);
  let answer = $state<{ text: string; ok: boolean } | null>(null);
  let error = $state('');

  const resource = $derived(action.kind === 'create' ? action.resource : action.order.resourceType);
  const needsRoom = $derived(resource !== 'token' && (action.kind === 'deal' || action.kind === 'create'));
  const c = (v: number) => v.toLocaleString(undefined, { maximumFractionDigits: 3 });
  const p = (v: number) => v.toLocaleString(undefined, { minimumFractionDigits: 3, maximumFractionDigits: 3 });

  // Room coordinates, for the energy a terminal spends to send (Game.market.calcTransactionCost; the game counts
  // around the world's edges, so far apart rooms may cost a little less than shown).
  function xy(name: string): { x: number; y: number } | null {
    const m = /^([WE])(\d+)([NS])(\d+)$/.exec(name);
    if (!m) return null;
    return { x: m[1] === 'W' ? -Number(m[2]) - 1 : Number(m[2]), y: m[3] === 'N' ? -Number(m[4]) - 1 : Number(m[4]) };
  }
  /** Rooms between the chosen terminal and the order's room, if both are known. */
  const distance = $derived.by(() => {
    if (action.kind !== 'deal' || !room || !action.order.roomName) return null;
    const a = xy(room);
    const b = xy(action.order.roomName);
    return a && b ? Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y)) : null;
  });
  const sendCost = (n: number) => (distance == null ? 0 : Math.ceil(n * (1 - Math.exp(-distance / 30))));
  const energy = $derived(distance == null || amount <= 0 ? null : sendCost(amount));

  // What the chosen terminal holds, read when the room changes (one room-objects request, no market request).
  type Terminal = { store: Record<string, number>; cooldown: number };
  let stock = $state<Terminal | null>(null);
  let stockState = $state<'' | 'loading' | 'none' | 'error'>('');
  let stockSeq = 0;
  $effect(() => {
    const r = room;
    const sh = action.kind === 'create' ? shard : (action.order.shard ?? shard);
    if (!needsRoom || !/^[WE]\d+[NS]\d+$/.test(r)) {
      stock = null;
      stockState = '';
      return;
    }
    const seq = ++stockSeq;
    stockState = 'loading';
    const t = setTimeout(async () => {
      try {
        const v = await invoke<Terminal | null>('market_terminal', { name: profile, shard: sh, room: r });
        if (seq !== stockSeq) return;
        stock = v;
        stockState = v ? '' : 'none';
        untrack(() => {
          // Selling: no more than this terminal can give.
          if (v && selling && sellMax != null) amount = Math.max(0, Math.min(amount > 0 ? amount : init.amount, sellMax));
        });
      } catch {
        if (seq === stockSeq) {
          stock = null;
          stockState = 'error';
        }
      }
    }, 300);
    return () => clearTimeout(t);
  });
  /** A deal that gives the resource away (on a buy order). */
  const selling = $derived(action.kind === 'deal' && action.order.type === 'buy');
  const have = $derived(stock ? (stock.store[resource] ?? 0) : null);
  const haveEnergy = $derived(stock ? (stock.store.energy ?? 0) : null);
  /** The most a sell deal can give from this terminal: the order's rest, what it holds, and for energy also what
   *  sending it costs. */
  const sellMax = $derived.by(() => {
    if (action.kind !== 'deal' || !selling || have == null) return null;
    let m = Math.min(action.order.remainingAmount, have);
    if (resource === 'energy') {
      m = Math.min(m, Math.floor(have / (2 - Math.exp(-(distance ?? 0) / 30))));
      while (m > 0 && m + sendCost(m) > have) m--;
    }
    return Math.max(0, m);
  });
  const needEnergy = $derived(action.kind === 'deal' && energy != null ? energy + (resource === 'energy' && selling ? amount : 0) : null);
  const lowEnergy = $derived(haveEnergy != null && needEnergy != null && needEnergy > haveEnergy);

  // What the trade does to the credits (positive: you get them).
  const delta = $derived.by(() => {
    const a = action;
    if (a.kind === 'deal') return (a.order.type === 'sell' ? -1 : 1) * a.order.price * amount;
    if (a.kind === 'create') return -FEE * price * amount;
    if (a.kind === 'extend') return -FEE * a.order.price * amount;
    if (a.kind === 'change_price') return price > a.order.price ? -FEE * (price - a.order.price) * a.order.remainingAmount : 0;
    return 0;
  });
  const valid = $derived.by(() => {
    if (action.kind === 'cancel') return true;
    if (action.kind !== 'change_price' && (!Number.isInteger(amount) || amount < 1)) return false;
    if (action.kind === 'deal' && amount > action.order.remainingAmount) return false;
    if (sellMax != null && amount > sellMax) return false;
    if (lowEnergy) return false;
    if ((action.kind === 'create' || action.kind === 'change_price') && !(price > 0)) return false;
    if (needsRoom && !room) return false;
    return true;
  });
  const short = $derived(credits != null && delta < 0 && credits + delta < 0);

  const title = $derived.by(() => {
    const a = action;
    if (a.kind === 'deal') return `${a.order.type === 'sell' ? 'Buy' : 'Sell'} ${resourceName(resource)}`;
    if (a.kind === 'create') return `New ${a.buy ? 'buy' : 'sell'} order: ${resourceName(resource)}`;
    if (a.kind === 'change_price') return `New price for your ${a.order.type} order`;
    if (a.kind === 'extend') return `More for your ${a.order.type} order`;
    return `Cancel your ${a.order.type} order`;
  });
  const button = $derived.by(() => {
    const a = action;
    if (a.kind === 'deal') return `${a.order.type === 'sell' ? 'Buy' : 'Sell'} ${c(amount)} for ${c(Math.abs(delta))} credits`;
    if (a.kind === 'create') return `Place the order (fee ${c(-delta)} credits)`;
    if (a.kind === 'change_price') return delta ? `Change the price (fee ${c(-delta)} credits)` : 'Change the price';
    if (a.kind === 'extend') return `Add ${c(amount)} (fee ${c(-delta)} credits)`;
    return 'Cancel the order';
  });

  let unlisten: UnlistenFn | undefined;
  let waitTimer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => {
    unlisten?.();
    clearTimeout(waitTimer);
  });

  async function send() {
    if (!valid || sending || sent) return;
    sending = true;
    error = '';
    answer = null;
    const a = action;
    const r = needsRoom ? room : null;
    const trade =
      a.kind === 'deal' ? { kind: 'deal', order: a.order._id, amount, room: r }
      : a.kind === 'create' ? { kind: 'create', buy: a.buy, resource, price, amount, room: r }
      : a.kind === 'change_price' ? { kind: 'change_price', order: a.order._id, price }
      : a.kind === 'extend' ? { kind: 'extend', order: a.order._id, add: amount }
      : { kind: 'cancel', order: a.order._id };
    // Orders live on a shard: act there.
    const on = a.kind === 'create' ? shard : (a.order.shard ?? shard);
    unlisten?.();
    unlisten = await listen<ConsoleEvent>('console', (e) => {
      if (e.payload.profile !== profile || e.payload.event.kind !== 'result') return;
      const line = e.payload.event.lines.find((l) => l.includes('[STILLSUIT market]'));
      if (!line) return;
      const text = line.replace(/^.*\[STILLSUIT market\]\s*/, '');
      answer = { text, ok: /: OK$/.test(text) };
      clearTimeout(waitTimer);
      unlisten?.();
      unlisten = undefined;
      ondone();
    });
    try {
      await invoke('market_trade', { name: profile, shard: on, trade });
      sent = true;
      answer = { text: 'Sent; waiting for the game’s answer…', ok: true };
      waitTimer = setTimeout(() => {
        unlisten?.();
        unlisten = undefined;
        answer = { text: 'Sent. The game’s answer shows in the console (Control tab), as “[STILLSUIT market] …”.', ok: true };
        ondone();
      }, 15_000);
    } catch (e) {
      error = String(e);
      unlisten?.();
      unlisten = undefined;
    } finally {
      sending = false;
    }
  }
</script>

<section class="trade" aria-label={title}>
  <div class="top"><h4>{title}</h4><button class="x" onclick={onclose} aria-label="Close">×</button></div>

  {#if action.kind === 'deal'}
    <p class="small muted">
      {action.order.type === 'sell' ? 'Sell' : 'Buy'} order at <b>{p(action.order.price)}</b>, {c(action.order.remainingAmount)} left{action.order.roomName ? `, in ${action.order.roomName}` : ''}.
    </p>
  {:else if action.kind !== 'create'}
    <p class="small muted">At {p(action.order.price)}, {c(action.order.remainingAmount)} left{action.order.roomName ? `, in ${action.order.roomName}` : ''}{action.order.shard ? ` (${action.order.shard})` : ''}.</p>
  {/if}

  {#if action.kind !== 'cancel'}
    <div class="fields">
      {#if action.kind === 'create' || action.kind === 'change_price'}
        <label>Price <input type="number" min="0.001" step="0.001" bind:value={price} /></label>
      {/if}
      {#if action.kind !== 'change_price'}
        <label>{action.kind === 'extend' ? 'Add' : 'Amount'} <input type="number" min="1" step="1" max={action.kind === 'deal' ? (sellMax ?? action.order.remainingAmount) : undefined} bind:value={amount} /></label>
        {#if action.kind === 'deal'}<button class="small-btn" onclick={() => (amount = action.kind === 'deal' ? (sellMax ?? action.order.remainingAmount) : amount)} title={selling ? 'As much as the order takes and the terminal holds' : 'All the order has'}>All</button>{/if}
      {/if}
      {#if needsRoom}
        <label>{action.kind === 'deal' ? 'Terminal in' : 'Room'}
          {#if rooms.length}
            <select bind:value={room}>{#each rooms as r (r)}<option value={r}>{r}</option>{/each}</select>
          {:else}
            <input bind:value={room} placeholder="W1N1" class="mono" />
          {/if}
        </label>
      {/if}
    </div>
  {/if}

  {#if needsRoom && room}
    <p class="small muted">
      {#if stockState === 'loading'}Reading the terminal in {room}…
      {:else if stockState === 'none'}<span class="fail">No terminal of yours in {room}.</span>
      {:else if stockState === 'error'}Could not read the terminal in {room}.
      {:else if stock}Terminal in {room}: <b>{c(have ?? 0)}</b> {resourceName(resource)}{resource !== 'energy' ? `, ${c(haveEnergy ?? 0)} energy` : ''}{stock.cooldown ? `; can send again in ${stock.cooldown} ticks` : ''}.{/if}
    </p>
  {/if}

  <dl>
    {#if action.kind === 'deal'}
      <dt>{action.order.type === 'sell' ? 'You pay' : 'You get'}</dt><dd>{c(Math.abs(delta))} credits</dd>
      {#if energy != null}<dt>Energy to send</dt><dd>about {c(energy)}, from the terminal in {room}</dd>{/if}
    {:else if delta}
      <dt>Fee</dt><dd>{c(-delta)} credits (5 %)</dd>
    {/if}
    {#if credits != null && delta}<dt>Credits after</dt><dd class:fail={short}>{c(credits + delta)}</dd>{/if}
  </dl>
  {#if action.kind === 'deal'}<p class="small muted">The order may be gone or smaller by the time the game acts; then nothing is traded.</p>{/if}
  {#if action.kind === 'cancel'}<p class="small muted">What is left of the order is taken off the market; fees paid are not returned.</p>{/if}

  {#if error}<p class="fail small">{error}</p>{/if}
  {#if answer}<p class="small" class:ok={answer.ok && sent} class:fail={!answer.ok}>{answer.text}</p>{/if}
  <div class="row">
    {#if sent}
      <button onclick={onclose}>Close</button>
    {:else}
      <button class="primary" onclick={send} disabled={!valid || sending || short}>{sending ? 'Sending…' : button}</button>
      <button onclick={onclose}>Cancel</button>
    {/if}
  </div>
  {#if short}<p class="fail small">Not enough credits.</p>{/if}
  {#if sellMax != null && amount > sellMax}<p class="fail small">The terminal can give at most {c(sellMax)}{resource === 'energy' ? ' (sending costs energy too)' : ''}.</p>{/if}
  {#if lowEnergy}<p class="fail small">Not enough energy in the terminal to send: needs {c(needEnergy ?? 0)}.</p>{/if}
</section>

<style>
  .trade { border: 1px solid var(--warn); border-radius: 8px; padding: 8px 10px; background: var(--panel); display: flex; flex-direction: column; gap: 6px; }
  .top { display: flex; justify-content: space-between; align-items: center; }
  h4 { margin: 0; font-size: 14px; }
  .x { background: none; border: none; color: var(--muted); font-size: 18px; cursor: pointer; padding: 0 4px; }
  .small { font-size: 12.5px; margin: 0; }
  .fields { display: flex; gap: 10px; flex-wrap: wrap; align-items: end; }
  label { display: flex; flex-direction: column; gap: 2px; font-size: 12px; color: var(--muted); }
  input { width: 130px; font-family: var(--mono); }
  .small-btn { padding: 3px 8px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 2px 12px; margin: 0; font-size: 13px; }
  dt { color: var(--muted); }
  dd { margin: 0; font-family: var(--mono); }
  .row { display: flex; gap: 8px; }
  .mono { font-family: var(--mono); }
</style>
