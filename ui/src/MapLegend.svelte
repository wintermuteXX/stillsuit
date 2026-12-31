<script lang="ts">
  import { heatColor } from './heat';
  import { LIVE_COLOR, MINERAL_COLOR } from './mapDraw';
  import type { Shows } from './mapLayers';
  import { INVADER_RED } from './mapView';

  /** `mine`: the colour of your rooms. */
  let { shows, mmo, mine }: { shows: Shows; mmo: boolean; mine: string } = $props();
</script>

<div class="legend small muted">
  {#if shows.owners}
    <span><i class="mine" style:background={mine}></i>yours (white frame)</span>
    <span><i style:background="linear-gradient(90deg, hsl(40 65% 58%), hsl(140 65% 58%), hsl(220 65% 58%), hsl(320 65% 58%))"></i>other players (one colour each)</span>
    <span><i style:background={INVADER_RED}></i>invaders</span>
    <span><i class="dashed"></i>reserved</span>
  {/if}
  {#if shows.zones}
    <span><i style:background="#4cc38a" style:opacity="0.4"></i>novice zone</span>
    <span><i style:background="#64b5f6" style:opacity="0.4"></i>respawn zone</span>
  {/if}
  {#if shows.exits}<span><i class="way"></i>way to the next room</span>{/if}
  {#if shows.sources}<span><i class="round" style:background={LIVE_COLOR.s}></i>source</span>{/if}
  {#if shows.mineralColors}
    <span class="minerals">{#each Object.entries(MINERAL_COLOR) as [m, c] (m)}<b style:color={c}>{m}</b>{/each} stronger colour: denser mineral</span>
  {/if}
  {#if shows.traffic}
    <span><i style:background="linear-gradient(90deg, {heatColor(0)}, {heatColor(0.5)}, {heatColor(1)})"></i>traffic, rarely → often: counted while the rooms are live, since the map was opened</span>
  {/if}
  <span>Zoom in close to see the rooms live: creeps and structures as dots in their player's colour.</span>
  <span>Layers chooses what the map shows. Drag to move, wheel to zoom, click a room to keep its details, double-click to open it in the room view. Owners are read once and kept {mmo ? '12 hours' : '15 minutes'}; Refresh asks again.</span>
</div>

<style>
  .small { font-size: 12.5px; }
  .legend { display: flex; gap: 14px; flex-wrap: wrap; align-items: center; }
  .legend i { display: inline-block; width: 11px; height: 11px; border-radius: 2px; margin-right: 5px; vertical-align: -1px; }
  .legend i.dashed { border: 1px dashed var(--muted); }
  .legend i.round { border-radius: 50%; }
  .legend i.way { height: 3px; width: 13px; vertical-align: 3px; background: #c9ccd1; }
  .minerals { display: inline-flex; gap: 5px; }
  .legend i.mine { box-shadow: inset 0 0 0 1.5px #fff; }
</style>
