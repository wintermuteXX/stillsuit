# STILLSUIT: design sketch

**S**creeps **T**elemetry, **I**nsights, **L**ogs, **L**auncher, **S**pectator, **U**nattended **I**ntegration **T**esting.
Like the Fremen stillsuit, it keeps everything around the bot running. CLI: `stillsuit`.

Status (2026-11-29): the step 0 prototype runs (see [Prototype results](#prototype-results-2026-11-29));
steps 1 (core, CLI, `doctor`, server up/down), 2 (tray, control window, live console, deploy), 3 (voice output)
4 (fishbowl) and 5 (scenarios, installers, auto-update) are built; the first release (v0.1.0) is being built.
Steps 6–9 (setup in the app, room view, bots and highscores, links and API) were added on 2026-11-29; steps 6 and 7 are built and tried on the MMO, steps 8 and 9 are built. Every planned step exists now.
The path so far is in [JOURNAL.md](JOURNAL.md).

## Goal

A standalone desktop tool for Screeps players, not tied to one bot or one person's setup. It is the
single place to:

- set up and run a local private server (Docker), and check that everything works;
- connect to servers (local, other private servers, the MMO);
- watch the game: status, console, alerts, a **room view** to look at any room and move between rooms, and the
  **fishbowl**, an autopilot on top of that view that picks rooms by itself;
- hear what matters: **voice output** for selected log and game events;
- run repeatable test **scenarios** against foreign bots, download well-known open-source bots for them with
  one click, and keep **highscores** of benchmark runs;
- have the community's **links** and an offline **API reference** at hand;

**Universal, not for one bot.** Everything must work for any bot, with nothing from the user's own bot built
into STILLSUIT. Where a feature gets better with knowledge of the bot (operations, remote rooms, the bucket),
STILLSUIT offers three layers, in this order: (1) what the game itself shows for every bot, (2) rules the user
writes against their bot's console output, (3) a small open protocol a bot can adopt (`@stillsuit` lines, see
part 4). The author's own bot is the first adopter, never a special case.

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
  crates/cli        `stillsuit doctor | setup | server up|down | scenario run …`
  src-tauri/        Tauri app: tray, windows, commands exposed to the UI
  ui/               TypeScript UI: control window with tabs, fishbowl window, settings
  templates/        docker-compose and server config templates
  scenarios/        example scenarios (TOML)
  rules/            example voice rules (TOML)
  bots/             catalogue of open-source bots: where to get them, licence, how to build (TOML)
  links/            the default link list (TOML)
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
- **Docker cannot be installed silently on every OS.** The tool detects what is missing, explains it and
  offers to install:
  - Linux: the official script or package repository
  - Windows: `winget` (Docker Desktop)
  - macOS: a download link
- **Private server:** a bundled compose template (screeps-launcher, MongoDB, Redis), filled in by a setup
  wizard with the user's Steam key; mods are selectable.
- **Secrets** (tokens, Steam key, server password) live in the OS keychain, never in config files.

### 2. Profiles and control

- **Profiles:** local server, other private servers, MMO shards. Each holds the URL, auth and the code branch.
- **Control window:** status tiles (server, tick, GCL, CPU), the room view with the live console below
  it, start and stop for the server.
- **Tabs in the control window:** Room View, Scenarios, Highscores, Bots, Links, API, the user's own tabs (web pages),
  and Settings with Profiles, Rooms (room view and fishbowl settings) and Tabs (hide Links and API, own tabs; stored
  in `<config>/ui.toml`). The fishbowl window stays separate so it can sit on a second screen.
- **Setup in the app** (planned): a first-start wizard and a profile panel, so nobody needs the terminal:
  add a server, log in, pick the code folder and build command (for scenarios and benchmarks), Steam key and local server.
- **Tray:** status and quick actions, plus notifications for alerts.

### 3. Room view and fishbowl

The **room view** shows one room of the selected profile, on the MMO as on a private server, and lets the user
move around. The **fishbowl** is not a separate thing but an autopilot on top of the same view: switched on, it
picks rooms by itself; any manual move pauses it until the user hands back control. The view can be a tab in the
control window or its own window (second screen, fullscreen).

- **Moving around** (works for any bot, data from the game only):
  - type a room name, or step to the neighbour rooms with arrow keys or edge buttons (crossing W0/E0 and N0/S0
    correctly), with a shard picker on the MMO;
  - a small world map: room grid with owners and levels (`/api/game/map-stats`), own rooms highlighted;
  - lists to jump from: own rooms, reserved rooms, rooms with recent events, bookmarks the user keeps.
- **Fishbowl settings** (per profile, a TOML file plus a panel):
  - **Presets** that set the weights of the score parts: *Combat* (fights and hostiles first), *Empire* (own
    rooms in turn), *Growth* (construction, new structures, RCL changes), *Tour* (every candidate in turn), and
    *Custom*.
  - **Weights** behind the presets: combat, hostiles in own rooms, creep count, own room, new structures,
    events.
  - **Room lists:** pinned rooms (always in the rotation), excluded rooms (never shown), and the "stay here"
    lock.
  - **Times:** minimum and maximum time per room, how long an event boost lasts.
  - **Event boosts** per event kind (attack, nuke, RCL, room lost/gained, the bot's `focus`).
- **How this stays universal** (the open question; proposal):
  1. *Game signals* every bot produces: ownership, controller level, creeps and hostiles, new structures, nukes,
     and the room watcher's events. On private servers every room can be scored; on the MMO only own and
     reserved rooms, rooms from events, and pins, because room data there needs a websocket subscription each.
  2. *User rules on the console*, in the same TOML form as the voice rules: a regex with a named group `room`
     on the bot's own log lines boosts that room, e.g. `pattern = 'Launching attack on (?P<room>[WE]\d+[NS]\d+)'`.
     This covers any bot that logs what it does, without changing the bot.
  3. *The open protocol* for bots that want more: `@stillsuit {"type":"focus","room":…,"weight":…}`,
     and a new `{"type":"rooms","remote":[…],"operations":[…]}` that declares the rooms a bot works in beyond
     the ones it owns (remote mining, attacks), so the fishbowl knows them on the MMO too. The protocol gets its
     own short spec in the repository, so other bot authors can adopt it.
- **Renderers:**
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
- **Choosing rooms** (built): scored by combat, creeps, own rooms and new structures; boosts from events;
  minimum dwell time and no flicker; "stay here" lock and manual pick. The settings above make the weights and
  lists configurable.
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
  parse log text. `say` speaks a text, `stats` with `bucket` filled the bucket tile (tile removed on 2026-12-01: no server API has the bucket, and few bots send it), `focus` pulls the fishbowl
  to a room; `rooms` (planned, part 3) declares remote and operation rooms. The author's own bot would be the first.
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

### 6. Bots, benchmarks and highscores

- **Bot catalogue** (`bots/*.toml`, extendable by the user): name, source, licence, maintenance status, and how
  to get a runnable version. STILLSUIT downloads from the original source on the user's request and never ships
  or mirrors other people's bots. Two kinds:
  - *npm bots* (e.g. `screepsbot-zeswarm`, `screepsbot-quorum`, `screeps-bot-tooangel`): downloaded straight
    from the npm registry and checked against the registry's SHA-512; unpacked without running any scripts.
    npm itself is not needed.
  - *Git bots* (e.g. Overmind, The International): a repository at a fixed commit, optionally with a build recipe.
    GitHub repositories come as the archive of that commit (no `git` needed); other hosts fall back to `git`.
    A build runs **inside a throwaway Docker container** (a Node image of the version the bot needs), never on
    the host, because building runs the bot's own scripts. The result (`main.js` and modules) is stored per
    bot and can be used in scenarios as `code = "@bot:overmind"`.
  - *Archives*: a `.tar.gz` link, pinned by the SHA-256 taken when it was added.
  - *Local folders*: a bot on this computer; each "Get" takes a fresh snapshot.
  - **Adding bots:** "Add a bot" takes a folder (with a picker) or a web address (npm package page, GitHub
    repository, `.tar.gz`). STILLSUIT works out name, licence, modules folder and whether a build is needed,
    shows it for editing and writes `<config>/bots/<id>.toml`. Bots added this way can be removed from the list.
  - One click in the app: "Get" shows the source, licence and size first, then downloads or builds. Bots with a
    licence that requires sharing changes (TooAngel: AGPL) are marked, since a user who modifies and shares
    them must share the source.
- **Benchmarks** are scenarios with fixed conditions so results are comparable:
  - a **separate benchmark server** (its own Docker project and port), so the user's play server is never
    touched and no other players interfere; reset before each run;
  - the same map and start room each time (a bundled benchmark map imported with screepsmod-admin-utils), the
    same CPU limit, GCL 1, and the server version recorded with the result;
  - measured in **ticks** (not seconds), so the tick rate does not matter: ticks to RCL 2, 3, 4 …, plus CPU used
    per tick, code errors, creeps lost;
  - several runs per bot, the median counts.
  - Example: "Benchmark RCL 4": each selected bot alone in the start room until RCL 4 or 30 000 ticks.
- **Highscores tab:** one table per benchmark: bot or own code (with version or commit), ticks to each RCL,
  CPU, errors, date and number of runs; sortable, with the user's own runs highlighted and the history of the
  own code over commits. Stored locally; export as CSV. A shared online highscore list would need a service and
  is an open question.

### 7. Links and API reference

- **Links tab:** a curated list of community resources (official site and docs, API reference, forum, Discord,
  wiki, screepers on GitHub, tools such as screeps-launcher and the server mods, bot repositories), grouped and
  searchable, opened in the system browser. The defaults live in `links/default.toml`; users add their own.
- **API tab:** a searchable offline reference of the game API (classes, methods, properties, constants) built
  from the MIT-licensed type definitions (`@types/screeps`), with a link to the matching page of the official
  documentation. The official docs themselves carry no licence, so their text is not copied into the app.
  Optionally a second section for the server's HTTP API that STILLSUIT itself uses.

## Security

- Secrets only in the OS keychain.
- A fixed allowlist of actions (Tauri capabilities).
- Local servers bind to `127.0.0.1`.
- The steamless client and renderer assets come from the user's own install or npm, never redistributed.
- Other people's bots are fetched from their source on request, never mirrored. Git bots are built only inside
  a throwaway container; bot code runs only inside the Screeps server's sandbox, and only on local servers.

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
   command first) and records the git commit per profile. *Removed on 2026-12-01* from the app, tray and CLI;
   scenarios and benchmarks still upload the profile's code to the test server. The bucket tile waits for the structured events of
   part 4, since the API has no bucket.
3. **Voice output** on the event bus. *Built,* with two changes to the sketch: rules are TOML (like the profiles),
   and speech runs through the system's speech tools as processes rather than the `tts` crate (no build
   dependencies). Piper voices came later (issue #30), downloaded on request rather than shipped.
4. **Fishbowl** with own viewer and room choice; steamless client as an option. *Built* (own viewer, websocket
   feed, chooser with boosts from events and the bot's `focus` event). The steamless client is postponed until
   it can be tested with a Steam install.
5. **Scenarios**, installers for all systems, auto-update. *Scenarios built* (TOML, see `scenarios/`; checks,
   steps, test players, reports and compare). Installers and auto-update *built*: GitHub Actions builds
   installers for all three systems on a version tag, the updater checks signed releases on GitHub. Not
   code-signed for Windows and macOS yet.
6. **Setup in the app:** tabs in the control window, a first-start wizard and a profile panel (servers, login,
   code folder, Steam key, local server). *Built.* The "connect Claude Code" step (the community MCP server
   `screeps-mcp`, started by STILLSUIT with the login from the keychain) was built and *removed on 2026-12-01*.
7. **Room view and fishbowl settings:** move between rooms on any profile, world map, bookmarks; the fishbowl as
   an autopilot on that view with presets, weights, pinned and excluded rooms, console rules with a `room`
   group, and the `rooms` protocol event. Test on the MMO. *Built* (room view with autopilot, Rooms tab) and tested
   on the MMO (shard3).
8. **Bots, benchmarks and highscores:** catalogue, npm bots through the launcher, Git bots built in a container,
   a benchmark server and map, benchmark scenarios, the Highscores tab. *Built.* Changes to the sketch: npm bots
   are not installed through the launcher but unpacked (no scripts) and uploaded as a player's code, like Git bots,
   so every bot plays the same way; the start room is the first free room of the default map, chosen once per
   benchmark, instead of an imported benchmark map. First results in JOURNAL.md. Later: no npm or git needed
   (registry and GitHub archive downloads), and bots can be added from a folder or a web address.
9. **Links and API tabs.** *Built.* The API reference is generated from `@types/screeps` at build time and
   links to the official docs by anchor; the docs' text is not copied. The examples of the official docs are
   read from docs.screeps.com by the app at runtime (cached for a week) and shown highlighted; none are shipped.

10. **RoomVisuals** in the room view: what the bot draws with `room.visual`, from the server's `roomVisual`
    channel, as the client shows it.
11. **Memory view and editing:** Memory as a tree with search, memory segments; values can be changed and deleted,
    each write confirmed first, since it acts on the running game at once.
12. **Empire tab:** all own rooms at a glance (level, energy, storage, attacks, downgrade warnings); a click opens
    the room in the room view. Hideable like every tab.
13. **History:** CPU, GCL progress and storage recorded locally and shown as charts; fine for recent days,
    condensed to hourly values for older data, 30 days in all.
14. **Market** (MMO): prices, own orders, history.
15. **Help:** a keyboard shortcut overview (`?`) and short explanations where things are.
16. **UI tests:** automated tests for the UI's logic (the console's sanitiser, the tile panel's texts) and a start
    test of the real app in CI.
17. **Diagnostics:** a log file and "Copy diagnostics" for bug reports.
18. **Resources and limits:** what the running app uses (memory, drawing), and one shared brake so the MMO never gets
    too many requests.
19. **Release:** a published release for all systems and a real auto-update run.
    Several MMO shards (settled 2026-12-06): an MMO profile finds the shards in use on its own (rooms or CPU there;
    `shards.rs`), the shard field is only the start shard. A sidebar (Live, Bot data, Lab for local servers,
    Reference, Settings) holds the profile and shard chips for the whole app; each shard has a colour (Settings →
    Profiles → Shards) shown as a dot wherever shards are told apart, plus a stripe on top when one shard is picked.
    Console lines carry their shard (filter, "Run on"), Empire groups by shard, Memory/segments and market prices
    follow the picked shard (all shards: the start shard), own orders list all shards, History keeps CPU and storage
    per shard. Without code signing for now (the user first wants to look into the certificates).

Later: code signing, the CLI in the installers, the author's bot adopting the protocol, a language switch
(German/English). Voice rules are edited in the app (Settings → Voice) since 2026-12-07. The steamless client is
dropped (issue #11, not planned). Piper voices are back (issue #30, 2026-12-07): not a sidecar in the installer but
downloaded on request into the data folder, Linux only.

## Prototype results (2026-11-29)

Its code was removed after 0.4.6 (it is in the git history, folder `prototype/`). It showed `@screeps/renderer` 1.6.10 in a Tauri 2.12 window, with data from the
local private server, and cycled through the most active rooms.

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
- Shared online highscores: they need a service, trust in submitted results (anyone can claim a time), and
  someone to run it. Local highscores first.
- Which Git bots still build today: Overmind and The International have not been updated since 2024; each
  catalogue entry needs a tested recipe (Node version, build command, output files).
- How far the fishbowl can look on the MMO without a bot that declares its rooms (subscription limits).
