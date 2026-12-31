<script lang="ts">
  import { DENSITY, MINERAL_COLOR } from './mapDraw';
  import { INVADER, kindOf, type Info, type MapRoom } from './mapView';
  import type { RoomFacts } from './roomFacts.svelte';

  // The card of the world map: what is known of the room under the mouse, or of the clicked one (`pinned`).
  let { room, detail, info, profile, facts, tooFar, pinned, badgeUrl, ownerColor, onclose, onshow, onplayer }: {
    room: string;
    /** None while the map has not read the room yet. */
    detail: MapRoom | undefined;
    info: Info;
    profile: string;
    facts: RoomFacts;
    /** Too much in view to read the owners. */
    tooFar: boolean;
    pinned: boolean;
    /** None in the browser preview. */
    badgeUrl: ((user: string) => string) | null;
    ownerColor: (name: string) => string;
    onclose: () => void;
    /** Find all rooms of a player. */
    onplayer: (name: string) => void;
    onshow?: (profile: string, room: string, shard: string | null) => void;
  } = $props();

  // Sources and the owner's rank: asked when the mouse rests on the room for a moment (or it is kept).
  const kind = $derived(kindOf(room));
  const owner = $derived(detail?.owner ?? null);
  const exists = $derived(!!detail?.exists);
  $effect(() => {
    if (!profile || !exists) return;
    const asked = [profile, info.shard, room, owner] as const;
    const t = setTimeout(() => facts.ask(...asked), pinned ? 0 : 350);
    return () => clearTimeout(t);
  });
  const fact = $derived(facts.room(info.shard, room));
  const rank = $derived(owner ? facts.rank(owner) : undefined);
  const place = (n: number | null) => (n == null ? '–' : `#${n.toLocaleString()}`);

  const days = (ms: number) => {
    const d = (ms - Date.now()) / 86_400_000;
    return d >= 1 ? `${Math.round(d)} days` : `${Math.max(1, Math.round(d * 24))} h`;
  };
</script>

<div class="card" class:pinned>
  <div class="top"><b class="mono">{room}</b>{#if kind}<span class="muted small kind">{kind}</span>{/if}{#if pinned}<button class="x" onclick={onclose} aria-label="Close">×</button>{/if}</div>
  {#if detail}
    {#if !detail.exists}<p class="muted">Outside the world.</p>
    {:else}
      {#if detail.owner}
        <div class="owner">
          {#if badgeUrl && detail.owner !== INVADER}<img class="badge" src={badgeUrl(detail.owner)} alt="" width="30" height="30" />{:else}<i class="sdot big" style:background={ownerColor(detail.owner)}></i>{/if}
          <div>
            <p>{#if pinned}<button class="who" title="Show all rooms of {detail.owner}" onclick={() => onplayer(detail!.owner!)}>{detail.owner}</button>{:else}<b>{detail.owner}</b>{/if}{detail.owner === info.username ? ' (you)' : ''} · {detail.level ? `RCL ${detail.level}` : 'reserved'}</p>
            {#if detail.owner === INVADER}
              <p class="small invader">NPC: a stronghold or invader core</p>
            {:else if rank && rank !== 'failed'}
              <p class="small muted" title="This season ({rank.season}): control points (World) and power processed (Power)">World {place(rank.world)} · Power {place(rank.power)}</p>
            {:else if rank !== 'failed'}<p class="small muted">Rank …</p>{/if}
          </div>
        </div>
      {:else if !kind?.includes('ighway')}<p class="muted">No owner.</p>{/if}
      {#if detail.mineral || fact}
        <p class="res">
          {#if fact && fact !== 'failed'}<span>{fact.sources} source{fact.sources === 1 ? '' : 's'}</span>{/if}
          {#if detail.mineral}<span><b style:color={MINERAL_COLOR[detail.mineral]}>{detail.mineral}</b> mineral{detail.density ? `, ${DENSITY[detail.density]} density` : ''}</span>{/if}
          {#if fact && fact !== 'failed' && fact.portals}<span>portal</span>{/if}
        </p>
      {:else if !kind?.includes('ighway')}<p class="small muted">Sources …</p>{/if}
      {#if detail.novice}<p class="zone novice">Novice zone{detail.zone_until ? ` · ${days(detail.zone_until)} left` : ''}</p>{/if}
      {#if detail.respawn}<p class="zone respawn">Respawn zone{detail.zone_until ? ` · ${days(detail.zone_until)} left` : ''}</p>{/if}
      {#if detail.power_enabled}<p class="small muted">Power enabled</p>{/if}
      {#if detail.sign}<p class="sign">“{detail.sign}”{#if detail.sign_by}<span class="muted"> — {detail.sign_by}</span>{/if}</p>{/if}
    {/if}
  {:else}
    <p class="muted small">{tooFar ? 'Zoom in to read the owners here.' : 'Reading…'}</p>
  {/if}
  {#if onshow && pinned && detail?.exists !== false}
    <button class="primary" onclick={() => onshow(profile, room, info.shard)}>Show in the room view</button>
  {/if}
</div>

<style>
  p { margin: 0; }
  .small { font-size: 12.5px; }
  .sdot { width: 9px; height: 9px; border-radius: 50%; display: inline-block; margin-right: 5px; }
  .card { position: absolute; right: 10px; top: 10px; width: 250px; background: rgba(23, 25, 29, 0.95); border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; display: flex; flex-direction: column; gap: 4px; font-size: 13px; pointer-events: none; }
  .card.pinned { pointer-events: auto; border-color: var(--accent); }
  .top { display: flex; justify-content: space-between; align-items: center; }
  .top b { font-size: 15px; color: var(--accent); }
  .x { background: none; border: none; color: var(--muted); font-size: 18px; cursor: pointer; padding: 0 4px; }
  .mono { font-family: var(--mono); }
  .who { background: none; border: none; padding: 0; font-weight: 700; color: inherit; cursor: pointer; text-decoration: underline dotted; text-underline-offset: 3px; }
  .who:hover { color: var(--accent); }
  .zone.novice { color: #4cc38a; }
  .zone.respawn { color: #64b5f6; }
  .kind { margin-left: auto; margin-right: 6px; font-size: 11.5px; }
  .owner { display: flex; gap: 8px; align-items: center; }
  .badge { width: 30px; height: 30px; flex: none; }
  .sdot.big { width: 14px; height: 14px; }
  .invader { color: #e53935; }
  .res { display: flex; gap: 10px; flex-wrap: wrap; }
  .sign { font-style: italic; overflow-wrap: anywhere; }
</style>
