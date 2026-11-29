# STILLSUIT: design sketch

**S**creeps **T**elemetry, **I**nsights, **L**ogs, **L**auncher, **S**pectator, **U**nattended **I**ntegration **T**esting.
Like the Fremen stillsuit, it keeps everything around the bot running. CLI: `stillsuit`.

Status (2026-11-29): the step 0 prototype runs (see [Prototype results](#prototype-results-2026-11-29));
steps 1 (core, CLI, `doctor`, server up/down), 2 (tray, control window, live console, deploy), 3 (voice output)
4 (fishbowl) and 5 (scenarios, installers, auto-update) are built; the first release is not out yet.
The path so far is in [JOURNAL.md](JOURNAL.md).

## Goal

A standalone desktop tool for Screeps players, not tied to one bot or one person's setup. It is the
single place to:

- set up and run a local private server (Docker), and check that everything works;
- connect to servers (local, other private servers, the MMO) and deploy code;
- watch the game: status, console, alerts, and a **fishbowl** view that cycles through rooms by itself;
- hear what matters: **voice output** for selected log and game events;
- run repeatable test **scenarios** against foreign bots;
- optionally hook up Claude Code through an MCP server.

Non-goals: a code editor or IDE, a replacement for the bot's own stats dashboard, and shipping any part of
the official client.

## Technology: Tauri

- **Core in Rust** (Tauri backend): profiles, Screeps HTTP API and websocket, Docker control, event bus and
  rules, voice output. Tauri capabilities allow only a fixed list of commands; the UI never runs free shell
  commands.
- **UI in TypeScript with Svelte 5** in the system webview.
- **Sidecars** only where Rust has no good option: Piper for voice, and optionally Node for the steamless
  client.
- **Why Tauri over Electron:** about 10 MB instead of 150, little RAM (always-on tray app, fishbowl on a
  second screen), a cleaner permission model, and system voices from Rust instead of Web Speech.
- **Known risk:** Linux uses WebKitGTK. WebGL there is slower, and Wayland or Nvidia can show black windows
  (workaround `WEBKIT_DISABLE_DMABUF_RENDERER=1`). Windows (WebView2, Chromium) and macOS (WKWebView) are
  expected to be fine. The first prototype checks this (see below).

## Layout

```
stillsuit/
  crates/core       profiles, API + websocket client, event bus, rules, Docker, scenarios
  crates/cli        `stillsuit doctor | setup | server up|down | deploy | scenario run …`
  src-tauri/        Tauri app: tray, windows, commands exposed to the UI
  ui/               TypeScript UI: control, fishbowl, settings
  viewer/           fishbowl room viewer on @screeps/renderer
  templates/        docker-compose and server config templates
  scenarios/        example scenarios (YAML)
  rules/            example voice rules (YAML)
```

The core does not depend on the UI: it is tested without a window, and the CLI works headless.

## Parts

### 1. Setup and `doctor`

- **`stillsuit doctor`** checks everything and shows a traffic light per item with a concrete fix:
  - Docker and Compose
  - free ports
  - the server answers, and its tick rate
  - tokens valid
  - Steam client found (optional)
  - MCP registered (optional)
- **Docker cannot be installed silently on every OS.** The tool detects what is missing, explains it and
  offers to install:
  - Linux: the official script or package repository
  - Windows: `winget` (Docker Desktop)
  - macOS: a download link
- **Private server:** a bundled compose template (screeps-launcher, MongoDB, Redis), filled in by a setup
  wizard with the user's Steam key; mods are selectable.
- **MCP (optional):** a "connect Claude Code" step that registers the Screeps MCP server
  (`claude mcp add …`) and tests it with one call.
- **Secrets** (tokens, Steam key, server password) live in the OS keychain, never in config files.

### 2. Profiles and control

- **Profiles:** local server, other private servers, MMO shards. Each holds the URL, auth and the code branch.
- **Control window:** status tiles (server, tick, bucket, GCL, CPU), the live console, start and stop for
  the server, and deploy, which shows the commit running on each target.
- **Tray:** status and quick actions, plus notifications for alerts.

### 3. Fishbowl

A window or second screen that shows rooms and switches between them by itself.

- **Renderers:**
  1. **Default: own viewer on [`@screeps/renderer`](https://github.com/screeps/renderer)**, the
     client's own PixiJS graphics engine, published for third-party tools. It looks like the original,
     shows only rooms (no menus or editor), and needs no Steam ownership. We build the login, websocket and
     room choice around it. A grid of several rooms is possible later.
  2. **Option: [steamless-client](https://www.npmjs.com/package/screeps-steamless-client)**, the full
     official client in a browser, served from the user's own Steam install (we ship none of it). It needs a
     Node sidecar. Switching rooms works through `location.hash` (`#!/room/<shard>/<room>`) from a wrapper
     page on the same origin.
  - Fallback where the webview cannot keep up: the same pages in an external browser window (app or kiosk
    mode).
- **Choosing rooms** is the real value:
  - Scored by recent events: combat, many creeps, new structures, own rooms and operations.
  - Minimum dwell time, no flicker between two rooms.
  - "Stay here" lock, and manual pick.
- **MMO limits:** websocket room subscriptions are limited, so only a few rooms are watched at a time.
- **Other clients**, for reference:
  - [Screeps3D](https://github.com/thmsndk/Screeps3D) (Unity, 3D)
  - [ricochet1k/screeps-client](https://awesome.ecosyste.ms/projects/github.com%2Fricochet1k%2Fscreeps-client)
    (PixiJS, unmaintained since 2019)
  - [screeps-rs](https://github.com/daboross/screeps-rs) (Rust, unfinished)
  - [screeps-local-visuals](https://lib.rs/crates/screeps-local-visuals) (Rust, still images of rooms)
  - [screepsmod-visualize](https://www.npmjs.com/package/screepsmod-visualize) (simple view through a
    server mod)

  Their licences and maintenance status are not checked yet.

### 4. Voice output

- **Sources** that work for any bot:
  - the user's console websocket;
  - game events: attacks on own rooms, RCL changes, nukes, rooms lost.
- **Rules** per profile (TOML, see `rules/default.toml`):
  - a pattern (regex on log lines) maps to a spoken text with placeholders;
  - each rule has a priority and a cooldown;
  - repeats are merged ("3 attacks in W7N7");
  - quiet hours.
- **Optional structured events:** bots that opt in print `@stillsuit {"type": "...", ...}`, so nobody has to
  parse log text. `say` speaks a text, `stats` with `bucket` fills the bucket tile. screeps-ts would be the first.
- **Voices:**
  - system voices through the system's tools (speech-dispatcher or espeak-ng, SAPI, `say`);
  - better offline voices with Piper as a sidecar (German and English);
  - no cloud voices.

### 5. Scenarios

- **A TOML file per scenario** (see `scenarios/*.toml`):
  - reset the server;
  - place foreign bots in given rooms;
  - upload own code;
  - set the tick rate;
  - watch conditions.
- **Run:** one click or `stillsuit scenario run <file>`.
- **Report:** a timeline, events and errors.
- **Compare:** runs before and after a code change can be put side by side ("did the fix break the
  stronghold?").

## Security

- Secrets only in the OS keychain.
- A fixed allowlist of actions (Tauri capabilities).
- Local servers bind to `127.0.0.1`.
- The steamless client and renderer assets come from the user's own install or npm, never redistributed.

## Order

0. **Prototype (half a day), before anything else:**
   - `@screeps/renderer` in a Tauri window on Linux (WebKitGTK), with one room from the private server.
   - Measure the frame rate when switching rooms.
   - Find out whether the renderer's textures come with the npm packages (`@screeps/renderer-metadata`) or
     only from the client files.
   - If it does not run smoothly, plan with the external-window fallback from the start.
1. **Core, CLI and `doctor`:** profiles, server status, server up and down. *Built.* The server template
   uses screeps-launcher with its built-in database for now; MongoDB and Redis come when a scenario needs
   them. A profile can also point at an existing compose file instead of the managed one.
2. **Tauri shell:** tray, control window, deploy. *Built.* Deploy uploads a profile's code folder (optional build
   command first) and records the git commit per profile. The bucket tile waits for the structured events of
   part 4, since the API has no bucket.
3. **Voice output** on the event bus. *Built,* with two changes to the sketch: rules are TOML (like the profiles),
   and speech runs through the system's speech tools as processes rather than the `tts` crate (no build
   dependencies). Piper is still open.
4. **Fishbowl** with own viewer and room choice; steamless client as an option. *Built* (own viewer, websocket
   feed, chooser with boosts from events and the bot's `focus` event). The steamless client is postponed until
   it can be tested with a Steam install.
5. **Scenarios**, installers for all systems, auto-update. *Scenarios built* (TOML, see `scenarios/`; checks,
   steps, test players, reports and compare). Installers and auto-update *built*: GitHub Actions builds
   installers for all three systems on a version tag, the updater checks signed releases on GitHub. Not
   code-signed for Windows and macOS yet.

## Prototype results (2026-11-29)

Code in [`prototype/`](prototype/README.md). It shows `@screeps/renderer` 1.6.10 in a Tauri 2.12 window, with data from the
local private server, and cycles through the most active rooms.

- **Textures: no client files needed.** All 126 textures the metadata names ship as SVG/PNG in
  `@screeps/renderer-metadata/images`. Both packages are ISC-licensed, maintained by Screeps, and bundle PixiJS 7.
  1.7.0 came out on 2026-11-28; the prototype pins 1.6.10.
- **It renders correctly in WebKitGTK** (Ubuntu, GNOME on Wayland, Intel UHD 630): terrain, swamps, structures,
  creeps, roads, ramparts and badges, no black window.
- **Performance, 1000×1000 window, busiest room (W7N7, 305 objects):**

  | | default | `WEBKIT_DISABLE_DMABUF_RENDERER=1` |
  |---|---|---|
  | idle frame rate | 38 fps (renderer's own count: 46), p95 frame 37 ms | 19 fps, p95 frame 99 ms |
  | room switch until visible | avg 512 ms, max 698 ms | avg 615 ms, max 935 ms |
  | worst frame right after a switch | avg 201 ms, max 331 ms | avg 270 ms, max 488 ms |

  Switching takes about 0.1 s fetching and 0.1–0.2 s building the scene, plus one hitch of 0.2–0.3 s. For a
  fishbowl that changes rooms every few seconds this is fine; hide the hitch with a short fade. The DMABUF
  workaround halves the frame rate, so use it only when the window actually stays black.
- **Decision:** the default renderer works in the Tauri webview on Linux. The external-window fallback stays an
  option, not the plan.

Things the renderer needs that are documented nowhere (found by reading its source maps):

- `worldConfigs`: `metadata` (from `window.RENDERER_METADATA`), `CELL_SIZE: 100`, `ROOM_SIZE: 50`,
  `VIEW_BOX: 5000`, `RENDER_SIZE`, `BADGE_URL` with `%1` for the username, and `gameData` with `player`,
  `showMyNames` / `showEnemyNames` (objects keyed `creeps`, `spawns`), `showFlagsNames`, `showCreepSpeech`.
- `resourceMap`: texture name → URL. Small SVGs must **not** be inlined as `data:` URIs (Vite's default):
  PixiJS then loads them as text and the renderer crashes.
- Users need a `color` (`#rrggbb`); the server sends none.
- Screeps servers send no CORS headers, so all requests go through Rust. Badges come through a custom
  `srv://` scheme that adds CORS headers; the URL must end in `.svg` so PixiJS picks the SVG loader.
- On the private server, `room-terrain` and `room-objects` work without login; `map-stats` and the websocket
  need a token. The prototype polls `room-objects` once a second.

Not covered yet: login and the websocket (live updates on the MMO), Windows and macOS, a frame rate check in a
Chromium webview to see whether 38 fps is WebKitGTK or the renderer itself, and smaller canvas sizes.

## Open questions

- Licence.
- Licences and maintenance status of the steamless client and the other clients (`@screeps/renderer`: ISC,
  maintained).
- How the bot's stats dashboard fits in: a link, an embedded view, or later a port.
