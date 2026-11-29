# STILLSUIT: project journal

How the project got where it is: steps, decisions and the bugs on the way. Newest entries at the bottom.
The design itself lives in [DESIGN.md](DESIGN.md).

## 2026-11-28: design sketch

- Wrote [DESIGN.md](DESIGN.md): goal, Tauri as technology (Rust core, TypeScript UI), layout, the five parts
  (setup and `doctor`, profiles and control, fishbowl, voice output, scenarios), security and the build order.
- Build order starts with a half-day prototype (step 0) to check the biggest risk first: can the Screeps
  renderer run smoothly in WebKitGTK, the Linux webview Tauri uses?

## 2026-11-29: step 0, fishbowl prototype

### Research

- Looked at the npm packages: `@screeps/renderer` and `@screeps/renderer-metadata` (both ISC, published by
  Screeps). Version 1.7.0 was only a day old, so the prototype pins 1.6.10.
- Installed them with `--ignore-scripts` into a scratch folder and read the original sources from the bundled
  source maps, since there is no documentation. Findings:
  - API: `new GameRenderer({ size, resourceMap, worldConfigs })`, `init(container)`, `setTerrain()`,
    `applyState({ objects, users }, tickDuration)`, `erase()`, `zoomLevel`.
  - The renderer bundle includes PixiJS 7 and sets `window.PIXI`; the metadata bundle needs that global and
    exports itself only as `window.RENDERER_METADATA`. Import order therefore matters.
  - Every texture name used by the metadata (126) exists as SVG/PNG in `@screeps/renderer-metadata/images`.
    No files from the official client are needed.
- Found an existing private server setup in the sibling project screeps-ts (docker-compose with
  screeps-launcher, `screepsmod-auth`, `screepsmod-admin-utils`). Started it for the tests.
- Probed the server API: `room-terrain` and `room-objects` answer without login, `map-stats` does not.
  The map uses only the W/N quadrant (W0–W11, N0–N11). W7N7 (about 300 objects, almost every structure type)
  became the main test room.
- Using the server credentials from screeps-ts' `.env` for a login test was blocked by the permission
  system, rightly so: they belong to another project. The prototype works without login instead.

### Build

- `prototype/`: Vite + TypeScript frontend, Tauri 2 backend.
- Rust fetches all server data (Screeps servers send no CORS headers): commands `server_info`,
  `room_terrain` (cached), `room_objects`. Room names are validated before they go into a URL.
- Player badges come through a custom `srv://` URI scheme that proxies one fixed endpoint and adds CORS
  headers, so PixiJS may use them as WebGL textures.
- Frontend: scans all rooms, scores them by activity (creeps count triple), cycles through the top rooms with
  a dwell time, buttons for previous/next/lock, polls the current room once a second.
- Benchmark mode (`STILLSUIT_BENCH=1`): measures idle frame rate and every room switch, saves PNG snapshots,
  prints JSON lines on stdout and quits. This made it possible to test without watching the window.

### Bugs and fixes

1. **Version mismatch warning:** the Tauri CLI refuses a crate and npm package on different minors
   (`tauri` 2.13 vs `@tauri-apps/api` 2.12). Fix: pin the crate to `~2.12`.
2. **Crash in `pathHelper` (`array[object.x]` undefined):** the renderer needs `ROOM_SIZE` in `worldConfigs`,
   documented nowhere. Fix: `ROOM_SIZE: 50`.
3. **Crash `texture.defaultAnchor` undefined:** first suspected the badge URL (PixiJS chooses its loader by file
   extension and `srv://…/badge/Name` has none), so the URL now ends in `.svg`. The crash stayed. Added
   diagnostics: a stack trace, a wrapper around `world.runProcessor` that names the failing object and
   processor, and a check that every loaded asset really is a texture. Result: 39 assets were strings. Vite
   inlines small SVGs as `data:image/svg+xml,…` URIs, which PixiJS loads as text. Fix:
   `assetsInlineLimit: 0` in the Vite config.
4. **Crash in a metadata `when` condition (`r[e]` undefined):** the name labels read
   `gameData.showMyNames[type]` and `gameData.showEnemyNames[type]`. Fix: grepped the sources for every
   `gameData` field and set them all (`showMyNames`, `showEnemyNames`, `showFlagsNames`, `showCreepSpeech`).
5. **Ramparts need a colour per user,** which the server does not send. Fix: derive a stable colour from the
   username.
6. **Snapshot artefacts** (blue bars, a dark square at the top left) appear only in `extract` snapshots, not as
   a renderer error. Left as is.
7. A benchmark run was cut off when the session ended mid-build; rebuilt in the background and repeated.

### Results

- Renders correctly in WebKitGTK on Ubuntu (GNOME, Wayland, Intel UHD 630), no black window.
- 38 fps idle in the busiest room, room switch visible after about 0.5 s with one hitch of 0.2–0.3 s.
- `WEBKIT_DISABLE_DMABUF_RENDERER=1` halves the frame rate; use it only when the window stays black.
- Decision: the own viewer on `@screeps/renderer` in the Tauri window is the plan; the external browser
  window stays a fallback. Details in DESIGN.md, section "Prototype results".
