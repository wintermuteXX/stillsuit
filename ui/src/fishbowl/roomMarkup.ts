/** The room view's elements, found by their `data-rv`. */
export const MARKUP = `
  <div class="rv-stage" data-rv="stage"></div>
  <div class="rv-veil" data-rv="veil"></div>
  <button class="edge" data-rv="edge-north" aria-label="Room to the north">▲</button>
  <button class="edge" data-rv="edge-east" aria-label="Room to the east">▶</button>
  <button class="edge" data-rv="edge-south" aria-label="Room to the south">▼</button>
  <button class="edge" data-rv="edge-west" aria-label="Room to the west">◀</button>
  <div class="hud" data-rv="hud">
    <div class="room">
      <span class="rv-shard" data-rv="shard" hidden><i data-rv="shard-dot"></i><span data-rv="shard-name"></span></span>
      <form data-rv="goto"><input data-rv="room" aria-label="Room name" spellcheck="false" autocomplete="off" /></form>
      <span data-rv="lockmark" hidden title="Locked">🔒</span>
      <button data-rv="gobtn" class="icon" title="Jump to a room: type its name (G)" aria-label="Jump to a room">➜</button>
      <button data-rv="bookmark" class="icon" title="Bookmark this room (B)" aria-pressed="false">☆</button>
      <span class="spacer"></span>
      <button data-rv="full" class="icon-btn" title="Fullscreen (F)">⛶</button>
      <button data-rv="home" class="home" title="Back to the STILLSUIT window (S)">STILLSUIT</button>
    </div>
    <div data-rv="reason" class="muted reason"></div>
    <div data-rv="ticks" class="ticks" title="A test plays on this server: its own ticks, as in its log and the highscores, and the server's game tick (Game.time), which goes on from run to run" hidden></div>
    <div class="grp">
      <div class="glabel">Fishbowl</div>
      <div class="controls">
        <button data-rv="autopilot" class="switch" role="switch" aria-checked="true" title="Fishbowl: pick rooms by itself (A)"><i></i><span>On</span></button>
        <select data-rv="preset" class="preset" aria-label="What the fishbowl looks for" title="What the fishbowl looks for (Settings → Rooms has the details)">
          <option value="balanced">balanced</option><option value="combat">combat</option><option value="empire">empire</option>
          <option value="growth">growth</option><option value="tour">tour</option><option value="custom">custom</option>
        </select>
      </div>
    </div>
    <div class="grp">
      <div class="glabel">Navigation</div>
      <div class="controls">
        <select data-rv="picker" class="picker" aria-label="Jump to a room"></select>
        <button data-rv="mapbtn" title="Map (M)" aria-pressed="false">Map</button>
        <button data-rv="lock" title="Stay in this room (L)" aria-pressed="false">Lock</button>
      </div>
    </div>
    <div class="grp">
      <div class="glabel">View</div>
      <div class="controls">
        <span class="zoom" role="group" aria-label="Zoom">
          <button data-rv="zoomout" title="Zoom out (-)" aria-label="Zoom out">−</button>
          <button data-rv="zoomfit" title="Show the whole room (0)">1×</button>
          <button data-rv="zoomin" title="Zoom in (+, or the mouse wheel; drag to move)" aria-label="Zoom in">+</button>
        </span>
        <button data-rv="visbtn" title="Your bot's RoomVisuals (V)" aria-pressed="true">Visuals</button>
        <button data-rv="biobtn" title="Creep personalities on the creep and tombstone cards (P)" aria-pressed="true">Bios</button>
        <button data-rv="debugbtn" title="Frame rate (D)" aria-pressed="false">fps</button>
      </div>
    </div>
    <div class="map" data-rv="map" hidden></div>
    <div class="debug" data-rv="debug" hidden></div>
    <div class="error" data-rv="error"></div>
  </div>
  <canvas class="rv-visuals" data-rv="visuals"></canvas>
  <div class="tile-mark" data-rv="mark" hidden></div>
  <aside class="info rv-info" data-rv="info" hidden aria-live="polite"></aside>
  <div class="toast rv-toast" data-rv="toast" role="status" hidden></div>`;
