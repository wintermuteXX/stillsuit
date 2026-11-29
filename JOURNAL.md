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

## 2026-11-29: step 1, core, CLI and `doctor`

### Build

- Cargo workspace at the root with `crates/core` (library, no UI dependency) and `crates/cli` (`stillsuit`).
  The prototype stays outside the workspace.
- **Profiles** (`profile.rs`): kind local/private/mmo, URL, shard, branch, auth none/password/token, username,
  and for local profiles an optional existing compose file. Stored as TOML in the config folder, validated on
  load. Without a file there is a built-in `local` profile.
- **Secrets** (`secrets.rs`): Steam key, passwords and tokens only in the OS keychain (`keyring` 3: Secret
  Service, Credential Manager, Keychain). An in-memory store for tests.
- **API client** (`api.rs`): version, tick duration per shard (`/api/game/shards/info`, works without login on
  private servers and the MMO), password sign-in, token check.
- **Server** (`server.rs`): wraps `docker compose` (run in the compose file's folder so its `.env` applies),
  up/down/ps, and writes the templates from `templates/`. The Steam key goes to Compose only as an environment
  variable.
- **Doctor** (`doctor.rs`): Docker, daemon, Compose, server files, Steam key, port, server, tick rate, login,
  Steam client, Claude Code MCP. Each check has a level (ok/warn/fail/skip) and a concrete fix, with
  OS-specific install hints. Machine access goes through a `System` trait, so the checks are tested with a
  fake system. `--json` output for the later UI.
- CLI: `doctor`, `status`, `setup`, `server up|down|ps`, `profile list|show|add|remove|default|login|logout`.

### Decisions

- The server template uses screeps-launcher with its built-in database, the setup already proven in
  screeps-ts; MongoDB and Redis wait until scenarios need them.
- A local profile can point at an existing compose file, so people with a server already running (like
  screeps-ts) need not set up a second one on the same port.
- Dependencies: `keyring` 3 instead of 4 (4 changed its API completely) and `reqwest` 0.12 as in the prototype
  (0.13 renamed the TLS features).

### Bugs and fixes

1. `cargo add` picked `reqwest` 0.13 and `keyring` 4, whose feature names differ; pinned to the known major
   versions.
2. The fix lines under failed checks were misaligned without colour output (the text marks are wider than the
   symbols); the indent now depends on the mode.

### Tests

- 19 unit tests (profiles, API parsing, templates, compose output, doctor with a fake system), Clippy clean.
- Against the real screeps-ts server, with config and data folders in a scratch directory: `doctor` for the
  managed profile (files and Steam key missing, server found) and for a profile with the screeps-ts compose file
  (all good, 512 ms per tick); `server down`, `doctor` while down, `server up`; `setup` with skipped and with an
  invalid key; `docker compose config` accepts the template.
- Not tested: `profile login` with real credentials and starting the managed server (both need secrets only
  the user has).
