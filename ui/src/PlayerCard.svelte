<script lang="ts">
  import type { Player } from './api';
  import { INVADER } from './mapView';

  // The card of the player searched for on the world map: their rooms here and on other shards.
  let { player, shard, shards, badgeUrl, color, onroom, onall, onshard, onclose }: {
    player: Player;
    /** The shard on the map; none on servers without shards. */
    shard: string | null;
    /** The shards the map can change to. */
    shards: string[];
    /** None in the browser preview. */
    badgeUrl: ((user: string) => string) | null;
    color: string;
    onroom: (room: string) => void;
    /** Show all their rooms on this shard. */
    onall: () => void;
    onshard: (shard: string) => void;
    onclose: () => void;
  } = $props();
  const here = $derived(player.places.find((p) => p.shard === shard));
  const others = $derived(player.places.filter((p) => p.shard !== shard));
  const many = (n: number) => `${n} room${n === 1 ? '' : 's'}`;
  const count = (p: { owned: string[]; reserved: string[] }) => [p.owned.length ? many(p.owned.length) : '', p.reserved.length ? `${p.reserved.length} reserved` : ''].filter(Boolean).join(', ');
</script>

<div class="player">
  <div class="top">
    {#if badgeUrl && player.name !== INVADER}<img src={badgeUrl(player.name)} alt="" width="26" height="26" />{:else}<i style:background={color}></i>{/if}
    <b>{player.name}</b>
    {#if player.gcl}<span class="muted">GCL {player.gcl}</span>{/if}
    <button class="x" onclick={onclose} aria-label="Close">×</button>
  </div>
  {#if here}
    <div class="line"><span>{count(here)}{shard ? ` on ${shard}` : ''}</span><button class="link" onclick={onall}>Show all</button></div>
    <div class="rooms">
      {#each here.owned as r (r)}<button onclick={() => onroom(r)}>{r}</button>{/each}
      {#each here.reserved as r (r)}<button class="reserved" title="Reserved" onclick={() => onroom(r)}>{r}</button>{/each}
    </div>
  {:else}<p class="muted">No rooms {shard ? `on ${shard}` : 'on this server'}.</p>{/if}
  {#each others as p (p.shard)}
    <div class="line"><span>{count(p)} on {p.shard}</span>
      {#if p.shard && shards.includes(p.shard)}<button class="link" onclick={() => onshard(p.shard!)}>Go there</button>{/if}</div>
  {/each}
</div>

<style>
  p { margin: 0; }
  .player { position: absolute; z-index: 1; left: 10px; top: 44px; width: 250px; max-height: calc(100% - 60px); display: flex; flex-direction: column; gap: 6px; padding: 8px 10px;
    background: rgba(23, 25, 29, 0.95); color: #e8e8ea; border: 1px solid var(--line); border-radius: 8px; font-size: 13px; }
  .top { display: flex; align-items: center; gap: 8px; }
  .top b { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 15px; }
  .top .muted { flex: none; font-size: 12px; }
  .top i { flex: none; width: 14px; height: 14px; border-radius: 50%; }
  .x { margin-left: auto; background: none; border: none; color: var(--muted); font-size: 18px; cursor: pointer; padding: 0 4px; }
  .line { display: flex; justify-content: space-between; gap: 10px; }
  .link { flex: none; background: none; border: none; padding: 0; color: #f0b43c; cursor: pointer; }
  .link:hover { text-decoration: underline; }
  .rooms { display: flex; flex-wrap: wrap; gap: 4px; min-height: 0; overflow-y: auto; }
  .rooms button { padding: 1px 6px; font: 12px var(--mono); }
  .rooms .reserved { border-style: dashed; opacity: 0.75; }
</style>
