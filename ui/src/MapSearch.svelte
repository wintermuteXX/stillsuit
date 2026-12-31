<script lang="ts">
  // The world map's search field: a room's name, or a player's. Players on the part of the map read so far are
  // suggested while typing; any other name is asked from the server.
  import { hits, type Hit, type Known } from './mapSearch';

  let { known, busy, disabled, onopen, onroom, onplayer }: {
    known: Known[];
    /** A player is being asked for. */
    busy: boolean;
    disabled: boolean;
    /** The field was entered: the known players are needed from now on. */
    onopen: () => void;
    onroom: (room: string) => void;
    onplayer: (name: string) => void;
  } = $props();

  let text = $state('');
  let open = $state(false);
  let at = $state(0);
  const list = $derived(hits(text, known));
  const pick = $derived(Math.min(at, list.length - 1));

  function take(h: Hit | undefined) {
    if (!h || busy) return;
    open = false;
    text = h.kind === 'room' ? h.room : h.name;
    if (h.kind === 'room') onroom(h.room);
    else onplayer(h.name);
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!open) open = true;
      else if (list.length) at = (pick + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length;
    } else if (e.key === 'Escape') open = false;
  }
  const count = (n: number, r: number) => [n ? `${n} room${n === 1 ? '' : 's'}` : '', r ? `${r} reserved` : ''].filter(Boolean).join(', ');
</script>

<form class="search" role="search" onsubmit={(e) => { e.preventDefault(); take(list[pick]); }}>
  <input bind:value={text} {disabled} placeholder="Find a player or room" aria-label="Find a player or room" autocomplete="off" spellcheck="false"
    role="combobox" aria-expanded={open && list.length > 0} aria-controls="map-hits" aria-activedescendant={open && list.length ? `map-hit-${pick}` : undefined}
    onfocus={() => { open = true; onopen(); }} onblur={() => (open = false)} oninput={() => { open = true; at = 0; onopen(); }} onkeydown={key} />
  <button type="submit" disabled={disabled || busy || !list.length}>{busy ? 'Asking…' : 'Find'}</button>
  {#if open && list.length}
    <ul id="map-hits" role="listbox" aria-label="Players and rooms">
      {#each list as h, i (`${h.kind}|${h.kind === 'room' ? h.room : h.name}`)}
        <!-- Pressing keeps the field's focus, else the list would close before the click. -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li id="map-hit-{i}" role="option" aria-selected={i === pick} class:on={i === pick} onmousedown={(e) => e.preventDefault()} onmouseenter={() => (at = i)} onclick={() => take(h)}>
          {#if h.kind === 'room'}<span class="mono">{h.room}</span><span class="muted">Go to this room</span>
          {:else if h.kind === 'player'}<span class="name">{h.name}</span><span class="muted">{count(h.rooms, h.reserved)}</span>
          {:else}<span class="name">{h.name}</span><span class="muted">Ask the server</span>{/if}
        </li>
      {/each}
    </ul>
  {/if}
</form>

<style>
  .search { position: relative; display: flex; gap: 4px; }
  input { width: 210px; }
  ul { position: absolute; z-index: 20; top: calc(100% + 4px); left: 0; min-width: 320px; margin: 0; padding: 4px; list-style: none;
    background: var(--panel-2); border: 1px solid var(--line); border-radius: 8px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35); font-size: 13px; }
  li { display: flex; justify-content: space-between; gap: 16px; padding: 5px 9px; border-radius: 5px; cursor: pointer; }
  li.on { background: color-mix(in srgb, var(--accent) 18%, transparent); }
  li .muted { flex: none; font-size: 12px; }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mono { font-family: var(--mono); }
</style>
