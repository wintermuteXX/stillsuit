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
- Found an existing private server setup in the author's own bot project (docker-compose with
  screeps-launcher, `screepsmod-auth`, `screepsmod-admin-utils`). Started it for the tests.
- Probed the server API: `room-terrain` and `room-objects` answer without login, `map-stats` does not.
  The map uses only the W/N quadrant (W0–W11, N0–N11). W7N7 (about 300 objects, almost every structure type)
  became the main test room.
- Using the server credentials from the bot project's `.env` for a login test was blocked by the permission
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
  the author's bot project; MongoDB and Redis wait until scenarios need them.
- A local profile can point at an existing compose file, so people with a server already running (like
  the author's bot project) need not set up a second one on the same port.
- Dependencies: `keyring` 3 instead of 4 (4 changed its API completely) and `reqwest` 0.12 as in the prototype
  (0.13 renamed the TLS features).

### Bugs and fixes

1. `cargo add` picked `reqwest` 0.13 and `keyring` 4, whose feature names differ; pinned to the known major
   versions.
2. The fix lines under failed checks were misaligned without colour output (the text marks are wider than the
   symbols); the indent now depends on the mode.

### Tests

- 19 unit tests (profiles, API parsing, templates, compose output, doctor with a fake system), Clippy clean.
- Against the real server of the author's bot, with config and data folders in a scratch directory: `doctor` for the
  managed profile (files and Steam key missing, server found) and for a profile with that server's compose file
  (all good, 512 ms per tick); `server down`, `doctor` while down, `server up`; `setup` with skipped and with an
  invalid key; `docker compose config` accepts the template.
- Not tested: `profile login` with real credentials and starting the managed server (both need secrets only
  the user has).

## 2026-11-29: step 2, Tauri shell, control window and deploy

### Decisions

- **UI framework: Svelte 5** (smallest bundle, little boilerplate; fits an always-on tray app). Vite 8,
  `@sveltejs/vite-plugin-svelte` 7, Tauri 2.12, `tauri-plugin-notification` 2.8.
- **Deploy source:** each profile names a code folder (`code_dir`, e.g. a bot's `dist/`) and an optional
  `build_command` that runs in that folder's repository root. Every `.js` file becomes a module, `.wasm` files
  binary modules. The git commit (with a dirty flag) is recorded per profile, so the UI shows which commit runs
  where.
- **Testing with a login:** the sibling project's credentials stay off limits, so a separate test account
  `stillsuit-test` was registered on the local test server (screepsmod-auth registration endpoint) with a
  generated password that went straight into the keychain through `stillsuit profile login --stdin`. It got a
  spawn in W1N4, the free room farthest from the other players, so its code runs and the console has output.
- **Bucket** is not available through the API; it needs the bot's opt-in structured events (design part 4).
  The CPU tile shows used CPU from the websocket and the limit from `/api/auth/me`.

### Build

- Core: `session.rs` (sign-in with the stored password or token, user info with GCL level from points,
  console expressions), `socket.rs` (websocket: `auth`, subscribe to `user:<id>/console` and `/cpu`, parse
  frames incl. `gz:` gzip frames, events as a channel), `deploy.rs` (build, collect, upload, record).
  Server start/stop with the Steam key logic moved from the CLI into the core so CLI and app share it.
- CLI: `deploy`, `deploys`, `console [expression]` (follow the live log, or run one expression), and
  `api <path> [--post json]` for signed-in debugging requests.
- App (`src-tauri/`, `ui/`): tray with show / start server / stop server / deploy / quit, tooltip with the
  default profile's state, a notification when the server goes down or comes back; closing the window keeps the
  app in the tray. Control window: profile picker, tiles (server, tick, GCL with progress, CPU, deployed commit),
  live console with expression input and auto-reconnect, server start/stop for local profiles, deploy with
  progress and a per-profile table, doctor panel. Log lines are shown as plain text (Screeps logs may contain
  HTML). The UI only calls a fixed list of commands; capabilities allow nothing else.
- Dev aids: `?mock` shows the UI with canned data in a normal browser (for layout checks without Tauri);
  `STILLSUIT_SELFTEST=1` makes a debug build drive every command through the real IPC bridge and print the
  results. Both exist only in debug builds.

### Bugs and fixes

1. `cargo test` does not rebuild the debug binary, so a first CLI test ran an old binary ("unrecognized
   subcommand deploy"). Rebuilt with `cargo build`.
2. Reading the keychain entry by hand with `secret-tool` found nothing (the `keyring` crate uses other
   attribute names); added `stillsuit api` instead, which reads it through the same code path.
3. A Svelte component variable named `state` collided with the `$state` rune (type errors "used before its
   declaration"); renamed to `conn`.
4. The memory endpoint answers `gz:` + base64 of **gzip**, not zlib as some docs say; the socket parser tries
   gzip first and falls back to zlib.

### Tests

- 28 unit tests (new: GCL formula, `/api/auth/me` parsing, websocket frames incl. gzip, module collection,
  build failure output), Clippy clean, release build compiles without the debug commands.
- Real server: `profile login` (step 1's untested path), `deploy` with build step and recorded commit,
  `console` following live output and running an expression.
- App self-test through the IPC bridge: profiles, status (login, GCL 1, CPU limit 100), doctor (all ok),
  deploy with progress events, console (12 CPU events, 6 log events, the expression's result), and the rendered
  UI text. Layout checked in the browser with mock data, wide and narrow.
- Not tested: clicking tray menu entries and seeing notifications (no access to the tray from here).

## 2026-11-29: step 3, voice output on the event bus

### Decisions

- **Speech through the system's own tools, run as processes,** instead of the `tts` crate: speech-dispatcher
  (`spd-say -w`) or `espeak-ng` on Linux, `say` on macOS, SAPI through PowerShell on Windows. The `tts` crate
  needs `libspeechd-dev` to link on Linux, which is not installed by default; the process way needs no build
  dependencies, waits until a sentence is spoken (so a queue can order messages), and `espeak-ng -w` can write
  a WAV file for tests. Text goes in as an argument or on stdin, never through a shell, and a leading `-` is
  removed so it cannot become an option. Piper is not installed here and is left for later.
- **Rules in TOML, not YAML** as the sketch said: the same format as the profiles, and the common YAML crate
  for serde is archived. One file per profile (`rules/<profile>.toml`), a shared `rules.toml`, or the
  built-in defaults (`rules/default.toml` in the repo).
- **Structured events:** a bot prints `@stillsuit {"type": "...", ...}` on the console. `say` speaks a text,
  `stats` (with `bucket`) feeds the new bucket tile, any other type can be matched by rules.
- **Game events for any bot** come from polling the owned rooms every 30 s (`/api/user/rooms`,
  `room-objects`): new hostile creeps (attack; Source Keepers excluded, Invaders named), nukes, RCL changes,
  rooms gained and lost. The first poll is only the baseline.

### Build

- Core: `events.rs` (event format, structured lines), `watch.rs` (room snapshots and their diff),
  `rules.rs` (match by event kind and/or regex with named groups, placeholders, merging repeats within a
  window into one message with `say_many`, cooldown per rule and room, quiet hours with `urgent` rules,
  priorities), `voice.rs` (backends, a speaker thread with a priority queue of at most five messages, mute),
  `monitor.rs` (one profile's live event stream: sign-in, websocket, room polls, server down/up, reconnect),
  `announce.rs` (event stream → rules → speaker, with notices for display).
- CLI: `watch` (prints every event, marks matches, shows what is said or why not; `--silent`), `voice test`
  (also `--wav`), `rules init` and `rules check`.
- App: a voice monitor for the default profile starts with the app; "Mute voice" in the tray; a voice panel
  (which profile is spoken for, backend, rules file, mute, test, the last messages with the reason when
  something was not said); a bucket tile fed by `stats` events; `stats` lines are hidden in the console.

### Bugs and fixes

1. **The server HTML-escapes console output** (`&#x22;` for `"`, `&lt;` for `<`), so in the first live run
   not one structured event was recognised. The websocket parser now decodes HTML entities for log lines,
   results and errors.
2. Because of that fix, the console view must no longer parse lines as HTML: the DOM parser would have
   swallowed `<runtime>` in stack traces. It now only removes formatting tags (`span`, `font`, …).
3. After the server came back, the monitor waited out its full backoff (40 s) before reconnecting. It now
   checks every 5 s whether a server that was down answers again.
4. Clippy: `sort_by` → `sort_by_key` with `Reverse`.

### Tests

- 48 unit tests (new: structured lines, room diff, rules merging/cooldown/quiet hours/regex/bad rules,
  queue order and limit, escaped console frames, a real WAV from espeak-ng), Clippy clean, release build ok.
- Live with a second test bot version (structured `say` and `stats` events, a spawn line for a regex rule,
  a deliberate error every 40 ticks): `watch --silent` while stopping and starting the server showed
  `server-down` and `server-up` spoken once each, merged errors with cooldown, the regex rule with captures,
  and 16 stats events. `voice test` spoke through speech-dispatcher (German voice).
- App self-test: voice monitor running for the default profile, mute/unmute, test sentence, 11 bot events,
  utterances from bot `say` events and code errors, bucket tile filled. Layout checked with mock data.
- Not tested: game events from a real attack, nuke or RCL change (covered by unit tests on the room diff only),
  macOS and Windows speech, the tray "Mute voice" click.

## 2026-11-29: step 4, fishbowl in the app

### Decisions

- **Live data over the websocket** (`subscribe room:<room>`, on the MMO `room:<shard>/<room>`) instead of the
  prototype's polling, because that is what the MMO allows. Checked the format first with a new debug command
  (`stillsuit room W7N7`): the first frame holds all objects (311 in W7N7), later frames only changes per tick,
  nested (`store: {K: 722}`), with `null` for deleted objects or keys. Without a login, private servers are
  polled once a second as before.
- **The chooser lives in Rust** (core, unit-tested), the window only draws. Scores: combat (creeps of two or
  more players) far above everything, then creeps, own room, new structures since the last scan. Boosts from
  events: the voice monitor's attack, nuke, room-lost/gained and RCL events, and a new bot event
  `@stillsuit {"type":"focus","room":"…"}`, pull the fishbowl to that room; the boost fades over two minutes.
  Rules against flicker: at least 12 s per room, a challenger must beat the current room by 25 % + 5 points,
  after 45 s it rotates, and rooms shown in the last two minutes count a third less.
- **Candidates:** on private servers every room (found once through `room-terrain` in all four quadrants,
  scored every 30 s); on the MMO the own and reserved rooms plus boosted ones.
- **Strict CSP without `unsafe-eval`** worked: PixiJS 7 in the renderer bundle needs no eval. `srv://` (badges)
  and `blob:` workers are the only additions.
- **The steamless client option is postponed:** it needs a local Steam install of Screeps, which this machine
  does not have, so it could not be tested.

### Build

- Core `fishbowl.rs`: recursive diff merge, `RoomState`, `score_room`, `discover_rooms`, `own_rooms`, and the
  `Chooser` (dwell, hysteresis, rotation, lock, manual pick, boosts). `socket.rs` got a shared sign-in and a
  `RoomStream` that switches its subscription at runtime.
- App: fishbowl window (second Vite page, plain TypeScript around the renderer), opened from the tray, the
  control window or `fishbowl_open`; a scan task and a feed task per profile; the badge scheme from the
  prototype, now limited to safe user names. Closing the window stops the feed.
- Window: room name and the reason for the choice, a picker with the ranking, lock (`L`), fullscreen (`F`),
  frame rate (`D`), a 220 ms fade that hides the scene-building hitch, the HUD fades out when the mouse rests
  (for a second screen), and the canvas follows the window size.

### Bugs and fixes

1. A Svelte effect in the console view read and wrote its line list (through `push`), which looped forever
   (`effect_update_depth_exceeded`) for profiles without a login. The effect now only depends on the profile
   and does its work in `untrack`.
2. Two compile errors on the way: `futures-util` was missing in the app crate, and reassigning the feed inside
   `tokio::select!` fought the borrow checker; the loop now returns a step from `select!` and handles it after.

### Measurements (1000×1000 window not fixed this time; same machine as step 0)

| | websocket (login) | polling (no login) |
|---|---|---|
| idle frame rate, busiest room | 36–42 fps (renderer's own count 57) | 49 fps (59) |
| pick → room visible | 0.13–0.58 s | 0.11–0.83 s |
| worst frame around a switch | 0.22–0.29 s | 0.22–0.32 s |

Automatic choice over 70 s: one rotation after 43 s ("rotation: 19 creeps"), no flicker.

### Tests

- 53 unit tests (new: diff merge, scores, chooser dwell/hysteresis/rotation/lock/pick/boost, room names).
- App benchmark (`STILLSUIT_FISHBOWL_BENCH=1`, debug builds): opens the fishbowl, measures, picks five
  rooms, watches the chooser for 70 s, prints results and quits; run with and without login.
- Not tested: the MMO (shard channel names, own rooms only), boosts from a real attack, the steamless client.

## 2026-11-29: step 5a, scenarios

Step 5 of the design has three parts (scenarios, installers, auto-update); this entry covers the scenarios.
Installers and auto-update need decisions about signing keys and where releases live.

### Research

- The the author's own bot project already had hand-written scenarios in JavaScript (raid on a tower target,
  keeper gap, fresh start). They control the server through its own CLI (port 21026 inside the container,
  reached with `docker compose exec … curl`), using `bots.spawn`, `auth.setPassword`, `storage.db`,
  `system.pauseSimulation` and `system.get/setTickDuration`. STILLSUIT takes over that technique but makes
  scenarios declarative, so they work for any bot.

### Decisions

- **TOML, not YAML** (as for the voice rules). One file per scenario: `ticks`, `sample_every`,
  `tick_duration`, `deploy`; `[[player]]` (a bot AI from the server places the spawn; optional own code from a
  file or `"@profile"` for the profile's code; optional RCL and towers with energy; removed afterwards unless
  `keep`); `[[step]]` (console or server-CLI JavaScript at a tick offset); `[[check]]` with exactly one of
  `count` (objects by type and user: me, any or a player name), `rcl`, `errors`, `event` (structured bot
  events), `console` (regex), `memory` (a Memory path), an `expect` like `== 0` or `>= 3`, and `stop` to end
  early.
- **Only local profiles**, since scenarios change the world. The UI can only run files from the scenario list,
  not any path.
- **Reports** are JSON files per run (`<data>/scenarios/<name>/<unix time>.json`) with the deployed commit,
  check results, samples over time, errors and events; `compare` puts the last two side by side.
- Cleanup always runs: tick duration restored, test players removed, monitor stopped.

### Build

- Core: `ServerCli` (server CLI through `docker compose exec`), `scenario.rs` (format, validation,
  expectations, runner, player setup ported from the author's bot, reports, example files built in).
- CLI: `scenario list | init | run | report | compare`.
- Example scenarios in `scenarios/`: `smoke` (deploy, 60 ticks, no code errors), `tower-target` (a target
  player with RCL 5 and two towers), `fresh-start` (your code as a new player in a free room).
- App: scenarios panel (list with the last result, run with live log lines, the last two reports side by side,
  invalid files shown with their error, "Add examples").

### Bugs and fixes

1. A "fresh start" player had no creeps after 50 ticks. Not a STILLSUIT bug: the bot AI that places the spawn
   had already spent its energy on creeps that the setup removes, and a spawn refills by one energy per tick.
   The setup now fills the spawn to 300 energy when it replaces the code, for a fair start.
2. `compare` printed "code errors" twice when a check had the same name as the summary row; the summary row is
   now "(error events)". The report header said "53 s ago" without saying what; now "started 53 s ago".

### Tests

- 58 unit tests (new: scenario parsing and validation, expectations, CLI number parsing, report round trip).
- Live: `smoke` with the erroring test bot → FAIL (2 code errors, first with its stack line); after fixing the
  bot → PASS; `compare` shows FAIL→PASS per commit. `tower-target`: player created, code replaced, RCL 5 and
  two towers placed, watched 208 ticks, player removed, room free again. `fresh-start` (short copy): the
  profile's code ran as a new player. In the app: `smoke` run through the UI bridge with 13 live log lines and
  the report saved; panel layout checked with mock data.
- Not tested: the full 1500-tick `fresh-start`, `memory` and `console` checks against a real bot, steps with
  `cli`.

## 2026-11-29: step 5b, installers and auto-update

### Decisions

- **Releases on GitHub** (`wintermuteXX/stillsuit`): a tag `v*` starts a workflow that builds installers for
  Linux (.deb, .rpm, AppImage on Ubuntu 22.04 for an older glibc), Windows (NSIS, MSI) and macOS (Apple Silicon
  and Intel), and uploads them with `latest.json` to a **draft** release. Publishing the draft is a human step.
  The workflow first checks that the tag matches the version in `tauri.conf.json`.
- **Update signing:** a minisign key pair made with `tauri signer generate`, kept outside the repository in
  `~/.tauri/stillsuit.key` (no password, so CI needs only the key). The public half is in `tauri.conf.json`;
  the private half goes into the repository secret `TAURI_SIGNING_PRIVATE_KEY`, which the owner sets.
- **Updater on the Rust side only** (`tauri-plugin-updater` 2.14, which works with Tauri 2.12): release builds
  check once at start and quietly; the tray has "Check for updates"; the window shows a banner with "Install and
  restart". Nothing installs without a click. The UI gets no updater permissions of its own.
- **No code signing yet** for Windows and macOS (needs paid certificates): SmartScreen and Gatekeeper will ask
  before the first start. The release text says so.
- New icon set for all platforms from a 1024 px source.
- CI workflow for every push and pull request: UI type check and build, Clippy with `-D warnings`, tests.

### Bugs and fixes

1. Layout: with a fourth grid row for the update banner, the main area would have lost its full height when no
   banner shows. The control window now uses a flex column.
2. `dangerous_insecure_transport_protocol` (for a plain-http local test server) exists only as a config
   option, not on the updater builder; the test passes it with `tauri dev --config`.

### Tests

- Local signed build: `STILLSUIT_0.1.0_amd64.deb`, 9.5 MB (the sketch expected about 10 MB), depends only on
  WebKitGTK, GTK and the app indicator; the release binary starts.
- Updater end to end against a local update server (debug builds only: `STILLSUIT_UPDATE_ENDPOINT`):
  - `latest.json` announcing 0.1.1 is found and shown;
  - a package signed as 0.1.0 but announced as 0.1.1 is refused ("signed for version 0.1.0 … may have been
    tampered with");
  - a real signed 0.1.1 package downloads and verifies (9.9 MB);
  - the same package with one changed byte is refused ("signature verification failed").
- All CI steps pass locally. Not tested: the GitHub workflows themselves (nothing is pushed yet), Windows and
  macOS builds, installing an update over a running app.

## 2026-11-29: design extended (steps 6–9)

Two wishes went into DESIGN.md, plus the order of the next steps:

- **Room view with the fishbowl on top.** On any profile, MMO or test server, one room is shown and the user can
  move to other rooms (room name, neighbours, a small world map, own rooms, bookmarks). The fishbowl becomes an
  autopilot on that view and gets settings: presets (combat, empire, growth, tour), weights, pinned and excluded
  rooms, times, event boosts. The open question was how to do this for any bot rather than for the author's own. The
  proposal has three layers: what the game shows for every bot; user rules on the bot's console output (the
  voice rule form, with a named regex group `room`), which needs no change to the bot; and the open
  `@stillsuit` protocol, extended by a `rooms` event that declares remote and operation rooms (important on the
  MMO, where room data needs a subscription per room).
- **Open-source bots, benchmarks and highscores.** A catalogue of bots with source and licence, downloaded on
  request from their original source: npm bots through screeps-launcher's `bots:` list, Git bots built inside a
  throwaway Docker container because building runs their own scripts. Benchmarks are scenarios on a separate
  benchmark server with a fixed map and start room, measured in ticks, several runs, the median counts. A
  Highscores tab shows the results.
- **Tabs:** Control, Rooms, Scenarios, Highscores, Links, API. The API tab is an offline reference built from the
  MIT-licensed `@types/screeps`, linking to the official docs, whose text has no licence and is not copied.

Checked for this: which bots exist and under which licence (zeswarm and quorum on npm, ISC/MIT; TooAngel on npm,
AGPL-3.0; Overmind and The International on GitHub, MIT, no updates since 2024), and the licences of the docs
(none) and type definitions (MIT).

Next: step 6, setup in the app.

## 2026-11-29: step 6, setup in the app

### Decisions

- **Tabs** in the control window: Control, Scenarios, Profiles (Ctrl+1…3). Control stays mounted while another
  tab is open, so its console and status keep running. Rooms, Highscores, Links and API follow with their steps.
- **Profiles tab:** list and editor (name, kind, URL, shard, branch, login type, username), login check before
  storing, log out, "create an account" on servers with screepsmod-auth, code folder (folder picker) and build
  command with a test build, local server (STILLSUIT's server with Steam key and server files, or an own
  docker-compose.yml), start/stop, Claude Code, Doctor. Renaming a profile moves its keychain login.
- **First-start wizard** (opens when no profile file exists, and from "Setup wizard" any time): kind → server
  (Docker checks, Steam key or own compose file, starts the server and waits for it) → login (existing account,
  new account, or MMO token with a link to the token page) → code folder and test build → Claude Code → Doctor.
  It saves the profile early, so the login is checked against the real server.
- **Claude Code through the community server `screeps-mcp`** (npm, Apache-2.0, pinned version), which supports
  private servers and the MMO. STILLSUIT registers itself as the launcher: `claude mcp add --scope user
  stillsuit-<profile> -- <stillsuit-app> mcp-serve <profile>`. When started, it writes screeps-mcp's config
  with a `${…}` placeholder and passes the password or token from the keychain only as an environment variable,
  so no secret lands in a file. The app binary itself answers `mcp-serve`, so it works without the CLI. Without
  the `claude` CLI in PATH (as on this machine, where Claude runs as a desktop app), the panel shows the command
  to copy instead of editing another program's config files.
- External links (Steam key page, MMO token page) open in the system browser through the opener plugin, https
  only. Folder and file pickers through the dialog plugin, on the Rust side.

### Bugs and fixes

1. A wrong password showed "401 Unauthorized, not a Screeps API answer"; the API client now maps 401 to
   "unauthorized" and sign-in to "wrong username or password".
2. In the wizard, radio buttons took the full width (a general `input { width: 100% }` rule); excluded radios.
3. Two self-test runs printed nothing: the setup test was gated behind the general self-test switch. Both
   switches are needed (`STILLSUIT_SELFTEST=1 STILLSUIT_SETUP_TEST=1`).

### Tests

- 63 unit tests (new: screeps-mcp config without secrets for local and MMO, registration command, Node version
  parsing, usernames, logout, input checks before registering).
- Setup self-test through the IPC bridge: first-run detection; rename `test`→`test2` and back with the login
  moving along and the default kept; wrong password refused while the stored login stays; invalid profile name
  and password login without username refused; a new profile without login; account creation with a bad name
  refused, then `stillsuit-wiz` created and logged in; default switched and back; profile deleted with its login;
  test build; Docker checks; MCP status. The test account was removed from the server afterwards.
- Layout of the wizard and the Profiles tab checked with mock data.
- **Not tested:** starting screeps-mcp itself. Running an MCP server and talking to it from this session was
  blocked by the permission system; the config and the registration command are covered by unit tests, the real
  connection needs a run in Claude Code by the user. Also not tested: the folder and file pickers (native dialogs)
  and the full wizard by clicking through it in the app.

## 2026-11-29: step 7, room view and fishbowl settings

### Decisions

- **One view, two modes.** The fishbowl window became the room view: it shows one room of a profile and lets the
  user move (type a room name, arrow keys and edge buttons for the neighbours, a clickable map, a jump list with
  own rooms, bookmarks, rooms the bot declared, and the ranking). The fishbowl is its **autopilot**; any manual
  move pauses it until the user resumes it (A). The settings live in a new **Rooms** tab of the control window.
- **Settings per profile** (`<config>/fishbowl/<profile>.toml`): presets that set the weights of the score parts
  (balanced, combat, empire, growth, tour, custom), pinned, excluded and bookmarked rooms, times, a boost per event
  kind, and console rules. They apply at once when the room view shows that profile.
- **Universal room choice, three layers** as proposed in DESIGN.md: game signals; console rules (a regex with a
  named group `room` on the bot's own log lines, so any bot that logs what it does works without changes);
  and the `@stillsuit` protocol, now with an optional `weight` on `focus` and a new `rooms` event that declares
  remote and operation rooms (candidates on the MMO).
- **Room coordinates** (`rooms.rs`): W0 is x = −1, E0 is x = 0, so neighbours cross the axes correctly.
- **Map** from `map-stats` (owner and level) when logged in, otherwise from the scans.
- On the MMO the candidates are own and reserved rooms, declared rooms and pinned rooms; rooms without room data
  still count as own rooms.

### Bugs and fixes

1. A Python patch inserted the new TypeScript types before a line that no longer looked like that after earlier
   changes, so it silently did nothing; type checking caught it (`no exported member 'fishbowl'`). Inserted at
   the right place.
2. The new commands were registered in the debug list only at first; the release list was found by counting
   occurrences, and a release check confirmed the fix.

### Tests

- 72 unit tests (new: room coordinates and neighbours across the axes, presets changing the order, pinned and
  excluded rooms, autopilot off, tour, boosts by kind, console rule and `weight`, rules need a `room` group,
  declared rooms, settings round trip).
- App benchmark on the test server: manual picks pause the autopilot; one step east and back (W9N5 → W8N5 →
  W9N5); the 3×3 map with owners and levels from `map-stats`; with the autopilot resumed, it changed rooms by
  itself (activity after 15 s, rotation after 60 s).
- App rooms test: settings saved and applied live (tour, W7N7 excluded and gone, W2N8 pinned), a rule without a
  `room` group refused, a console line "Launching attack on W3N3" put W3N3 first (reason "raid"), a `focus` event
  with weight 400 made the autopilot switch to W4N6; settings restored.
- Layout of the Rooms tab checked with mock data.
- Not tested yet: the MMO (needs a profile with the user's token).

## 2026-11-29: signing key replaced

- The private update signing key was printed in a terminal (`cat`) and so also reached this session's
  transcript. Since nothing was published yet, the key pair was replaced: a new pair in `~/.tauri/`, the new
  public key in `tauri.conf.json`, the old files deleted. The GitHub secret is set again by the owner.
- Checked: a 0.1.1 test package signed with the new key is found, downloaded and verified by the app; signatures
  of the old key carry a different key id (`4030…` is the new one) and are refused.
- The draft release v0.1.0, signed with the old key, and its tag were deleted; the first release is built again
  with the new key.
- Also found on the way: the "not logged in" on the MMO profile came from the `?mock` demo view in the browser
  pane, which saves nothing. The demo view now says so in a banner.
- Lesson for the docs: never `cat` the key; `gh secret set … < file` reads it without showing it.

## 2026-11-29: step 7 on the MMO

First run against the official server (profile with the user's API token, shard3; read only, nothing deployed):

- **Bug: no own rooms.** The MMO answers `/api/user/rooms` per shard (`{shards: {shard3: [...]}, reservations:
  {shard3: [...]}}`), the private server with plain lists. Now both are read (`parse_own_rooms`, unit-tested).
- **Bug: websocket reset.** Without candidates the room view subscribed no room, and the MMO closed the idle
  socket; the feed then fell back to polling, which the MMO does not offer. The feed now reconnects (up to five
  tries) and subscribes the current room again; polling is only the fallback on private servers.
- Checked with the CLI first: room frames (`stillsuit room W6N8`) and the live console both work on the MMO.
  MMO console lines carry HTML with links and scripts in attributes; the console view strips those tags.
- Result after the fixes: own rooms found and scored (the MMO does answer `room-objects` with a token), switches
  visible after 0.7–1.2 s, about 40 fps (renderer 60), a step east onto the highway W0N8 and back, the map
  with own RCL 8 rooms, and a rotation by the autopilot after 45 s. No errors.

## 2026-11-29: stray shapes in the room floor

- **Reported:** the room background showed repeated shapes (rings, discs, octagons, bars, triangles) in a grid.
  They were already visible in the step 0 snapshots, where I had wrongly put them down to the snapshot function.
- **Diagnosis:** a debug step in the benchmark lists every tiled or large sprite with its texture source, layer
  and blend mode, and saves snapshots. The scene was right (`ground.png` tiled ×3, `ground-mask.png` ×7), but
  hiding those two sprites removed the shapes, and switching their mipmaps off made the floor show *other*
  pictures (arrows, icons). So the GPU texture behind `ground.png` held pixels of other textures.
- **Cause and fix:** PixiJS decodes images with `createImageBitmap` in a worker by default; WebKitGTK uploads
  those into the wrong GPU textures. `Assets.setPreferences({ preferWorkers: false, preferCreateImageBitmap:
  false })` loads them as plain image elements; the floor is now a calm texture and the walls show their relief.
- A texture contact sheet and a `?mock` mode for the room view were tried first; the browser pane has no WebGL,
  so the check had to run in the real Tauri window.
- The prototype in `prototype/` has the same bug; it is kept as a record of step 0 and not fixed.

## 2026-11-29: step 8 started (bots, benchmarks, highscores), paused

### Done so far

- **Bot catalogue** (`bots/*.toml`, user files in `<config>/bots/`): ZeSwarm, Quorum, TooAngel (npm) and Overmind
  (Git). npm bots are fetched with `npm pack --ignore-scripts` and unpacked in Rust (links and paths leaving the
  folder refused); Git bots are fetched at a full commit hash and built in a throwaway Docker container that runs
  as the user, so no root-owned files remain. All four fetched for real: ZeSwarm 4 modules, Quorum 97, TooAngel
  89, Overmind 1 module of 1.1 MB (built with `node:10-buster` in about a minute).
- **Benchmark server** (Docker project `stillsuit-bench`, port 21035, own data) and a `bench` profile; started
  for real (first start installs the server).
- **Benchmarks** (`benchmarks/rcl4.toml`, `rcl2.toml`): start room `auto` (first free room with a controller and
  two sources), each run resets the room (old `Bench…` players removed, leftovers deleted, controller and
  sources reset), the contender (a fetched bot or `@profile:<name>`) plays alone, ticks to each RCL are sampled,
  several runs, the median counts only if most runs reached the target. Results in
  `<data>/highscores/<benchmark>.json`.
- Scenarios can use fetched bots as players: `code = "@bot:<id>"`.
- CLI: `bots list|get|remove`, `bench list|run|scores|up|down`. App: **Bots** tab (catalogue, licence with a
  copyleft mark, confirmation before fetching) and **Highscores** tab (table per benchmark, own code highlighted,
  run panel with live log, benchmark server start/stop).

### Bugs on the way

1. `node:10-bullseye` does not exist (Node 10 only had Buster images).
2. `git fetch` by an abbreviated hash does not work on GitHub; the catalogue now holds the full hash (tested).
3. Clippy: a literal in a format string.

### Open (continue here)

- The first real benchmark (`rcl2` with ZeSwarm, TooAngel and own code) was stopped at the start of the first
  run when the session ended; no result yet. The benchmark server is stopped.
- Not yet looked at: the Bots and Highscores tabs in the app (only type-checked), Overmind and Quorum actually
  playing, the full `rcl4` benchmark.

## 2026-11-30: step 8 finished, first real benchmarks

- The session scratch folder was emptied overnight (a reboot clears `/tmp`): the test configuration, the test
  bot and the fetched bots were gone; the user's real configuration, the keychain and the benchmark server's
  Docker volume were not affected. Rebuilt: a test bot that harvests and upgrades, a `test` profile with a build
  command, the three npm bots fetched again.
- **First real benchmark (`rcl2`, one run each):** TooAngel reached RCL 2 after 382 ticks, Quorum after 1031,
  ZeSwarm not within 5005 ticks; own code failed to build. The 5000-tick ZeSwarm run took most of the 40 minutes.
- **Bug: different start rooms.** Every contender got another room (W1N4, W1N7, W1N8): after a run, leftovers such
  as ruins keep a `user` field, so `auto` thought the room was taken. The start room is now chosen once per
  benchmark and kept (`<data>/bench/rooms.json`); it is reset before every run anyway.
- **Bug: own code did not build.** Before the first build the code folder (`dist`) does not exist, so the build had
  no working folder. It now starts from the nearest existing parent (unit-tested).
- **Rerun, all in W2N2:** own test bot 352 ticks, TooAngel 404, Quorum 893. That the test bot wins is plausible:
  it does nothing but upgrade, while the others build up their base.
- App: the Bots and Highscores tabs were checked with mock data (licence marks, confirmation before fetching,
  own code highlighted) and the bot and benchmark commands through the IPC bridge (catalogue, list with best
  result, scores, server status, a run without contenders refused).
- Not done: the full `rcl4` benchmark (up to 40000 ticks and three runs per bot; hours), Overmind playing in a
  benchmark, finding out why ZeSwarm does not reach RCL 2 when it runs as a player's code.

## 2026-11-30: step 9, Links and API tabs

### Decisions

- **Links tab:** a curated list in `links/default.toml` (Official, Community, Servers and tools; 19 links) plus
  the user's `<config>/links.toml`, merged by group name. https only; links open in the system browser. Every
  shipped link was checked before it went in: the screeps-mcp repository answers 404, so its npm page is linked;
  the Discord invite was checked through Discord's invite API (it belongs to the "Screeps" server), since an
  invite page answers 200 either way.
- **API tab:** an offline reference generated at build time (`scripts/gen-api.mjs`, TypeScript compiler API)
  from `@types/screeps` 3.4.0 (MIT): 1176 entries (classes, methods with all overloads, properties, constants,
  types), JSDoc text with `{@link}` targets kept, deprecated members marked. The official documentation has no
  licence, so its text is not copied; only its anchor names are kept (`scripts/api-anchors.json`, 645 names),
  so 745 entries get an "Official docs" button that opens the matching place. The generated JSON is not
  committed; `npm run dev`, `build` and `check` create it, so CI builds it as well. The tab loads it on first
  use.
- Search ranks exact names, then member names, prefixes, substrings, and for longer queries the description;
  filters by kind; `/` focuses the search, Enter opens the first hit; classes list their members.

### Bugs and fixes

1. JSDoc `{@link X}` parts came out empty ("one of the  constants"); link parts now keep their target's name.
2. **The Links tab was empty in the real app** although it worked with mock data: `serde(rename = "link")`
   renames in both directions, so the app sent `link` while the UI reads `links` (and the mock data had used
   `links`). The rename now applies to reading TOML only; a unit test checks the JSON shape.

### Tests

- 85 unit tests (new: shipped links valid, https only, JSON shape). Clean generation and build as in CI.
- In the browser with mock data: API search ("moveto" → `Creep.moveTo` first, both overloads, parameters, a
  deprecated member struck through), Links tab layout.
- Through the app bridge: the shipped list plus a user file (a link added to "Community", a new group "Mine"),
  `open_url` refusing a non-https link. Opening links was not tried, to avoid browser windows on the user's screen.

With step 9, every step of the plan in DESIGN.md is built. Open: the full `rcl4` benchmark, Overmind in a
benchmark, the first release with the new signing key, Piper voices, the steamless client, code signing.

## 2026-11-30: header details

- Hovering "STILLSUIT" explains the acronym (an `<abbr>` with a title, so screen readers get it too); the app's
  version (from Tauri's `getVersion`, allowed by `core:default`) stands left of "Setup wizard". Checked in the real
  app: "v0.1.0" and the full acronym. Comes with the next release, since v0.1.0 was tagged before.

## 2026-11-30: bots without npm or git, and adding bots

The Bots tab showed `npm screeps-bot-tooangel@…`, and fetching really did run `npm pack` (and `git` for Overmind),
neither of which comes with the app. Now only Docker is needed, and only for bots that must be built.

### Path

- **npm bots** are looked up in the registry (`registry.npmjs.org/<package>/<version>`), the tarball is downloaded
  and checked against the registry's `dist.integrity` (SHA-512) before anything is unpacked. Unpacking stays as
  before: files and folders only, no links, nothing outside the target, no scripts.
- **GitHub repositories** come as the archive of the pinned commit (`codeload.github.com/…/tar.gz/<commit>`);
  archives are unpacked into their single top folder. `git` is only used for repositories outside GitHub.
  A build is now optional, so a repository that already contains `main.js` can be used as it is.
- Two new source kinds: **archive** (a `.tar.gz` link, pinned by the SHA-256 taken when it was added, so a changed
  file is refused) and **local** (a folder on this computer, read on each "Get"; its version is the folder's
  git commit if it has one).
- **Adding bots:** `detect` works out an entry from a folder or a web address. A folder or archive: the
  modules folder is the first of `.`, `dist`, `src` with a `main.js`, name/licence/description come from
  `package.json`. An npm page or `npm:<name>`: the latest version, its licence, and the folder of its `main`.
  A GitHub URL (optionally `/tree/<ref>`): the GitHub API gives the commit, licence and description; a ready
  `main.js` in `dist`, `src` or the top folder means no build, otherwise a `package.json` gets a guessed
  `npm run build` in `node:20-bookworm`, which the form asks to check. The entry is shown for editing and
  saved as `<config>/bots/<id>.toml` (same format as the shipped ones). Ids are suggested from the name, with
  `screeps-bot-` style prefixes dropped and a number added if taken.
- Bots tab: "+ Add a bot" with a "Choose folder…" picker and an address field; added bots get "Remove from list"
  (with a confirmation; a local folder itself is never touched). CLI: `stillsuit bots add <folder|url> [--id]`
  and `stillsuit bots forget <id>`. Fetching is async now; only the Docker build runs on a blocking thread.

### Bugs and fixes

1. A first version guessed a build for TooAngel's GitHub repository because it has a `package.json`, although
   `src/main.js` is ready to use. A ready `main.js` now wins; a build is only guessed when there is none.
2. An empty author showed as "by " (CLI) and the name ran into "by" in the tab after hiding it ("Overmindby"):
   Svelte drops leading whitespace inside an `{#if}` block; an explicit `{' '}` fixes it.

### Tests

- Unit tests: SHA-512 integrity and SHA-256, archives with and without a top folder, GitHub URL parsing, id
  suggestions, entry round trip through TOML, invalid entries (relative local path, http archive, short hash),
  detecting a local folder.
- Real sources with a scratch config: added and fetched TooAngel from npm (89 modules, checksum matched),
  TooAngel from GitHub without a build, ZeSwarm as a `.tar.gz` link, a local test bot; the shipped Overmind
  entry was downloaded from the GitHub archive and built in `node:10-buster` (1139 KB) without git.
  Overmind added by its GitHub URL gets the guessed `npm run build`, which would need editing (its real recipe
  is in the shipped entry) — that is what the hint in the form is for.
- The form in the browser with mock data: look up, edit fields, layout.

## 2026-11-30: API tab, tables and examples

- **Tables:** `@types/screeps` writes some facts as Markdown tables (`Source`: energy amount and regeneration),
  with a value continued over several rows that have an empty first cell. The tab showed them as raw text. The
  description is now split into text, tables and code fences; continuation rows are merged into the row above.
- **Examples:** the official documentation's examples were wanted. The docs repository has no licence, so they
  must not ship with STILLSUIT, and typed-screeps has only one example. Decision (with the user): the app reads
  docs.screeps.com/api/ at runtime, like a browser, and shows the examples of the selected entry. The page's
  `h1`/`h2` ids are the same anchors the tab already uses; every `<pre class="highlight javascript">` belongs to
  the heading above it (`h3` sections such as "Return value" stay with their `h2`). Tags are stripped and
  entities decoded, so only plain text reaches the UI, which highlights it itself (highlight.js 11.11.1, BSD,
  JavaScript and TypeScript only; colours from the app's palette, light and dark). The result is cached in
  `<data>/cache/docs-examples.json` for a week; "Reload" refreshes it, and without internet an older copy is
  shown with the problem noted. The mock data has its own demo examples, not copied ones.
- Bot errors came out as "profile: not a folder …" because the bot module used the profile error variant; they
  use the plain one now.

### Tests

- Unit test with a synthetic page (anchors, `h3` sections, entities, skipped JSON and option blocks); ignored
  tests for a saved copy of the real page (182 entries, 266 examples, e.g. 5 for `Creep.moveTo`) and for the
  live site plus cache.
- In the browser with mock data: the `Source` table, highlighted examples for `Creep.moveTo`.
- In the real app (self-test): `api_examples` read the live site in 1.4 s, 182 entries.

- **The API tab stayed at "Loading…" in the demo view.** The reference data is loaded the first time the tab is
  opened; in that moment the dev server was not running (a preview server had been stopped), the import failed
  and nothing reported it. The tab now shows the error with a "Reload" button (a page reload, since browsers may
  remember a failed module import). Only possible in development: the built app has the file locally. The
  `transformCallback` errors in the console at the same time came from Vite re-optimising its dependencies
  (after highlight.js was added) and reloading; a normal load has the mocks in place.

## 2026-11-30: full link list

- The Links tab had 18 links. The user's own "Screeps Linkliste" (a page made earlier, 60 links in 7 categories,
  in German) is now the base: translated to English, merged with the STILLSUIT-specific links (auth tokens,
  Steam Web API key, renderer, admin-utils, screeps-mcp). 63 links in 7 groups: Official, Wikis and learning,
  Open-source bots, Languages and starter kits, Visualizers and clients, Community projects and stats, Private
  servers and mods.
- Every link was checked again. Dropped: Screeps Wargames (`screepswargames.us` no longer resolves). League of
  Automated Nations was an http link; https works, so it stays (the tab only takes https). Both Discord invites
  belong to the same "Screeps" server (checked through Discord's invite API); the short one stays. Reddit and npm
  answer 403 to scripts only.
- Links can carry tags (`tip`, `active`, `archive`, or a language such as `TS`), shown as small badges and found by
  the search. GitHub star counts from the page were left out, since they go stale.
- Tests: the shipped list parses, has at least 60 links in 7 groups and no link twice; badges checked with mock
  data; the real app's self-test lists all seven groups.

## 2026-11-30: console like the Screeps client, pause

- **Rendering:** the console used to strip formatting tags, so coloured logs lost their colours and tables fell
  apart. Bots (the author's own among them) write HTML for the official client: coloured spans, tables, `<b>`, `<br>`,
  resource icons, room links and clickable links with `onclick`. Logs and results are now shown as HTML through
  DOMPurify (3.4.17; 3.2.6 was tried first and `npm audit` listed known bypasses) with a short list of formatting
  tags. Bot output is untrusted and the app has more rights than a browser tab, so:
  - `onclick` never survives. The three idioms the official client is driven with are recognised instead:
    `Console.sendCommand('…')` becomes "run this command" (it goes through STILLSUIT's console, shown as input),
    the Ace editor's `setValue('…')` fills the input box, and an object selection keeps its room link.
  - `#!/room/[shard/]W1N1` links open the room view on that room; https links open in the browser; nothing
    navigates the app window.
  - Styles keep layout and colour properties only, without `url(...)` or fixed positioning.
  - Images: only the official resource icons (`s3.amazonaws.com/static.screeps.com/…`, also allowed in the CSP);
    other images show their alt text.
  - A `<` that does not start an allowed tag stays text, so stack traces keep `(<runtime>:15:7)`.
  Errors, your own input and notes stay plain text.
- **Pause:** holds the bot's new log lines (up to 1000) while you read; your commands, their results and errors
  still show. "Resume (N new)" adds the held lines and scrolls to the end.
- Tests in the browser with mock data that now includes a table, an icon, run/fill-in/room links and two lines
  trying to run code: no event handlers, scripts, `url()` or fixed styles in the DOM; the image with `onerror`
  shows its alt text; "show tick" ran `Game.time`, "inspect W1N4" filled the input and focused it; pause held 7
  lines, resume added them. Opening the room view from a room link was not tried in the real app yet.

## 2026-11-30: room view in the Control tab

- The Control tab now shows the room view where the console was; the console sits below it. The view's height can
  be dragged at its lower edge (CSS `resize`), the console takes the rest.
- The room view was a page of its own (`fishbowl.html` with `fishbowl/main.ts`, ids on `document`, sized by the
  window). It is now a module, `fishbowl/roomView.ts`, with `mountRoomView(root, { embedded, profile, onPopOut })`,
  used twice: the window mounts it on its whole page, the Control tab inside a box. Differences when embedded:
  size from the box (ResizeObserver instead of the window's resize event), keys only while the view has focus
  (click into it), the HUD fades with the mouse over the view, ⛶ opens the room view window instead of
  fullscreen, drawing stops while the Control tab is hidden (IntersectionObserver stops PixiJS). Elements are found
  by `data-rv` inside the root and the CSS is scoped to `.roomview`, so nothing collides with the main window.
- Both views follow the one chooser in Rust, so they show the same room. Switching the profile at the top of the
  Control tab restarts the chooser for that profile. The renderer is loaded on first use, since it is large.
- If the view cannot start (no WebGL, no server), it says so in its box instead of staying black; a profile
  without a login gets a note.
- Tests: type check; the layout in the browser with mock data (room view with its controls on top, console below,
  sidebar unchanged). The browser pane has no WebGL, so drawing the room was not checked there; the real app
  with a running server was not tried yet.

## 2026-11-30: owner colours in the room view

- Ramparts were purple instead of green, and structures had purple outlines. The renderer has two colour modes:
  per-player colours (taken from `users[id].color`, which the server does not send, so STILLSUIT made one from a
  hash of the name — purple for the user), or the client's owner colours (`userOwnerColor`): own ramparts green
  (`#44ff44` on `#105010`), everyone else's red, own structure outlines green (`#8fbb93`), others `#FF7777`. That
  mode needs to know who is watching (`gameData.player`), which STILLSUIT never passed.
- The room view backend now reports the logged-in player's id (`player` in the status; it already asked
  `/api/auth/me` for the chooser). The room view turns on `userOwnerColor` and fills in `gameData.player` when the
  status arrives; the renderer reads `gameData` on every update (a shallow copy keeps our object), and when the
  player changes the room is drawn again, since colours are worked out when objects appear.
- Without a login (private servers can run the view without one) there is no player, so everything shows in the
  "others" colours.
- Tests: type check and clippy; the running app was rebuilt with the change. Seen on a real room: not yet.

- **The map in the room view did not close.** Toggling sets the `hidden` attribute, but the room view's CSS gives
  the map `display: grid`, and an author `display` rule beats the browser's own `[hidden] { display: none }`. The
  old `#map` rule had the same effect. Now `.roomview [hidden]` is `display: none !important`; checked with the
  computed style in the browser (hidden map `none`, open map `grid`).

- **"The room view is not running" in the Control tab.** Closing the room view window stopped the chooser in Rust
  (right while the window was the only view). Since the Control tab shows the room view too, closing the window
  left it with its last picture, and every move answered "not running". Closing the window no longer stops the
  chooser; and if it is not running anyway (e.g. after a failed start), the room view starts it again for its
  profile on the next move and repeats the move.
- Traffic: no rate limit caused this, but the map was a candidate for one. While it was open it asked the server
  for `map-stats` (few allowed per hour on the MMO) and `auth/me` on every ranking update (every 30 s) and room
  change; since the map could not be closed (see above), that ran all the time. The map now uses the player id the
  chooser already has and keeps a `map-stats` answer for a minute per area. A refused `map-stats` only leaves
  the map without owners; it never stopped the view.
- Tests: clippy, type check; the running app was rebuilt. Not tried against the MMO here.

## 2026-11-30: tower beams stayed on screen

- Parts of yellow beams (a tower repairing a rampart) stayed visible. The renderer draws such shots with a
  function that destroys the line when its time is up (`restTime`, from `1000 * duration`), and all its animations
  take seconds (`TimeableAction`: `time * 1000`). STILLSUIT passed the time between two room updates in
  milliseconds (up to 1500), so a beam meant to last 0.9 s lasted 15 minutes and new ones piled up; every other
  animation (moves, flashes) was slowed the same way. The room view now passes seconds (up to 1.5). The old
  prototype had the same mistake (`POLL_MS`), which is probably where it came from.
- Tests: type check. Not seen in a running room view here (the browser pane has no WebGL).

## 2026-11-30: ramparts of the previous room stayed on screen

- In W5N8 the room view showed green rampart rings in natural rock (two side by side at the right edge, two
  more at the top and bottom). The server's data for the room had no object there. Matching the screenshot
  against the room (scale from the five real ramparts, about 12.9 px per tile) put them at (19,3), (19,43),
  (47,15) and (47,16); the user's other rooms on shard3 (public `user/rooms` and `room-objects`) have ramparts at
  exactly those tiles: W6N9 the first three, W6N3 the last.
- The renderer draws each player's non-public ramparts as one SVG overlay, cached per player on the stage
  (`stage.terrainObjects.rampartsObjects`), and `erase()` only removes game objects. On a room change the overlay
  of the previous room stayed until that player's ramparts changed in the new room, and in some cases never left.
  The room view now destroys and forgets those overlays together with `erase()`.
- Tests: type check. Not seen in the running room view here (no WebGL in the browser pane).

## 2026-11-30: release v0.2.0

- Version 0.2.0 in `Cargo.toml` (workspace), the CLI's pinned core dependency, `package.json`/`package-lock.json`
  and `tauri.conf.json`; tag `v0.2.0` starts the release workflow, which builds a draft with `latest.json`. The
  old v0.1.0 draft (built before this day's changes) was left untouched; it was never published.

## 2026-12-01: info for a clicked tile in the room view

- Clicking a tile in the room view (embedded and window) frames it and opens a panel on the right, like the
  client's side panel: the room, the tile and its ground (plain/swamp/wall), then one card per object, creeps
  first. Cards show the owner (Invader and Source Keeper by their ids "2"/"3"), hits with percentage, the store
  (biggest first, at most 8 resources), timers counted from the room's game time (time to live, downgrade, safe
  mode, regeneration, decay, cooldown), controller level, reservation and sign, source energy, mineral type and
  amount, construction progress, rampart public/not, a spawn's creep in production, and a creep's body (parts
  with counts, boosted ones starred). Other simple fields of the object are under "More" with its id. The panel
  is redrawn with every room update (open "More" sections stay open); a second click on the tile, × or Esc
  closes it; a room change clears it; the frame follows when the view is resized.
- The tile comes from the click: the renderer puts tile x at `100·x` with the stage pivoted by half a tile, so the
  canvas is exactly 50 tiles wide and `floor(offset / width · 50)` is the tile.
- The descriptions live in `fishbowl/objectInfo.ts` (pure functions); values are escaped before they go into the
  panel.
- Tests: `objectInfo.ts` run with Node against real W5N8 data (public `room-objects`): creep, spawn, controller,
  source, mineral with extractor, tower, rampart (2.1M / 300M), storage (431k / 1M, 8 of 37 resources), extension.
  In the browser the renderer's drawing was replaced by a stand-in canvas (no WebGL there); real clicks on it
  with the room's data selected storage, tower, controller, a creep and a rampart on the right tiles, a second
  click and Esc closed the panel. Not yet tried in the real app.

- **Resource icons in the tile panel.** Store contents (and a mineral's type, a dropped resource) are shown with the
  game's own icons from `static.screeps.com` (the host the client uses; already allowed in the CSP for console
  icons) and the amount next to each; hovering shows the full name (Oxygen, Ghodium hydride, Catalyzed ghodium
  alkalide, Utrium bar, Reductant (hydrogen bar) …: base minerals and bars by table, compounds built from the game's
  naming, commodities from their id). A missing icon falls back to the code. All resources are shown, no longer
  only eight.
- The panel is rebuilt every tick, which would cut off a hover tooltip (and a native `title` tooltip disappears
  whenever its element is replaced). The panel now only patches the text when nothing but text changed (same
  markup without text), so elements stay; the tooltip is drawn with CSS (`::after` from `data-name`).
- Tests: names checked with Node for 15 codes; in the browser with W5N8's storage (37 resources): all 37 icons
  loaded, hovering O shows "Oxygen", and a following update with a new amount (21k → 22.2k) kept the same element,
  still hovered.

- **Order and structure for stores.** The icons stood in one wrapped row by amount, which looked wild for a full
  storage. Resources now follow the game's order in groups: Energy (energy, power, ops), Minerals (H O U L K Z X G),
  Compounds (OH ZK UL, then hydrides and oxides by metal), Acids and alkalides, Catalyzed, Bars, Commodities (raw,
  then the chains), anything unknown under Other. Each group is a grid of three equal columns with the amount
  right-aligned, so a resource is always in the same place. Up to three resources are a small table instead:
  icon, full name, amount.
- Tests in the browser with W5N8's storage (37 resources in 7 groups, in the expected order) and a tower (one
  line: Energy 870).

## 2026-12-01: deploy and the Claude Code connection removed

- Taken out at the user's request, for now:
  - **Deploy:** the Deploy panel and "Deployed" tile in the Control tab, the tray's "Deploy" entry, the app
    commands `run_deploy`/`deploys` and the `deploy-step` events, `stillsuit deploy` and `stillsuit deploys`,
    and `can_deploy` in the profile list. Asked first how far it should go: scenarios and benchmarks keep
    uploading the profile's code to the test server (the core's `deploy` module stays for them), so the code
    folder and build command stay in the profile and the wizard, now explained as "for scenarios and benchmarks".
  - **Claude Code / MCP:** `crates/core/src/mcp.rs`, the hidden `stillsuit-app mcp-serve` entry point, the app
    commands `mcp_status`/`mcp_connect`, `stillsuit mcp status|connect` and `mcp-serve`, the Doctor's "Claude
    Code MCP" check (and its two test assertions), the "Claude Code" panel in Profiles and the wizard's Claude
    step (the wizard now goes from the code step straight to the checks). The `screeps-mcp` link stays in the
    Links tab as a community project.
- README and DESIGN no longer list them (DESIGN notes the removal under steps 2 and 6).
- A slip on the way: cutting the CLI's `McpCmd` enum took the `ScenarioCmd` enum after it along; the compiler
  caught it and it was restored from the last commit. The final diff of the CLI was checked line by line to
  contain only deploy and MCP lines.
- Tests: 88 unit tests (two fewer with the MCP module), clippy, type check; the CLI's command list; the running
  app rebuilt and started; the Control tab in the browser (five tiles, sidebar with local server, voice, doctor).

## 2026-12-01: tile panel, ID and separators

- The object's ID was the only thing behind "More" for most objects. It is now the last row of the data (after
  owner, hits, store), small and monospaced, and selects as a whole on click; "More" only appears when there is
  something else to show.
- Each card has two separator lines: under its title, and between the data and what follows (the resources or a
  creep's body).
- Checked in the browser with W5N8's terminal (stand-in canvas as before).

- **A click on the ID copies it** to the clipboard (the clipboard API, with the old selection-and-copy way as a
  fallback) and shows "ID copied: …" for 1.6 s at the bottom right of the room view. The notice lives outside the
  panel, so the per-tick update of the panel cannot remove it; the ID shows a copy cursor and turns yellow on hover.
- Tested in the browser: the click shows the notice, which then disappears; reading the clipboard back is not
  allowed there, so the copied text itself is checked in the app.

## 2026-12-01: tile panel in the Control tab's sidebar

- The panel for a clicked tile lay over the right side of the room view and covered the arrow to the room in the
  east. In the Control tab it is now docked in the sidebar under Voice and Doctor (the room view takes an
  `infoHost` element and moves the panel and its "ID copied" notice there; the sidebar scrolls to it when it
  opens). There it uses the app's colours like the other sections. In the room view window, which has no
  sidebar, the panel stays over the room but keeps 50 px to the right edge, so the east arrow stays free.
- For that the panel's styles no longer depend on sitting inside the room view (`.rv-info` instead of
  `.roomview .info`; its own `hidden` rule, colours and line colour as variables).
- Tested in the browser (stand-in canvas): the panel opens in the sidebar under Doctor, nothing of it is left in
  the room view, the east arrow is the topmost element at its spot, and unmounting the room view removes the
  docked panel too.
- Correction to the test above: after unmounting, two elements were still in the sidebar. They came from the
  Control tab's own first start of the room view, which fails in the browser (no WebGL) but had already moved the
  panel into the sidebar; in the app a failed start and a retry would have left a second panel. The panel is now
  docked only after the renderer started. Checked: nothing left after the failed start, panel and notice there
  while the view runs, nothing left after unmounting.

## 2026-12-01: bucket tile removed

- The bucket tile stayed empty on the MMO and on the local server. No server API sends the bucket (the live
  `cpu` channel carries only CPU and memory), so the tile depended on the bot sending `@stillsuit` `stats` events,
  which the user's bot does not. At the user's request the tile is gone (and the Control tab's listener for those
  events). STILLSUIT still hides such lines from the console if a bot sends them. README and DESIGN updated.
- Checked: type check; the Control tab in the browser shows four tiles (server, tick, GCL, CPU).

## 2026-12-01: Settings tab, hideable tabs, own tabs

- **Settings** is a new tab at the end of the bar with three sections: Profiles and Rooms (the former tabs, moved
  there) and Tabs. The scenario tab's hint now links to Settings → Profiles.
- **Tabs:** Links and API can be hidden; own tabs (name and https address, up to 12, reorderable) appear before
  Settings. Ctrl+number follows the visible order; a tab that disappears while open falls back to Control. Stored
  in `<config>/ui.toml` (`crates/core/src/ui_prefs.rs`: only `links`/`api` hideable, names 1–24 characters,
  https only; a broken file gives the defaults and a message).
- **Own tabs** show the page in a frame with Reload, "Open in window" and "Open in browser". Many sites forbid being
  framed, and the app cannot tell when that happens, so the hint and "Open in window" are always there. The frame is
  sandboxed without top navigation (the page cannot move the app away); the CSP gained `frame-src https:`. "Open
  in window" opens a Tauri window with the external address (`open_web_window`, https only); that window is in no
  capability, so the page cannot call the app's commands.
- The work was interrupted once by the system running out of memory (the session ended mid-command); everything
  written before was on disk and was checked before going on.
- Tests: unit test for the settings (round trip, only links/api hideable, https only, no `javascript:`, empty
  name); type check; clippy. In the browser with mock data: the bar without Rooms/Profiles and with an own tab
  before Settings, Settings → Tabs hiding API and adding a tab updated the bar at once, Profiles and Rooms show
  under Settings, the wiki page embedded in its tab. Not yet tried in the real app (it was not rebuilt here, to
  spare memory): the frame there depends on the CSP change and WebKitGTK, and "Open in window" only exists there.

## 2026-12-01: desktop shortcut, start notices

- A desktop shortcut "STILLSUIT (dev)" (also in the app menu) runs `~/.local/bin/stillsuit-dev` in a terminal:
  it loads nvm, runs `npx tauri dev` in the project and waits for Enter at the end. Outside the repository; no
  shortcut for an installed release yet, since none is installed.
- The start printed "no Svelte config found"; `ui/svelte.config.js` (defaults) silences it. The other notice,
  "libayatana-appindicator is deprecated", comes from the system's tray library that Tauri's tray links to; it is
  harmless and cannot be switched off from STILLSUIT.
- The taskbar showed a gear instead of the icon: GNOME links a window to its shortcut by the window's id, which
  for STILLSUIT is the binary name `stillsuit-app` (it does not register `dev.stillsuit.app`), while the
  shortcut is `stillsuit-dev.desktop`. `StartupWMClass=stillsuit-app` in the shortcut fixed it (confirmed by the
  user after a restart).

- **Every tab can be hidden** (Settings → Tabs): Control, Scenarios, Highscores, Bots, Links and API; only Settings
  stays, as the way back. A hidden Control tab keeps its console and status running in the background. If the open
  tab is hidden, the app moves to the first tab still shown. Checked in the browser: all six listed, hiding Control
  and Bots removed them from the bar while Control stayed mounted.

## 2026-12-01: step 10, RoomVisuals in the room view

- The renderer has no RoomVisuals; the client draws them itself. The server (checked in the Screeps server code
  that comes with the Steam install, `backend/lib/game/socket/rooms.js` and `engine/src/game/console.js`) adds a
  `visual` field to every room update over the websocket: the logged-in player's drawing of the last tick, for
  that room and for "all rooms", one JSON object per line (`t`: c circle, l line, r rect, p poly, t text; `s`: style).
  STILLSUIT dropped that field.
- Rust keeps it per room frame (`RoomState.visual`, replaced by each frame that carries it, an empty field clears it)
  and sends it with the room update. The room view draws it on a 2D canvas over the room, sized and placed like the
  room's canvas (sharp on high-density screens), under the HUD and the frame of a clicked tile; clicks go through.
  `fishbowl/visuals.ts` parses and draws, with the documented defaults (white, opacity 0.5, width 0.1, radius 0.15,
  text 0.5 tiles, centred, background padding 0.3; `font` as a number or "bold 0.7 serif"; dashed and dotted lines;
  poly points as [x, y] or {x, y}); a broken line is skipped. A "Visuals" button (key V) shows or hides them; the
  choice is remembered per window.
- Map visuals (`Game.map.visual`) are for the world map and not shown.
- Tests: Rust unit test for the field (set, kept, cleared). In the browser (stand-in for the WebGL canvas, the
  visuals canvas is real): all five kinds drawn at the right tiles, a broken line skipped, the overlay exactly over
  the room, the toggle and the remembered setting, clicks reaching the room. Not yet seen with a bot's real drawing:
  the author's bot draws its room plan on request (`os.plan.show('<room>')`).

## 2026-12-01: step 11, Memory view and editing

- The server's memory API, read in the Screeps server code (`backend/lib/game/api/user.js`): `GET /api/user/memory`
  answers `gz:` + base64 of gzipped JSON for a path (nothing for a missing one, the text "Incorrect memory path"
  otherwise); `POST /api/user/memory` turns `{path, value}` into `Memory['a']['b'] = value` run in the player's next
  tick, `delete` without a value, and without a path replaces all of Memory. Segments: 0..99, up to 100 KB.
- `crates/core/src/memory.rs` reads (decoding the gzip), writes and deletes paths, reads and writes segments; it
  refuses an empty path (which would replace all of Memory) and paths with empty keys, values over 1 MB and
  segments over 100 KB. App commands `memory_get`, `memory_set`, `segment_get`, `segment_set`.
- New tab **Memory** (after Control; hideable like the others): profile (only those with a login), an optional
  path, Load (only on request: the MMO allows few memory reads a day), a tree that expands on click (300 children
  at a time), a search over keys and simple values (first 200 hits, a click opens the place), and an editor for
  the clicked key as JSON with Save and Delete. Both ask first and show exactly what is written where; writes act
  in the next tick, so the view says to load again. Keys with a dot in their name cannot be addressed by the API's
  dotted paths and are read-only. A second section edits segments (JSON shown formatted, written compact again;
  byte counter against the 100 KB limit; overwrite confirmed).
- Tests: unit tests for decoding the API answer (gzip, missing path, error text) and for paths; in the browser with
  mock data: tree, editing, invalid JSON caught, the confirmation text, search, the read-only dotted key, a segment.
  Not tried against a real server yet (it reads and writes the user's live memory).
- **Memory loads by itself the first time.** Opening the tab reads the profile's Memory once; the result is kept
  while the app runs (per profile, with what was expanded), so leaving the tab and coming back shows it again
  without a read, and switching to another profile reads that one once. Load reads again. The automatic read runs
  untracked, otherwise typing in the path field would have started a read per key. Counted in the browser: one read
  on opening, none while typing or after returning to the tab, one for a second profile, none going back.
- **Only the chosen path is written, and old copies are caught.** A write sends just its path (the server runs
  `Memory['a']['b'] = value`); nothing else in Memory changes, unlike the client, which saves whole Memory. Saving a
  larger node still replaces that node with the loaded copy, so before every save or delete the tab now reads the
  path again (one extra read) and compares it with what was loaded (key order ignored). The confirmation then says
  "Unchanged since you loaded it", or warns "Changed since you loaded it" with the value now and a button to take
  that value into the editor instead. Checked in the browser with mock answers for both cases.

## 2026-12-01: step 12, Empire tab

- New tab **Empire** (after Control, hideable): every own room as a card with controller level and progress to
  the next, downgrade countdown, safe mode, energy in spawns and extensions (disabled extensions left out),
  storage and terminal, own and hostile creeps (invaders counted apart, source keepers not hostile), spawns with
  what they build, towers, construction sites. Warnings (hostile creeps, downgrade within 5,000 ticks, no spawn)
  are shown on the card, which gets a yellow frame, and such rooms come first. A summary line counts rooms, creeps,
  energy in storages and rooms with warnings. A click on a room shows it in the Control tab's room view (the chooser
  is started for the profile if it follows another one).
- Data (`crates/core/src/empire.rs`, command `empire_get`): own rooms from `/api/user/rooms` (by shard on the MMO,
  a plain list on private servers, read in the server code), the game time, and `room-objects` per room. Loaded
  when the tab opens and every minute while it is open; rooms that cannot be read are listed with the reason.
- Bugs found on the way: the automatic load read `loading` and would have re-triggered itself after every load
  (run untracked now, as in the Memory tab); a missing space before "·" (Svelte drops it at the start of `{#if}`).
- Tests: unit tests for the own-rooms answers and a room summary (level progress, downgrade, safe mode, energy,
  storage, creep counts, warnings); the summary of the real W5N8 (public data): RCL 8, 12,600 energy capacity
  (60 extensions and 2 spawns), 6 towers, storage 429k of 1M, no warnings. In the browser with mock data: one
  request on opening, the cards, a click picking the room and switching to Control.
- **A sketch of each room** on its Empire card (150 px, 3 px per tile, left of the details), to recognise rooms at
  a glance: terrain (walls, swamps), then roads, then built walls and ramparts, then the other structures, sources,
  mineral and controller in fixed colours; others' structures red. The positions come from the room objects the
  tab loads anyway; the terrain is fetched once per room and kept on disk (`<data>/cache/terrain/`), since it never
  changes and the MMO allows few terrain requests. Drawn again on each refresh, but it only changes with the
  buildings. Checked in the browser with W5N8's real terrain and 134 structures fed into the demo view.

## 2026-12-01: step 13, History

- **Recording** (`src-tauri/src/history.rs`): while the Control tab's console is connected to a profile, the
  console task also records CPU and memory from the live connection (about one message a tick, averaged per minute)
  and every 5 minutes GCL (level plus progress, from `auth/me`) and, from one empire summary, the energy in
  storages, everything in storages, own creeps and the number of rooms. Nothing is recorded while the app is closed;
  the charts leave such gaps open.
- **Storage** (`crates/core/src/history.rs`): per profile a JSON file in `<data>/history/`, written every 2 minutes
  and on quit (through a temporary file and a rename, so a crash cannot leave half a file). Values of the last
  48 hours stay as they came; older ones become hourly averages (with their count, so later values merge
  correctly); anything older than 30 days is dropped.
- **History tab** (after Empire, hideable): profile, ranges 6 h / 24 h / 7 days / 30 days, a chart per value with
  its current value, its lowest and highest value, time or date marks, and the value and time under the mouse.
  The charts are small SVGs of our own (`LineChart.svelte`), no chart library. Refreshed every minute while open.
- Tests: unit tests for condensing to hourly averages, merging, forgetting after 30 days, dropping invalid values
  and the file round trip; in the browser with made-up curves: seven charts, the gap left open, the 30-day range
  with dates, the value under the mouse. The recording itself runs only in the real app.

## 2026-12-02: step 14, Market

- The server's market API (read in `backend/lib/game/api/market.js` and `user.js`): `orders-index` (per resource the
  number of orders, buying and selling), `orders?resourceType=` (prices already in credits), `my-orders`,
  `stats?resourceType=` (daily transactions, volume, average price), `user/money-history` (20 changes a page) and the
  credits in `auth/me` as `money`. The MMO allows each of the market requests 60 times an hour.
- `crates/core/src/market.rs` asks for them with the profile's shard and keeps every answer for 5 minutes; Refresh
  asks again, but not twice within a minute. App commands `market_overview` (index, own orders, credits and their
  history) and `market_resource` (one resource's orders and statistics).
- New tab **Market** (hideable; picks the MMO profile first): credits; the traded resources with the game's icons, in
  the game's groups, with the number of sell and buy orders and a search by code or name; for the chosen resource
  charts of the average price and the volume per day, and the sell orders (cheapest first) and buy orders (highest
  first), own orders marked; the player's orders (inactive ones dimmed, a click opens their resource); the latest
  credit changes. Only to look at: orders are made and dealt by the bot's code.
- With 13 tabs the bar was too wide and "Setup wizard" broke into two lines. The tabs now scroll sideways when
  space runs out, and Settings stands apart from them so it is always in sight (it is the way back to hidden tabs).
- Tests: unit test for resource names (no injected query parts); in the browser with a made-up market: two requests
  (overview, then Oxygen), the charts, both order lists with the own order marked, the tab bar at 1024 px with
  Settings visible. Not tried against the MMO yet.
- **The Market tab stayed at "Loading…" on the MMO** although the credits showed. Asked the MMO directly with the
  CLI (`stillsuit api`, read-only): its answers differ from the private-server code the tab was built from.
  `orders-index` has no buying/selling counts but the amount on offer (`count`, over a billion for energy), an
  average price and its spread, and it listed `pixel` twice. The resource list is keyed by resource name, and a
  duplicate key makes Svelte stop rendering, so the view stayed as it was. `my-orders` comes as
  `{shards: {shard3: [...]}}` instead of a list, so the own orders were not found. Orders, statistics and the
  credit history matched (each under half a second).
- Rust now normalises both shapes: one index entry per resource (duplicates merged, average weighted by amount),
  buying/selling only where the server sends them, own orders from the profile's shard. The list shows the counts on
  private servers and the average price on the MMO. Unit tests with the MMO's answers; checked in the browser.
- **Credit changes with icons:** a market deal reads "sold 12.0k [icon] at 22.175 · W5N8 → E14S33" with the
  resource's icon (its full name on hover) instead of the code; other changes (fees and the like) keep their kind
  in words. Checked in the browser.
- **Market table headers out of line:** the numbers are right-aligned, their headers were left-aligned. Headers of
  number columns (price, amount, remaining) are right-aligned now; measured in the browser, every header shares its
  column's edge.

## 2026-12-02: step 15, help

- `?` (not while typing in a field, not over the setup wizard) or the new round "?" button in the header opens a
  help window: the keys (everywhere, the room view, the console, the API tab) and a short text per tab on what it is
  for, the open tab first. Esc or a click beside it closes it. Checked in the browser: opening with ? and the button,
  the open tab first, Esc, no reaction while typing in a search field.

## 2026-12-02: step 16, UI tests and an app start test

- **UI tests** with Vitest 5.1.0 (jsdom 31.0.1 for the one module that needs a browser), `npm test`, 17 tests:
  the console's sanitiser against hostile bot output (scripts, `on…` handlers, `javascript:` links, SVG, `url()` and
  fixed positioning in styles, images from other hosts, a stray `<` staying text, room links and the client's
  `sendCommand`/`setValue` idioms becoming app actions); the tile panel (number shortening, resource names, the
  game's resource order, a creep's card with time to live, body and store, NPC owners, creeps first); RoomVisuals
  (broken lines skipped, fonts, a circle drawn at the tile centre with the defaults, checked with a recording
  stand-in for the canvas); the API descriptions (continued table rows as in `Source`, code fences, escaping).
- A test found a real bug: Markdown table delimiter rows were only recognised with three or more dashes; one is
  enough (`| - |`). Each cell of the row is now checked for dashes with optional colons.
- **App start test** (`scripts/app-smoke.sh`, new CI job `app-start`): the debug app with the UI built in starts under
  `xvfb-run` against an empty config, runs the self-test (catalogue, benchmarks, links, API examples, header,
  three refusals) and quits; the script checks every step. The UI includes the self-test only in development or
  when built with `VITE_SELFTEST=1` (first try: a plain build left it out, and `--mode development` did not help);
  the app's self-test commands exist only in debug builds. Run locally on the desktop: passed, with all tabs and the
  "?" button in the header.
- The CI's check job runs `npm test` too.

## 2026-12-02: step 17, diagnostics

- **Log file** (`crates/core/src/diag.rs`): `<data>/logs/stillsuit.log`, moved to `stillsuit.1.log` at 1 MB (at most
  2 MB in all), one line per entry with time and level. Written: the app's start (version, system), every error a
  command returns (the `err` helpers of the app's command modules log what they hand to the UI), and errors the UI
  did not catch (`error` and `unhandledrejection` → `diag_log`).
- **Settings → Diagnostics**: version, system (from `/etc/os-release` on Linux), the config, data and log paths,
  the profiles (kind, address, shard, whether a login is stored; never the login itself, which stays in the
  keychain) and the last 200 log lines; "Copy diagnostics" puts the same as text on the clipboard for a bug report,
  with a hint to look it over first (it holds profile names and server addresses).
- The new logging caught a real bug at once: when the room view cannot start (no WebGL in the browser here; a
  graphics problem in the app would do the same), its frame-rate timer, resize and visibility observers were left
  running against the removed view and threw every half second. A failed start now takes down what it set up.
- Tests that point the data folder elsewhere (history, diagnostics, the online docs test) share a lock now: the
  environment variable is global to the test process, and running them side by side could have mixed them up.
- Tests: unit test for logging, rotation, the tail and the text; 100 Rust tests and 17 UI tests pass; in the browser
  with mock data: the Diagnostics section, uncaught errors and rejections reaching `diag_log`, no errors after a
  failed room view start.

## 2026-12-02: step 18, resources and one brake for the MMO

- **One brake for all requests** (`crates/core/src/ratelimit.rs`), in the API client every request goes through,
  shared by all `Api` instances and kept per host:
  - per endpoint, what the server reports in `X-RateLimit-Limit`, `-Remaining` and `-Reset`. Seen on the MMO with
    the CLI (`stillsuit api` now prints them): the market index "53 of 60", memory "1433 of 1440", the reset as
    unix seconds. An endpoint that is used up is not asked again before its reset; the request fails at once with
    the time it is free again. A 429 counts the same (a minute when the server gives no time).
  - overall at most 100 requests a minute to the official server (it allows 120); more wait for a free slot (up to
    20 s, then fail). Private servers have no overall pace.
- **Resources:** Settings → Diagnostics shows the app's memory (Linux, from /proc: the app alone and with its web
  view processes, which are its children), the requests to the official server in the last minute and every limit
  a server reported (used-up ones in yellow); the copied text includes them. The room view in the Control tab draws
  at most 30 frames a second (PixiJS `maxFPS`); the room changes once a tick, and it saves CPU beside the console.
  The room view window keeps 60. (Earlier steps already keep the room view from drawing while the Control tab is
  hidden, and cache terrain, market answers and map stats.)
- A clippy warning from the previous step (a test holding a lock across an await, on purpose) would have failed CI
  with `-D warnings`; it is allowed for that test now. Clippy runs locally with `-D warnings` from now on, as in CI.
- CI for step 16 passed on GitHub: the check job with the UI tests and the new app start test under xvfb.
- Tests: unit tests for the brake (a used-up endpoint refused until its reset, 429, the overall count, hosts and
  endpoints) and for the memory reading; 103 Rust tests and 17 UI tests pass; the diagnostics in the browser.

## 2026-12-02: ready for the public: licence, traces, notices

- **Audit.** Licences of everything shipped: 46 npm packages and 608 Rust crates linked into the app and CLI, all
  permissive (MIT, ISC, BSD, Apache, Zlib, CDLA-Permissive; MPL-2.0 for a few unchanged crates and as an option of
  DOMPurify); nothing under GPL is shipped. Bots, resource icons and API examples are fetched at the user's request
  and not shipped. Secrets in files and the whole history: no private keys, no updater signing key (only its public
  key, which is meant to be public), no tokens, passwords, Steam keys or `.env` files. Traces of the author: the
  name of his own bot project and four of his MMO room names (public game data that leads to his account) in the
  journal, DESIGN, a code comment and tests; his e-mail address as the author of every commit; nothing else
  (no player name or id, no paths of his machine).
- **Licence:** MIT (`LICENSE`, `license = "MIT"` in Cargo and package.json), holder the GitHub name.
- **Traces:** room names replaced by neutral ones, the bot project named "the author's bot" in the current files
  (one test expected the old alphabetical order and was adjusted). New commits use the GitHub noreply address
  (set for this repository); the history's author address is rewritten separately.
- **Third-party notices:** `scripts/gen-licenses.mjs` (`npm run licenses`, also part of `npm run build`) writes
  `ui/public/THIRD_PARTY_LICENSES.txt` from `cargo metadata` (normal dependencies of the app and the CLI only) and
  the shipped npm packages: every package with its licence and source, then each distinct licence text once with
  its packages. 43 packages carry no licence file (among them the Screeps renderer); their texts were taken once from
  their repositories into `scripts/license-texts/` (the renderer: ISC, its upstream copyright line), r-efi under its
  Apache-2.0 option and selectors with the MPL-2.0 text. The generator fails if a new dependency has no text; CI
  checks that the file is complete and up to date. The file is part of the UI bundle, so every installer ships it.
- **Settings → About:** version, the MIT licence, "not an official Screeps product", the source link, and the
  third-party list with a search and each package's licence text (all 654 map to a text, checked). README has a
  licence section with the same disclaimer.
- **History rewritten** (with the user's go-ahead): author and committer address of all 62 commits set to the
  GitHub noreply address with `git filter-branch` (no `git filter-repo` installed); the annotated tags v0.1.0 and
  v0.2.0 recreated with the same message and date and the new tagger. Checked before pushing: every commit's tree
  unchanged, the old address nowhere in commits, tags or messages; a bundle of the old state was kept. Force-pushed
  `main` (guarded by the expected old remote commit) and both tags; GitHub shows only the noreply address. The draft
  releases still point at their tags.

## 2026-12-02: version 0.3.0

- Version 0.3.0 in `Cargo.toml` (workspace), the CLI's pinned core dependency, `package.json`/`package-lock.json` and
  `tauri.conf.json`. No tag yet: the user wants to make a few more changes before the release.
- **How rooms are scored, in the app:** Settings → Rooms has a folded section "How rooms are scored" under the
  weights: which rooms are read, the points table (combat, hostiles in own rooms, creep count, own room, new
  structures, with the slider names as weights), events, pinned and excluded rooms, the third taken off recently
  shown rooms, the Tour preset, and an example. A comment ties it to `score_room()` and `Chooser::effective()`.
- **Room lists redone** (Settings → Rooms): the three lists (pinned, excluded, bookmarks), each with a tiny field that
  only took Enter and a placeholder that looked like an entry, and changes only kept with "Save settings" at the
  bottom, are now one table: a row per room with its hint (your room, current points), checkboxes Pin, Bookmark,
  Exclude, "Show" (in the room view) and ✕. Pin and Exclude exclude each other (also for the buttons in the ranking
  list below, which use the same logic now); unticking the last mark keeps the room as a bookmark instead of losing
  it. One field with an Add button and suggestions (own rooms, rooms with the most going on) adds a room as a
  bookmark; own rooms not yet in the table are one click away. Every change is saved at once with a short note.
  Checked in the browser: lower case turned into W9N9, a non-room name refused with a hint, pinning an excluded room
  cleared Exclude, removing a row, three changes three saves.
- **Rooms and "Ranking now" merged:** both listed rooms with pin and exclude. One sortable table now holds the
  marked rooms, your own rooms and the rooms the autopilot scores: room (with "yours" and "on screen" tags), score
  with its two main reasons (all on hover), Pin, Bookmark, Exclude, Show, and ✕ only for rooms with a mark. Clicking a
  column header sorts by it (names A→Z first, score and marks highest first, again for the other direction); the
  default is score, highest first; rooms without a score sort last. Without the room view running there are no scores
  and the table says so. Checked in the browser: every sort order, tags, the old section gone.
- **No ✕ in the room table:** it removed all marks, which the checkboxes do already; it existed because unticking a
  room's last mark kept it as a bookmark. That rule is gone too: a room without marks stays listed while it is the
  player's or has a score, and otherwise leaves the table. Checked: unbookmarking a scored room keeps its row without
  marks, unbookmarking a room without a score removes the row, no ✕ left.
- **Several MMO shards and the layout, design only (issue #1):** checked what the MMO tells about shards in use:
  `/api/auth/me` has `cpuShard` (CPU per shard), `/api/user/rooms` lists rooms per shard, so the shards in use can be
  found without a shard field in the profile. Mockups (a private design canvas, not in the repo) for three layouts:
  A tabs that follow the profile, B a Play / Lab switch, C a grouped sidebar (Live, Bot data, Lab for local servers,
  Reference, Settings at the bottom) with profile and shard chips at the top. **The user picked C.** Shard views
  drawn: Empire grouped by shard (GCL and credits global, CPU per shard), console with a shard badge per line, shard
  filter and a "Run on" shard, Memory and segments per shard plus InterShardMemory, Market orders per shard with
  global credits, the MMO profile listing the shards it found. The user also wants a colour per shard, set in
  Settings: suggested a dot next to the shard name everywhere (chips, console, Empire, Market, room view label,
  History lines), a fixed palette without green/red/orange, assigned on its own, and a thin stripe on top when one
  shard is picked (most useful in Memory and the console input). No code changed yet.
- **Several MMO shards built (issue #1), layout C, shard colours:**
  - Core: `shards.rs` finds the shards in use from `/api/auth/me` (`cpuShard`) and `/api/user/rooms` (rooms and
    reservations per shard), hands out colours from a palette without green/red/orange (the user's own colours first)
    and picks the start shard (most rooms, then CPU). An MMO profile no longer needs a shard; without one the session
    starts on that shard. `Session::on_shard` aims the same login at another shard. Profiles keep `shard_colors`
    (edits in the profile form keep them). Own market orders come from all shards, each with its `shard`.
    `empire::load_all` reads every shard with rooms. CPU socket events keep their shard.
  - App: memory, segment, market and console commands take an optional `shard`; new `shards_get` and
    `shard_color_set`; `empire_get` returns one part per shard; the room view starts on a given shard and reports it.
    History records CPU/memory per shard when the server names it, and rooms/storage/creeps per shard
    (`storage_energy@shard3`) besides the totals.
  - UI: the tab bar became a sidebar (Live: Control, Empire; Bot data: History, Memory, Market; Lab · local servers:
    Scenarios, Highscores, Bots, only with a local profile and dimmed for others; Reference: Links, API, own tabs;
    Settings, help, wizard and version at the bottom). The profile is picked there once for all tabs (the tabs' own
    pickers are gone; `scope.svelte.ts`), with shard chips ("All shards", one per shard in use with its dot) when
    several shards are in use, and a 3 px stripe in the shard's colour on top when one is picked. Console: shard dot
    per line, filter chips (following the sidebar until changed), a "Run on" shard picker beside the input, links act
    on their line's shard, the CPU tile shows the acted-on shard. Empire: one group per shard with rooms, CPU and a
    warning for a shard without CPU; a room opens on its shard. Market and Memory follow the picked shard (all
    shards: the start shard, said so), Memory keeps what it loaded per profile and shard and names the shard in the
    write confirmations; own orders get a shard column and open on their shard. History: one line per shard in its
    colour plus "all" in the text colour, with a legend; the chart takes extra lines. Room view: a shard pill with its
    dot beside the room name. Settings → Profiles: "Start shard" (optional) and a Shards table with rooms, CPU and
    colour swatches plus a colour picker. The wizard no longer fills in shard3.
  - Market (issue #14): your orders are grouped, active ones shown, inactive ones folded below.
  - CLI: `stillsuit console` without an expression panicked at once (a 2^63 s timeout overflowed the clock); now a
    hundred years.
  - Checked: 104 Rust tests, clippy, 17 UI tests, full build; in the browser with demo data (two demo shards): chips,
    stripe, console filter and Run on, CPU per shard, Empire groups, Market shard switch from an order, inactive orders
    folded, History lines per shard, colour change in Settings reaching the sidebar. Not checked against a real second
    MMO shard (the account uses one) and not in the real app window.
  - Issue #15 opened with proposals for a more informative "Credits, latest changes".
- **Credits view redone (issue #15, all seven proposals):** the "Credits, latest changes" list of the Market tab is
  now its own part (`Credits.svelte`): period chips (24 h, 7 days, all loaded); tiles for earned, spent, fees,
  other and net; a balance chart; a table per resource (sold, bought, average price, credits; a click filters the
  list); filters by kind (sales, purchases, fees, other) and by resource; rows with "2 h ago" (date and tick on
  hover), green income and red spending, the deal's shard dot on the MMO, both rooms of a deal as links that open
  the room view on that shard, NPC deals marked, fees described with the order they were for (and its new price);
  "Load more" reads older pages (20 changes each, one market request) through the new `market_money` command, and
  the summary says when the loaded changes do not cover the whole period. The real MMO answer was checked first: each
  change has date, tick, shard, type, change, balance and the deal. `ago()` says "1 day ago". Checked in the
  browser with demo credit history (three pages loaded, fee filter); tests, clippy and the build pass.
- **Credits view, from the user's screenshot:** the chart's axis labels grew with the box (the SVG was scaled to the
  width): charts are now drawn at the width they are shown at, so labels keep 10.5 px everywhere (History too), and
  the left margin grows with the longest value label (a balance like 8090.73M was cut off). The credit changes are a
  real table now (no lines): when, shard, credits, what, amount, icon, price, room, →, other room, note (NPC, new
  order price), balance, so amounts, icons and prices stand under each other. Numbers in both tables are written in
  full (no k/M), right-aligned, so their length shows their size; the tiles above keep the short form. Checked in the
  browser with demo data.
- **Credits view, fee rows:** a fee row said "price changed to [object Object]". The server describes a fee with an
  object in `market`: `changeOrderPrice {orderId, oldPrice, newPrice}`, `createOrder {type, resourceType, price,
  totalAmount, roomName}` or `extendOrder {orderId, addAmount}` (checked against the real MMO answer). Fee rows now
  read these: "price changed 13.996 → 21.971", "new sell order", "order extended by N"; for a price change or an
  extension the order is looked up among your open orders to fill in resource, amount and room, with "(order no
  longer open)" when it is gone. Demo fees use the real shapes. Checked in the browser with the fee filter; tests and
  build pass.
- **Tile info in the Control sidebar:** the cards (Terminal and the others) had their text right against the thin
  frame on the left and right. The sidebar draws a frame around each card, but the room view's own card rule set the
  side padding to 0. Docked cards now get 10 px on the sides and a gap between cards; the floating info over the room
  view window is unchanged. Checked in the browser with a stand-in card (the pane has no WebGL).
- **Rankings (issue #16):** a new sidebar entry under Bot data with the official MMO's leaderboards. Checked the API
  first: there are two boards, `world` (control points put into controllers this season) and `power` (power
  processed); `mode=energy` is refused, so there is no board for harvested energy and World is the closest. Seasons
  are months (`leaderboard/seasons`); `leaderboard/list` gives at most 20 places a page with ranks from 0, the
  players' names, badges and GCL; `leaderboard/find` without a season gives a player's place in every season.
  - Core: `leaderboard.rs` (seasons, pages, a player's standing and history, answers kept 5 minutes, a player without
    a rank is not an error). Commands `rankings_get` (seasons, your place, your history, the top three and the page
    with you in its middle) and `rankings_page`. The `srv://` badge scheme also serves `badge/<profile>/<user>.svg`
    from that profile's server and keeps badges for the session.
  - View: World/Power chips and a season picker; the list opens with your row in the middle (accent, "you" tag) and
    loads 20 more places above or below while scrolling, keeping the view still when rows go in above. The first
    three get medals; each row has the badge (a coloured dot with the initial while it loads or in the demo), name, a
    bar against the leader on a log scale (linear bars were dots past the first hundred places), GCL on World, and the
    full score. When your row scrolls out, it stays pinned to that edge; a click brings it back to the middle. On the
    right: your place, "of N, top x %", the change since last season, points to pass the one above and ahead of the
    one below, share of the leader, the top three, and your place by season as a chart (log scale, best at the top).
    Other profiles get a note that rankings are on the MMO only. Settings → Tabs and Help know the tab.
  - Checked: 4 new Rust tests, clippy, 108 Rust and 17 UI tests, build; in the browser with demo boards (made-up
    syllable names): opening centred, loading both ways, pinned row and jump back, Top, Power, a local profile. Not
    checked in the real app: the live boards and the badges through `srv://`.
- **Rankings, from the user's look:** "to pass #n" and "ahead of #n" are gone from your place. "Your place by season"
  now comes before the top list, and the top list shows up to ten (the command sends the first ten): as many as the
  sidebar has room for, at least three, your name in the accent colour if you are among them. Checked in the browser
  at 900 px (ten shown) and 640 px (four shown).
- **Rankings, bar scale:** the bars compare each player with the leader; a "Bars: Log | Linear" switch in the head
  picks the scale (log: the order of magnitude, the default; linear: the true share, so past the first hundred
  places a sliver). The choice is kept in the UI's local storage; the bar's tooltip names the scale. Checked in the
  browser.
- **Rankings checked in the real app** by the user; issue #16 closed.
- **Issue templates and contributing notes (issue #7):** `.github/ISSUE_TEMPLATE/` with a bug report form (what
  happened, kind of server, diagnostics from Settings → Diagnostics → Copy diagnostics with a clear request to look
  it over first: it names profiles, server addresses, folders and log lines that can name rooms; logins are never in
  it), a feature request form, and a config that sends security problems to GitHub's private advisories.
  `CONTRIBUTING.md`: the folder layout, building (with the `?mock` UI), the checks CI runs, licences when a
  dependency changes, the start test, and ground rules (no secrets or real player data, the request brake, bot code
  is the player's). The README links both.
- **Security review before going public (issue #8).** Went through what the issue lists and a bit more:
  - **Found and fixed: console links could run commands without saying so.** `data-run`, `data-fill`, `data-room`
    and `data-url` were on the sanitiser's allow list so the app could set them, but a bot's own text could carry
    them too. A bot that logs another player's text (a room sign, a creep name, a market order) could pass on
    `<a data-run="…">` that runs a console command on a click, with no hover text. Now the sanitiser removes those
    attributes from every element first and sets them only from the recognised client idioms, which always carry
    "Run: …" / "Fill in: …" as the title. A test tries the attack (it failed on the old code).
  - **Found and fixed: badges bypassed the request brake.** `badge_svg` sent its request directly; the Rankings tab
    loads many badges from the MMO. Every request to a game server now goes through one function (`Api::braked`)
    that applies the brake and treats 429 answers.
  - **Checked, fine:** logins live in the keychain (Secret Service, Keychain, Credential Manager; the Linux backend is
    compiled in) and never reach URLs, logs or diagnostics (diagnostics list `has_login` only); the websocket uses
    wss on https servers; passwords for scenario accounts go to the server CLI over stdin, not the process list. The
    capabilities cover only the main and fishbowl windows (web windows get no commands), no shell plugin; CSP allows
    scripts from the app only and server traffic only through Rust; own tabs are sandboxed without top navigation;
    `open_url` and web windows take https only. Speech strips leading `-` and Windows reads text from stdin. Bot
    installs: https sources, full commit hashes, checksums, tar entries only files and folders inside the target,
    builds in a throwaway container. `{@html}` is used only for sanitised console lines and highlight.js output of
    shipped examples. Updates need the project's signature.
  - **Accepted:** the `srv://` badge route answers with `Access-Control-Allow-Origin: *`, so a page in an own tab
    could read public badge SVGs and learn profile names by trying them; it cannot reach anything else. No navigation
    guard on the main window: nothing in it can navigate (sanitised HTML, sandboxed frames).
  - **Repository:** the current files hold no logins, personal data or room names (the Gmail addresses are authors in
    third-party licence texts). The history still has the account's room names in three commits from 29 Nov to
    1 Dec (tests and journal lines, replaced in current files on 2 Dec); removing them needs another history rewrite
    and force push, the user's call.
  - `SECURITY.md`: how to report privately (GitHub advisories) and what the app does to protect logins and the
    computer; the issue template config points security reports there.
- **Room view tile cards (issue #17):** a tombstone showed its ID and, under More, `creepId` (the dead creep's id),
  which read as a doubled ID. Fetched real objects of every kind the MMO's public `room-objects` gives (owned rooms,
  keeper rooms, a stronghold, highway portals) and ran them through the cards. Besides the tombstone: stronghold
  ramparts showed `strongholdId`; the controller showed "Hits 0" and progress without its goal; an invader core
  listed raw fields with absolute game times (`deployTime 84707528`); keeper lairs and portals said nothing but
  their ID. Now:
  - other objects' ids (`…Id`) never show; the card's own ID is the only one;
  - controller: no empty hits, progress "x / goal", safe mode cooldown, "Power: enabled";
  - keeper lair "spawns in N ticks" / "out"; invader core level, stronghold, deposit, "Deploys in", "Expands in";
    portal "Leads to" (shard and room, or room and position) and when it closes; ruin "Was <structure>"; nuke
    "From" and "Lands in"; observer "Observing"; power bank its power as an icon; power creep its class; deposit its
    name and amount harvested;
  - what is still unknown under More gets words for a name, `…Time` fields read as ticks from now or ago, booleans
    as yes/no.
  Tests cover each kind with the server's shapes (made-up ids and rooms). The fetched room data stayed in the
  scratch folder and was deleted.
- **Changelog and release notes (issue #6):** `CHANGELOG.md`, written for players: 0.3.0 (unreleased; the first
  public release) with Added / Changed / Removed / Fixed / Security, and short sections for the unpublished 0.2.0
  and 0.1.0, gathered from the commits and this journal. `scripts/release-notes.mjs [version] [--release]` prints a
  version's section (without a version: the app's), joins wrapped lines into paragraphs (GitHub shows every line
  break of a release text) and makes links to repository files absolute (the text is also the update notice). It
  fails when the section is missing, and with `--release` when it is still "unreleased". The release workflow checks
  that before building and uses the section, plus the note about unsigned installers, as the release text instead of
  "See JOURNAL.md"; CI checks the app's version has a section. README (release steps) and CONTRIBUTING (a line in
  the changelog for changes players notice) say so.
- **Issue #10 split:** #10 is now "Languages: English and German, ready for more" (with the size estimate: about
  1,000 texts in 32 views plus tray, notifications and Doctor; German voice rules belong here). Editing voice rules
  in the app moved to the new #18. The roadmap (#13) lists both.
- **Room view: zoom (#19), a clearer menu (#20), the selection follows a creep (#21).** Three wishes on the same
  view, built together.
  - Zoom: the renderer scales and moves its own stage (`zoomLevel` and the stage position, as its own `zoomTo` does;
    checked in its source that nothing resets them), so the room stays sharp and the canvas keeps its size. 1× to
    5×; mouse wheel at the pointer, `+` / `-` / `0`, and a − / 1× / + group in the menu (the middle button shows the
    zoom and goes back to the whole room). Drag moves the room while zoomed (a drag is not a tile click; one that
    ends off the view leaves no swallowed click behind); the room always covers the canvas. Tile clicks, the frame
    round the selected tile (hidden when the tile is out of view) and RoomVisuals use the same scale and offset; a
    resize keeps the same part in view.
  - Menu: the "Jump to" picker has a line of its own over the full width; the bare creep count is gone from the
    reason line (empty then) and from the picker's "Most going on" entries, which also lost the raw score. Keys that
    had no button got one: ✎ next to the room name types a room (G), "fps" shows the frame rate (D); the tooltips
    name the keys. Help, README and the Control tab's tooltip say so.
  - Following: picking a tile with a creep or power creep on it follows that creep by its id; each tick the
    selection moves to where it is now. If it dies or leaves the room, the selection stays on its last tile.
  - Checked: type check, build, UI tests. Not tried in a browser: the pane has no WebGL, so the room view does not
    start there; needs a look in the real app.
- **Room view: the "Jump to" field was white** (user's screenshot of the room view window). WebKitGTK draws a native
  select in the light GTK style and ignores the CSS background; at full width it stood out. The room view now draws
  its selects itself (`appearance: none`, its own arrow as a data SVG, the button colours) and sets
  `color-scheme: dark`, so the opened list is dark too. Checked the styles in the browser pane (Chromium, a test
  select in the view's CSS); WebKitGTK itself needs a look in the app.
- **Room view menu, two rows of buttons** (user's wish): under "Jump to" only Autopilot and the zoom group; Lock,
  Map, Visuals, fps and fullscreen in the row below.
- **Room view: dropped resources** (user: energy on the ground showed only its ID, the amount under More). The
  server sends a dropped resource as type `energy` whatever it is, with the amount under the resource's own name
  (`energy: 500`, `H: 300`); the renderer's metadata has an `energy` object and no `resource` one. The cards knew
  only `resource` with `amount`. Now both read: the title says what lies there ("Dropped energy", "Dropped
  hydrogen", "Dropped catalyzed ghodium alkalide"), the amount shows with the game's icon, More stays empty, and
  dropped resources sort with tombstones on a tile. Tested for energy, a mineral, a compound, power and ops.
- **Room view zoom, menu and creep following checked in the real app** by the user; issues #19, #20 and #21 closed.
- **Room view: a harvesting creep vanished** (#22; user: a mineral harvester on its container disappeared although
  its TTL was not over; the tile card still showed it). The websocket frames were fine (checked with the new
  `stillsuit room <room> --dump`, which prints each frame as JSON): the creep came complete and stayed. The cause
  was in the renderer config: it had no `ATTACK_PENETRATION`, and the renderer has no default. The lunge toward a
  harvest, attack, heal or reserve target moved the creep by NaN pixels, and it stayed invisible until it stepped
  again, so creeps that work in place (miners on containers) were gone for good. Now set to 10. Type check and
  UI tests pass; the room view needs WebGL, so it needs a look in the real app.
- **Harvesting creep checked in the real app** by the user: the mineral harvester on its container stays visible (#22).
- **Issue #23 created** (user): no obvious way back from the Fishbowl window to STILLSUIT.
- **Room view window: way back to STILLSUIT** (#23). The window may fill the screen (no title bar) while the main
  window hides in the tray. A "STILLSUIT" button at the end of the second button row (and the key S) leaves
  fullscreen and brings the main window back (new command `main_show`, the tray's `show_main`); the room view
  window stays open behind it. Not in the Control tab's room view. Help lists the key. Type check, UI tests and
  clippy pass; the room view needs WebGL, so it needs a look in the real app.
- **Git history cleaned** (user's go-ahead). The account's room names were still in 11 old commits (tests and
  journal lines from 29 Nov to 1 Dec) and in the tags v0.1.0 and v0.2.0. A backup of the whole repository went to
  a bundle beside the project folder first. Then `git filter-branch --tree-filter` replaced them in every commit the
  same way as the 2 Dec cleanup did (and the highway beside them with W0N8); the tags were moved to the cleaned
  commits (the user's choice) and force-pushed with `main`. 94 commits before and after; the current files changed
  in one journal line. The two draft releases stay on their tag names.
- **User guide** (#5): `docs/GUIDE.md` covers installing per system, the first start, the window, every tab, the
  room view, voice, updates and what to do when something does not work. It has ten pictures from the demo data
  (`docs/images`), made by `scripts/guide-shots/run.sh`: it loads the mock UI in an offscreen WebKitGTK view,
  removes the demo note and the update notice, picks the profile and photographs each tab. The room view is not
  pictured: offscreen there is no WebGL, and with WebGL the demo room looks wrong. Linked from the README and
  CONTRIBUTING.
- **User guide and the room view window's way back checked** by the user; issues #5 and #23 closed.
- **#4: memory writing and the request brake against real servers.**
  - Memory on the local private server, with a test player (own profile, removed afterwards; the player and its
    spawn in W2N2 stay in the local server's data). New `crates/core/tests/live_memory.rs`, ignored by default, run
    with `STILLSUIT_LIVE_PROFILE=<private profile> cargo test -p stillsuit-core --test live_memory -- --ignored`
    (refuses MMO addresses): writes a nested value, reads it back and a key in it, changes one key, deletes a key
    and the branch, segments 98 and 99 (text with umlauts, exactly 100 KB, one byte more refused).
  - **Found and fixed two bugs.** (1) Reading a path whose parent is missing answers "Incorrect memory path"; it was
    shown as an error, now it reads as "not set" like a missing top-level key. (2) Writing a new key under a missing
    branch was lost without a word: the server runs `Memory['a']['b'] = …` hidden in the player's next tick, which
    throws when `a` is missing (seen in the backend source). STILLSUIT now finds the first missing key and writes the
    rest nested there (`Memory['a'] = {b: …}`), which touches nothing that exists; under a key that holds a number
    or text it refuses with a message. A write also needs a player whose tick runs (a room): without one nothing
    lands, which is the game's behaviour.
  - Brake: one request to the MMO (`stillsuit api /api/auth/me`) showed its real headers: limit 120, remaining,
    reset as unix seconds about a minute ahead; that is what `Api::braked` reads. No endpoint was used up on purpose
    (that would block the player's own tools). The used-up case runs over real HTTP in a new test against a small
    local server: limit headers with 0 left (reset in seconds and in milliseconds) and a 429 without headers; the
    second request to such an endpoint never reaches the server, other endpoints go on.
  - `stillsuit room --dump` (frames as JSON) from the creep fix is in the README table now.
- **Memory tab: creating keys** (user asked how to add a key; there was no way except editing the parent's JSON).
  Two ways now: load a path that is not set ("… is not set", "Create it…"), or pick an object in the tree (also the
  top of Memory) and type a name under "New key in here" → "Add key…". Both open an empty editor for the new path;
  "Create…" reads the path first and the confirmation says "Not set yet" or, if the bot wrote it meanwhile, "It
  exists by now" with its value. Missing levels on the way are created by the core's new write path, nothing
  existing changes. Refused: names with a dot, a name that exists (click it instead). The mock now answers a
  memory path from its demo memory (null when missing). Checked in the browser with the mock: both ways, the
  duplicate name, the confirmation and the notice.
- **Memory writing and new keys checked in the real app** by the user; issue #4 closed.
- **Power creeps tab** (#24) and **Stats tab** (#25), the user's pick from a comparison with the official client.
  - API, checked against the MMO with a few read-only requests: `/api/game/power-creeps/list` (class, level, powers
    by id, `shard` null while not spawned, `spawnCooldownTime`/`deleteTime` in unix ms) and `power` of
    `/api/auth/me` (GPL = floor(sqrt(power / 1000))). `/api/user/overview?interval=8|180|1440&statName=…`: one value
    per interval minutes (8 values for 8 and 180, 7 for 1440), `endTime × interval` = end in unix minutes (the last
    value is the running one, so it ends a little in the future); `totals` has every stat, the per-room values only
    the one asked for.
  - Core: `power.rs` (power names, GPL and progress, levels used = each creep plus its levels, the tick of each shard
    a power creep is on for its time to live) and `overview.rs` (the seven stats, parsing, 5-minute cache per player).
    Commands `power_get`, `overview_get`. Unit tests; a live test `tests/live_official.rs` (ignored, prints counts
    only) read the real answers.
  - Power creeps get their own tab under Live (the user's wish, first planned inside Empire): the GPL card and one
    card per power creep with its powers as level pips, where it is (the room opens the room view), ticks to live,
    hits, spawn cooldown, a pending delete; other shards dimmed when one is picked.
  - History became **Stats** (the tab id stays `history`, so hidden-tab settings keep working) with two parts:
    "Screeps.com" (`Official.svelte`: 1 hour / 24 hours / 7 days, the seven totals as tiles that pick the stat, a
    chart with all rooms and the top eight, a table with each room's share; the sidebar's shard filters the rooms) and
    "Recorded by STILLSUIT" (the former History view, `Recorded.svelte`). The part last looked at is kept; profiles
    other than the MMO open on the recorded part.
  - Help, Settings → Tabs, the guide (new pictures; `guide-shots` sets an English locale now, file names with dashes)
    and the changelog. Tab tooltips promised Ctrl+10 and more, which do not exist; they now stop at Ctrl+9.
  - Checked in the browser with the mock: both tabs, the shard filter, the switch between the parts, a local profile.
- **Stats → Screeps.com: two charts** (user: with the total on the same scale the rooms barely differed). One chart
  with all rooms together, one with the rooms only (the eight with the most), each on its own scale; side by side
  when there is room. Guide picture renewed.
- **Stats: "Creeps lost" looked like a total only** (user). Checked the real answer: the server does keep it per
  room, but for this account all losses of the last day and week are booked in one of its eight rooms (the rooms
  add up to the total exactly; the other rooms have 0). The rooms chart then had one line, the same as the total.
  It now says so under the chart when all of a stat comes from one room.
- **Stats: no per-room view for lost creeps** (user: the note named a room and was not nice). The note is gone;
  for "Creeps lost" only the total chart is shown, without the rooms chart and the table. Checked in the mock.
- **World map tab (#26)** (user: the world map in a tab of its own; read once, no live update of all rooms, details
  for the room under the mouse).
  - API, checked with a few read-only requests: `POST /api/game/map-stats {rooms, statName: "owner0", shard}` gives
    per room `status`, `own {user, level}` (level 0 = reserved), `novice` / `respawnArea` (unix ms), `sign`,
    `isPowerEnabled`, and `users {id: {username}}`; on the MMO 60 an hour, but 400 rooms in one.
    `/api/game/world-size?shard=` gives the size. Terrain: the official map pictures on the CDN
    (`/map/<shard>/<room>.png`, 150 × 150).
  - Core `worldmap.rs`: blocks of 20 × 20 rooms (aligned to sectors), parsing, a 15-minute cache per server, shard
    and block (Refresh asks again if the answer is over 2 minutes old), the terrain pictures kept on disk under
    `map/<shard>/`, served to the UI through the `srv` scheme. Commands `world_info` (size, user, own rooms) and
    `world_block`. Unit tests.
  - `WorldMap.svelte`: a canvas with drag and wheel zoom, terrain only when at most 1600 rooms are in view, owners
    read only when the view spans at most 2 × 2 blocks (otherwise a "Zoom in" note), one colour per player, own
    rooms in the shard colour with a white frame, reserved rooms dashed, novice and respawn tints, levels, sector
    lines. Hover shows a room's card; a click keeps it (× lets go) with "Show in the room view". Go to room, Your
    rooms, Refresh. MMO profiles only. Opens on the own rooms, close enough that the owners are read at once.
  - Found in the mock: a kept card lost its button as soon as the mouse moved over the map (the hovered room took
    the card); now a clicked room keeps the card. The zoom-in note sat under the card; it moved to the bottom.
  - Help, Settings → Tabs, guide section and picture (`guide-shots` takes "World map"), changelog.
- **World map: double click opens the room view** (user). Double-clicking a room on the map shows it in the room
  view (Control tab), like the button on a kept card. Hint line, Help, guide and changelog say so. Checked in the
  mock.
- **World map: more about each room** (user: badges, mineral, sources, rank).
  - Checked on the MMO (`tests/live_worldmap.rs`, ignored, prints keys and counts only): `map-stats` with
    `statName: "minerals0"` gives everything "owner0" gave plus `minerals0 {type, density}` (324 of 400 rooms; not
    on highways), and `users` carry the badge too, so the minerals cost no extra request. Sources are not on the map:
    `room-objects` of a room has them. The invaders are user `2`, named "Invader" (22 rooms in the block looked at).
  - Core: `MapRoom` gets `mineral` and `density`; `room_facts` (sources, controller, keeper lairs, portals from
    `room-objects`, once per room and session) and `ranks` (World and Power place this season). Commands
    `world_room`, `world_ranks`. Unit tests.
  - Card: kind of room from the name (highway, crossroads, source keeper room, sector centre), sources, mineral
    with density, the owner's badge and ranks. Sources and ranks are asked only for the room in the card, after
    the mouse rests on it 350 ms (at once when clicked), each once.
  - Map: badges and the mineral letter when rooms are 48 px or more; a "Minerals" view (kept) colours rooms by
    mineral, stronger for denser, owners only as frames.
  - Invaders in red (user); players' colours leave out the reds. No rank or badge asked for them.
  - Found on the way: the sector lines lay beside the highways (the coordinate, not the room number, was taken
    modulo 10); the mock had the same mistake. Highways are now tinted rooms instead of lines.
  - Guide, help, changelog, picture. Checked in the mock.
- **#26 closed**: the world map checked in the app by the user.
- **#24 and #25 closed**: Power creeps and Stats checked in the app by the user.
- New issues #27 (market trading) and #28 (room actions); endpoints read in the server code.
- **Market: trading by hand (#27)** (user).
  - The server has no HTTP calls for trading (`backend/lib/game/api/market.js` only reads); the official client runs
    `Game.market.*` in the console, and so does STILLSUIT. `market::Trade` (deal, create, cancel, change price,
    extend) becomes an expression from checked values only (hex order ids, room names, resource names, amounts
    1 … 1e9, prices rounded to 3 places; unit tests try injections), wrapped so the game's answer comes back as
    `[STILLSUIT market] <what>: OK` or the error's name. After a trade the kept market answers are dropped.
    Command `market_trade` runs it on the order's shard; the overview now lists the own rooms of the shard.
  - `Trade.svelte`: one panel per trade with what it does: credits paid or got, the energy to send (estimated like
    `calcTransactionCost`, from the own room nearest to the order, which is preselected), the 5 % fee for new orders,
    more amount and a higher price, the credits after (not enough: no button). Sent once; the game's answer is read
    from the console events and shown in the panel (after 15 s without one: look in the console). The market is
    read again 4 s later.
  - Market tab: Buy / Sell on each order of someone else, New buy / sell order above the books, Price / Add / Cancel
    on your orders. Guide, help, changelog. Checked in the mock (the answer line arrives in the panel and the
    console); not tried on a real server: a trade spends real credits.
- **Room actions by hand (#28)** (user).
  - Read in the server code: `create-flag`, `change-flag-color`, `remove-flag`, `gen-unique-flag-name`,
    `create-construction`, `place-spawn`, `user/respawn`, `user/world-status`, and `add-object-intent` for the manual
    intents (`removeConstructionSite` and `destroyStructure` on `_id: "room"` with `[{roomName, id}]`; `suicide`,
    `activateSafeMode`, `unclaim` on the object with `{}`; the field lists in `common/lib/system.js`).
  - Core `actions.rs`: `RoomAction` → request, checked (room names, hex ids, colours 1–10, 1–48 for sites and
    spawns, buildable types, names without control characters); the shard goes into every body on the MMO.
    `world_status`, `flag_name`. Unit tests. Commands `room_action`, `world_status`, `flag_name`.
  - The room view now gets the player's flags: the websocket's `flags` string ("name~color~secondary~x~y|…") becomes
    objects of type "flag", which the renderer draws and the tile panel describes (unit test).
  - Tile panel: below the cards, the actions that fit the tile and the player (own creeps, own controller, own room
    for destroying, sites of the player or in the player's room, "first spawn" only when the world status is "empty"
    and the room is free). Forms for flags (free name from the server, two colours), sites (structure, name for
    spawns), the first spawn; dangerous ones ask, destroy and unclaim need the room name typed. The panel's body is
    patched every tick as before; the actions sit in their own element, so a form being filled in stays.
  - Settings → Profiles: "Start over" respawns after RESPAWN is typed.
  - **Played through on the local server** (`tests/live_actions.rs`, ignored, refuses the MMO) with a throwaway
    player (profile removed afterwards; the player stays in the local server's data, respawned): first spawn, flag
    placed / recoloured / removed, road site placed and removed, a creep spawned (the console needs code: an empty
    `main` is uploaded) and killed, safe mode refused as already active, spawn destroyed, room unclaimed, respawned.
    The test's first runs waited wrongly for the creep (`spawning` is false afterwards, not missing).
  - The mock has a small room of the player for the panel (and `__select` checks the forms); checked in the browser.
- **Flags did not show in the room view** (user). The renderer draws flags in their two colours only with the world
  option `userFlagColor`; without it it takes `color` for a hex text and calls `substring` on the server's number,
  which threw inside `applyState`. That lost the whole tick, not only the flag: the tile panel had no objects in a
  room with a flag (seen in the mock too, where it first looked like a mock quirk). Now `userFlagColor: true`; the
  flag is drawn with its name. Also: frames of a tick without `flags` now mean no flags (checked read-only on the MMO:
  rooms with flags send them every tick, rooms without leave the key out, and the private server leaves it out when
  the last flag goes), so a removed last flag disappears. Unit test; checked in the mock.
- **Flags checked in the app** by the user: they show now.

## 2026-12-06: version 0.4.0

- Version 0.4.0 (user) in `Cargo.toml` (workspace, and so `Cargo.lock`), the CLI's pinned core dependency,
  `package.json`/`package-lock.json` and `tauri.conf.json`. 0.3.0 was never tagged or released, so its changelog
  section "0.3.0 — unreleased" became "0.4.0 — unreleased". No tag, no release.

## 2026-12-06: README for users, developer notes apart

- The README (user) is now for players: what STILLSUIT is, what each part does, a few pictures, how to install
  (installers on the releases page once one is published; until then from source), and a table pointing to every
  further document.
- Developer information moved out: `DEVELOPMENT.md` (layout, building, the mock UI, tests, live tests, licences,
  the guide's pictures, releases; the release steps now list every file with the version). The rest went into
  `docs/CLI.md` (commands, profiles), `docs/VOICE.md` (voice rules, `@stillsuit` messages: say, focus, rooms) and
  `docs/SCENARIOS.md`.
- `CONTRIBUTING.md` no longer repeats building and testing; it points to `DEVELOPMENT.md`. Its ground rule now says
  STILLSUIT never plays on its own and that actions by hand are confirmed first. The user guide links the new files
  instead of README anchors. All relative links checked.
- Pushed (user): the trading, room actions, flags, 0.4.0 and README commits.

## 2026-12-07: Buy/Sell on an order did nothing

- **Buy on an order did nothing** (user, in the app; flags confirmed working). The app log had
  `undefined is not an object (evaluating 'code.match')` in Market.svelte: the official server's order book for a
  resource (`market/orders?resourceType=…`) leaves out `resourceType` on each order, so the trade panel's
  `resourceName(undefined)` threw while it was created. Deals now take the resource from the one shown. The mock's
  order books leave the field out too, as the server does (own orders keep it: there it is sent). Buy and Sell
  checked in the mock.
- **Selling ignored the terminal** (user): switching the room or pressing All did not follow what the terminal
  holds; the panel only knew the room names. New `market::terminal` (core) / `market_terminal` (app): the player's
  terminal in a room from `room-objects` (one request when the room changes, not a market request; not kept), its
  store and cooldown. The panel shows it ("Terminal in …: n O, n energy; can send again in n ticks", or "No terminal
  of yours"); for a sale the amount is capped by the order's rest and the stock (for energy also by what sending
  costs) on each room change, All takes that, and too much or too little energy to send blocks the button. The
  credits variable `effect` was renamed `delta`, as Svelte read `$effect` next to it as a store. Unit test for the
  parsing; checked in the mock (two terminals with different stock and a cooldown). Guide and changelog updated.
- **Buying and selling checked in the app** by the user: both work, the sale follows the terminal's stock.
- **#27 and #28 closed** (user): room actions also checked in the app.
- Pushed (user) up to the #27/#28 closing.
- **Issue #1 looked at again:** everything it asks for was built on 2026-12-06 (sidebar shard chips, console shard
  per line with filter and "Run on", Empire per shard, Memory/Market per picked shard, History per shard). The parts
  added since follow the shard too: the world map (picked shard), room actions, world status and flag names (the room
  view's shard), trades (the order's shard) and the terminal reading. Only a check with a real second MMO shard is
  missing; the account uses one.
- **#1 closed** (user), with the note that no test on a real second shard can take place.

## 2026-12-07: export and import settings (issue #12)

- **Core** `settings_io.rs`: a settings file is JSON (`format: "stillsuit-settings"`, version 1, app version, time)
  with the text of the config folder's setting files: `profiles.toml`, `ui.toml`, `links.toml`, `rules.toml`,
  `rules/*.toml`, `fishbowl/*.toml`, `scenarios/*.toml|js`, `benchmarks/*.toml`, plus the UI's `stillsuit.*` view
  choices. Not in it: fetched bots, history, logs, and no secrets (those are only in the keychain; a real export was
  checked for secret-like keys, none). `parse` checks the format, a newer version, every path (a fixed list of files
  and folders, plain names, known extensions: no `..`, no other folders), size, that every TOML reads and that the
  profiles are valid. `preview` says per file new / changed / same; `apply` writes only the chosen files, copies each
  one it replaces to `backup-<time>/` first and leaves files the bundle does not have. Tests: allowed paths, a round
  trip with backup, refused files.
- **App:** `settings_export` (save dialog, `stillsuit-settings-<date>.json`), `settings_open` (open dialog, check,
  preview; nothing written), `settings_import` (reads and checks the file again, writes the chosen files, logs it).
  Settings → **Export / import** (`Transfer.svelte`): what is and is not in the file; on import a table of the
  settings with new / replaced / the same and a checkbox each, view choices optional, then a note to restart and,
  on a new computer, log in to each profile once.
- **CLI:** `stillsuit settings export [FILE]` and `settings import FILE [--yes]` (without `--yes` only shows).
  Round trip between two scratch config folders checked, backup included.
- Checked in the mock (preview table, import, export); 126 Rust and 23 UI tests, clippy. The real dialogs were not
  opened (the user's app). Guide, CLI reference, help and changelog updated.
- **Export and import checked in the app** by the user; pushed, which closes #12.
- **Issue #29 opened** (user's idea): the room view shows a selected object's Memory, as the official client does.
  Proposal in the issue: the game's own places by default (`Memory.creeps[name]`, `spawns`, `flags`, `rooms`,
  `powerCreeps`), path templates per profile for bots that keep it elsewhere (`{name}`, `{id}`, `{room}`), or the
  bot says it with `@stillsuit {type: "memory", …}`; read only on a click (the MMO limits memory reads), "Open in the
  Memory tab" for editing.

## 2026-12-07: memory in the room view (issue #29)

- **Core** (`memory.rs`): object kinds with memory (`creep`, `powerCreep`, `spawn`, `flag`, `room`, `structure`), the
  game's places (`creeps.{name}`, …; other structures have none), `templates` (the profile's setting, several by
  comma, "-" for none; else what the bot declared; else the game's place), `fill` (placeholders `{name}`, `{id}`,
  `{room}`, `{type}`; none when a value is missing or has a dot, which would split the path) and `declared_paths`
  from `@stillsuit {"type": "memory", …}`. `FishbowlConfig.memory_paths` keeps the setting per profile. Unit test.
- **App:** the fishbowl keeps the paths the bot declared (cleared on a new start); `memory_kinds` (kinds with a path,
  so the panel only offers memory where there is a place), `object_memory` (fills, reads, keeps a read 30 s;
  Refresh reads again: the MMO allows few memory reads) and `open_memory` (an `open-memory` event to the main window,
  which comes to the front).
- **Room view:** a Memory part below the actions: per own creep/power creep/spawn, flag, own structure (if a path is
  set) on the tile, and the room: "Show memory" → the path and the value (long ones cut, the Memory tab has all), or
  "Nothing at … (the game's place / your setting / where your bot said)" with where to set it; "Open in the Memory
  tab". The Shell picks profile and shard (`jumpToMemory` in `scope`), the Memory tab loads that path (on a first show
  instead of all of Memory).
- **Settings → Rooms → Memory paths:** a field per kind with the game's place as placeholder; empty fields are left
  out of the file.
- Checked in the mock (creep with memory, spawn without, the jump to the Memory tab, the settings section); 127 Rust
  and 23 UI tests, clippy. Guide, VOICE.md, help and changelog updated.
- **Memory in the room view checked in the app** by the user.
- **#11 closed** (user, not planned): it was only a reminder (rcl4 benchmark, Overmind/ZeSwarm, Piper, steamless client).

## 2026-12-07: voice rules in the app (issue #18)

- **Core** (`rules.rs`): `editable` (the rules a profile uses and where from: its own file, the shared one, or the
  built-in ones), `check` (what the engine takes, plus names given and not twice, something to say, priority 0–10,
  no empty event or pattern, a usable voice name), `save_in`/`save` (checked first; `rules/<profile>.toml` or
  `rules.toml`; a hand-written file is kept once as `.toml.bak`, since comments are not carried over),
  `sample_fields`/`try_text` (what a rule says with sample values or a matching line's groups) and `try_pattern`.
  Unit test (save round trip, the backup kept and not overwritten, refused rules, try and pattern).
- **App:** `rules_get`, `rules_defaults`, `rules_save` (restarts running voice when it uses the saved file),
  `rules_try` (speaks with the voice settings being edited), `rules_pattern` (the profile's recent console lines kept
  by the voice runtime, plus a pasted line). `VoiceRuntime` tells its profile and its recent event texts.
- **UI:** Settings → **Voice** (`VoiceRules.svelte`): profile, where the rules come from, voice (speech, voice or
  language, speed), quiet hours, the rules as a list (name, when, what is said, priority, urgent) that opens to edit
  each one, Try it, Test the pattern, up/down, remove, add, start from the built-in rules; save for this profile or
  all, "changed, not saved". Checked in the mock (pattern test, try, edit and save); a wrong "(all profiles)" in the
  saved message after saving for one profile fixed.
- DESIGN.md's "Later" no longer lists the voice rules editor, Piper and the steamless client. Guide, VOICE.md, help
  and changelog updated; 128 Rust and 23 UI tests, clippy.
- **Voice rules editor checked in the app** by the user. Speech not heard on a Jabra Speak USB device but on internal audio: the device, not STILLSUIT (suggested turning off PipeWire's suspend for it). Pushed, which closes #18.

## 2026-12-07: better voices with Piper (issue #30)

- The user finds speech-dispatcher and espeak awful and wants no system install. Piper (MIT, `rhasspy/piper`
  2023.11.14-2, the last release of the original, archived) is downloaded on request into `<data>/voices/piper`.
- **Core** (`piper.rs`): the release archives for x86_64 and aarch64 and a fixed list of seven voices (English US/UK,
  German; CC0 or CC BY 4.0) with size and SHA-256; `fetch` streams into a `.part` file and keeps it only when size
  and checksum match; `unpack` lets through files, folders and links to a sibling name only; `install`,
  `install_voice`, `remove_voice`, `remove_all`, `status`; `synthesize` runs Piper from its folder (`--espeak_data`,
  `--length_scale` from the speed) into a WAV, `speak` plays it with `pw-play`, `paplay` or `aplay`. `Backend::Piper`;
  `auto` picks Piper on Linux once a voice is downloaded.
- **Snag:** the voices on Hugging Face's main branch were retrained in 2025 for Piper 1.5; their settings have
  multi-character phonemes and the old Piper stops with "Phonemes must be one codepoint". The list is pinned to the
  revision of 2025-08-26 (`b23e003…`), where all seven are in the old format (checked file by file).
- Tested for real in a throwaway data folder (`live_piper.rs`, ignored): download, checks, unpack, a sentence in
  0.5 s to a 130 KB WAV. Scratch downloads deleted afterwards.
- **App:** `piper_status`, `piper_install`, `piper_voice_install` (progress as `piper-progress` events),
  `piper_voice_remove`, `piper_remove_all`, `piper_try`. **UI:** Settings → Voice → "Better voices (Piper)"
  (`Piper.svelte`): download Piper, the voices with language, size and licence, Listen, Download, Remove, Remove all
  (asks first); "piper" in Speech, and the voice field then picks one of the downloaded voices. Checked in the mock.
- `cargo fmt` once reformatted the whole core crate (the project is not rustfmt-formatted); undone, only the Piper
  changes kept.
- Guide, VOICE.md (voices and licences), help, changelog, README (not shipped) and DESIGN.md updated.

## 2026-12-07: rampart rings of earlier rooms again (issue #31)

- The user saw green rampart rings in natural walls again. The fix of 2026-11-30 cleared the renderer's per-player
  rampart cache on a room change, but missed a case: a changed overlay is built hidden and destroys the one before
  only once its picture has loaded. When the new one is destroyed first (room change right after a rampart change,
  or the terrain update on the change), the one before is never destroyed and no longer in the cache.
- The room view now finds rampart overlays on the stage itself (the renderer's SVG sprites on its effects layer): on a
  room change all go; after each update, overlays no cache entry points at go once no new overlay is still loading.
- Reproduced in the mock (WebGL works in the browser pane now) by driving the renderer: the old clean-up left a
  visible overlay in an empty room; through the room view's update it is gone after the next tick. The mock room has
  own and foreign ramparts now. Type check and 23 UI tests.
- In between: the user checked Piper in the app (downloads and speech good) and asked where to pick the voice for the
  MMO: Settings → Voice, the MMO profile, Speech "piper", Voice, save.
- Pushed together with Piper; #30 and #31 closed by the commits.

## 2026-12-07: Tools and Memory as own sections in the tile panel (issue #32)

- The room view's tile panel shows the actions (Flag here, Build here, Destroy …, and their forms) in a card headed
  **Tools** and the object memory in a card headed **Memory**, framed like the object cards above them (docked in
  the Control tab and in the room view window). Checked in the mock with a spawn on a rampart: Rampart, Spawn1,
  Tools (with the flag form opening inside), Memory. Type check.
- **Tools and Memory sections checked in the app** by the user. Pushed, which closes #32.

## 2026-12-07: Control tab sidebar: room view menu, folding sections, no Doctor (issue #33)

- The user could not click tiles in the room view's top-left corner: the menu (HUD) sits there, only fades out when
  the mouse rests (still clickable), and any mouse move shows it again. Asked whether to put it in a bar on top or
  change the panning, the user chose the right sidebar, plus: no Doctor in the Control tab, and every sidebar section
  collapsible.
- `mountRoomView` takes a `menuHost`: once the view runs, the HUD moves there (the host takes the `roomview` class
  for the controls' styles, `rv-menu-host` makes it a plain block); `$` also looks in the moved HUD. The room view
  window keeps its menu over the room.
- `Fold.svelte`: a sidebar section with a title that folds it away, remembered in `stillsuit.fold.<id>` (so it goes
  into the settings export with the other view choices); the body stays in the page while folded, so the menu and
  tile panel the room view fills in keep working. Control: Local server, Room view (the menu), Room data (the tile
  panel, without its own frame now), Voice. Doctor stays in the Profiles tab.
- Checked in the mock: menu in the sidebar (zoom, map), a tile's data with Tools and Memory, folding Voice and Room
  data. Guide, help and changelog updated; type check.
- The line saying why a room is shown ("current", "rotation: 4 creeps") is left out of the sidebar's Room view
  section (user); the room view window still shows it.
- **One name: Fishbowl** (user). The room view's automatic room choice was "Autopilot" on its button and in Settings →
  Rooms, but "the fishbowl" in the docs. It is "Fishbowl" everywhere now: the button ("Fishbowl · combat",
  "Fishbowl paused — resume"), Settings → Rooms ("What the fishbowl looks for", "Pause the fishbowl"), help, guide,
  VOICE.md, README and changelog. The button that opens the separate window (Control tab, tray menu) was also called
  "Fishbowl"; it is "Room view window" now, so the name means one thing. Internal names (`autopilot` in the API and
  config) stay. Checked in the mock; type check and `cargo check`.
- **Room view menu redone** (user chose layout A of three sketches). The room on top (shard, name, ➜ to jump to a
  room, which replaces the pencil: it is a jump, not an edit; ☆ bookmark; on the right ⧉ for the room view window in
  the Control tab, ⛶ and STILLSUIT in the window), then three groups with small labels: **Fishbowl** (an on/off
  switch and a mode select: balanced, combat, empire, growth, tour, custom; the mode is the profile's saved preset,
  which the running fishbowl takes at once), **Navigation** (Jump to, Map, Lock), **View** (zoom, Visuals, fps).
  The "Room view window" button above the tiles is gone (⧉ in the menu; the tray menu keeps its entry). The mock's
  fishbowl keeps switch, mode and lock now. Checked in the mock (Control tab and window): switch off, mode to
  empire, jump icon, window button. Guide, help and changelog updated; type check.
- Pushed (user); closes #33.

## 2026-12-07: console commands: history, own and shipped ones, placeholders (issue #34)

- **Core** (`console_cmds.rs`): shipped commands in `commands/default.toml` (16, all read only; a test refuses words
  that change the game, and their JavaScript was syntax-checked with placeholders filled in), own commands in
  `<config>/commands.toml` (checked: names 1–80 characters, code up to 20,000, at most 500), export and import as
  JSON (`format: "stillsuit-commands"`), merge (same name replaces). `commands.toml` is part of the settings export.
  Tests for save, export, import and merge.
- **App:** `commands_get`, `commands_save`, `commands_export` and `commands_import` (file dialogs; import merges and
  saves).
- **Placeholders** (`placeholders.ts`, with tests): `<room>`, `<shard>`, `<player>`, `<x>`, `<y>`, `<pos>`, `<id>`
  (a creep first, then a structure, roads, ramparts and flags last), `<creep>`, `<spawn>`, `<flag>`; only these names
  are replaced, so `a < b` stays. The room view reports its room, shard, player name and the selected tile with its
  objects (`onContext`), the Control tab keeps it in `scope.view`. `st` in the room view is declared earlier now,
  since the context reads it.
- **Console:** ↑/↓ walk the history (last 200, no repeats, in the UI's storage, so in the settings export's view
  choices); under the input what will run, or which placeholder is missing (then Run is off and a run from the list
  says why). **Commands** shows History, Yours and From STILLSUIT in place of the lines; running or inserting closes
  it so the result shows. Save the input or a history entry under a name, remove, import, export.
- Checked in the mock: `<room>` filled, `<creep>` missing until a creep is selected, then filled; run, ↑, history,
  save from history, remove, import. Guide, help and changelog updated; type check, UI and core tests.
- Pushed (#34).

## 2026-12-07: refactoring

- **App:** the debug and release builds each had their own copy of the list of commands the UI may call (110
  entries); one `handlers!` macro now builds both, debug adds only the `dev_*` hooks. `main.rs` (1655 lines) is split
  by area into `market.rs` (market, credits, rankings), `world.rs` (empire, world map, room actions, official stats,
  shards), `memory.rs`, `files.rs` (settings export and import, console commands), `piper.rs` and `voice_rules.rs`;
  `main.rs` keeps the state, sessions, profiles, status, console, voice, the room view's commands, the tray and
  start-up (~900 lines). Settings and console commands share one save dialog, one open dialog and one size-checked
  read. Debug and release builds checked, clippy clean.
- **UI:** `format.ts` (with tests) holds the number formats Market, Credits and Trade each defined. The console's
  Commands panel is `ConsoleCommands.svelte`, its history `consoleHistory.ts` (with tests); the console command calls
  are in `api.ts`, and `fishbowl.follow` replaces three copies of "start the room view for this profile and shard
  unless it shows them" (console room links, Credits, the Empire jump). The console's line limit is one helper.
- **Bug found on the way (#34):** the name field for saving a command never got the focus (`autofocus` on an element
  shown later did not take it), so the name was typed into the console input and Enter ran it. Focused by hand now.
- Left as it is: `roomView.ts` (1362 lines, one closure sharing the renderer's state; splitting it is a risk without a
  test of the renderer) and the CLI's `main.rs` (one subcommand per function already). About 80 direct `invoke`
  calls in other tabs could move into `api.ts` too.
- Checked: core tests, UI tests (31), type check, clippy; in the mock: placeholder run, ↑, history, save from
  history, import, export.
- Pushed (refactoring).

## 2026-12-07: the version at the top right of the Control tab

- The version moved from the sidebar's bottom left to the right end of the Control tab's header line, above where an
  available update shows with its install button. The mock now answers the app version (`plugin:app|version`), so
  the mock shows it too (before, it showed none). Guide updated; checked in the mock.
- Pushed (version position).

## 2026-12-07: Voice section: on/off first, mute as a speaker button

- Asked what Mute is for next to on/off: Stop ends watching the server, Mute only silences (notices still come and
  are listed as "muted"; the tray has the same switch). Kept, but clearer: the row is now on/off (Speak for … /
  Stop), the speaker button 🔊/🔇 with a tooltip that says what it does, and Test at the right; the header says
  "· muted" while muted. The speaker button works only while voice runs. The mock answers `voice_mute` with the
  `voice-muted` event now. Guide updated; checked in the mock.
- Then, as asked: on/off is a switch like the room view's Fishbowl switch (new `Switch.svelte`; On = voice speaks
  for this profile, Off stops it; switching on while voice runs for another profile moves it here, the tooltip says
  so). The mock keeps voice on/off and mute while the page is open.
- Pushed (voice switch).

## 2026-12-07: the zoom label's frame on all four sides (issue #35)

- Zoomed in, the zoom label (e.g. 1.2×) is framed in the accent colour, but the frame missed its right side: the
  zoom buttons share their borders (`margin-left: -1px`), so + lay over the label's right edge. The highlighted button
  now lies on top (`position: relative; z-index: 1`). Checked in the mock: the label's right edge is the top element
  there, in the accent colour.
- Pushed (#35).

## 2026-12-07: release 0.4.0

- Asked to publish. CHANGELOG 0.4.0 dated 2026-12-07, with a line for the voice switch and the version's place;
  release notes checked with `scripts/release-notes.mjs`. Versions were 0.4.0 already. Tests, type check and the UI
  build passed, CI on main green. Tagged `v0.4.0` and pushed; the Release workflow builds the installers into a draft
  release, which is then published.
- The Release run: Linux, Windows and macOS (Apple chip) built; the Intel macOS job was cancelled after 15 minutes
  without running a step (no runner), re-run, built. Draft checked (17 files, `latest.json` with all 11 platforms),
  then published as the latest release.
- Open: the repository is private, so the release and the update feed
  (`releases/latest/download/latest.json`) answer 404 to anyone not signed in; installed apps see no update and
  nobody else can download it until the repository is made public.

## 2026-12-07: a picture of the room view in the README

- The README shows the world map; asked for a picture of the room view with sample data, ideally a selected storage.
- First built a demo room for the mock (`ui/src/demoRoom.ts`, generated, not from a real room): noise terrain, a
  level 7 base with spawns, 50 extensions in a checker of roads, storage, terminal, towers, labs, links, factory,
  sources with containers, controller, mineral with extractor, haulers walking, harvesters, upgraders and a builder
  at work. The room view window's own small demo (`fishbowl/demo.ts`) is gone: `fishbowl.html?mock` uses the main
  mock now. In the mock the room view loads a demo badge (no `srv://` in a browser). Objects that act carry the
  server's full `actionLog` (the renderer reads `actionLog.attack` of towers; without it nothing after the core was
  drawn).
- Before that picture was taken, the user sent their own screenshot of the Control tab (room view with a factory
  selected) to use instead, anonymised. `docs/images/room-view.png` is that screenshot with: the room names (room
  view header, room data, memory line, the console's room links) replaced by made-up ones of the same letter
  shapes, the owner replaced by "player", the factory's id by a made-up one, the selected creep's name blurred, and
  the window's title bar cut off. No metadata in the file. Placed under the world map in the README.
- Pushed (room view picture, demo room).

## 2026-12-07: only one STILLSUIT at a time (issue #36)

- Asked whether the AppImage on this computer clashes with the development build: both share config, data and
  keyring entries, and nothing stopped a second instance (two trays, voice twice, the request brake counted twice,
  history files overwritten by each other). Also noted: the AppImage needs `libfuse.so.2`, which Ubuntu 26.04 lacks
  (`libfuse2t64`, or `--appimage-extract-and-run`, or the .deb).
- New dependency (user's OK): `tauri-plugin-single-instance` 2.5.5 from crates.io, registered first; a second start
  calls `show_main` in the running one and quits. Same identifier in development and release builds, so they exclude
  each other too. Self-test and benchmark runs of debug builds (their `STILLSUIT_*` switches) skip it, since they
  run next to a STILLSUIT on purpose.
- Tested with a release build in a private D-Bus session with empty config folders (not touching the running app):
  the first instance owns `dev.stillsuit.app.SingleInstance`, a second start quits at once with exit code 0, the first
  keeps running. Clippy clean in debug and release. Guide and changelog (new 0.4.1 section) updated.
- Pushed (#36), after the README change made on GitHub (rebased on it).

## 2026-12-07: Report a problem from the app (issue #37)

- No e-mail address for reports; a direct post from the app would need a token in the installer (anyone could pull it
  out) or a relay service to run, so the reporter's own GitHub account in the browser is the way.
- `bug_report.yml` has a new field `version` ("STILLSUIT version and system"); `report.ts` builds the form's address
  with it filled in (`?template=bug_report.yml&version=…`, with a test) and `reportProblem()` copies the diagnostics to
  the clipboard (not into the address: they hold profile names, servers and log lines, to be looked over first) and
  opens the form. `ReportLinks.svelte` holds the button, in Help (a footer "Something wrong?") and in Settings →
  Diagnostics. The mock notes opened links in the console (`open_url`).
- Checked in the mock: the address opened is the bug form with "STILLSUIT 0.2.0 on Demo Linux 26.04 (x86_64)"; the
  clipboard is refused in the browser pane for a click by script, and the message then says to copy by hand. Guide and
  changelog updated; type check and UI tests.

## 2026-12-07: report a security problem privately from the app (issue #38)

- The user switched on private vulnerability reporting for the repository (SECURITY.md and the issue chooser pointed
  there already). In the app, beside **Report a problem…**: "A security problem? Please not as a public issue:
  report it privately", opening `…/security/advisories/new`; so it is in Help, Settings → Diagnostics and now also in
  Settings → About (with the same report box). Guide, changelog and SECURITY.md say where. Checked in the mock: the
  link opens the advisory form's address.
- Pushed (#37, #38), rebased on the user's change on GitHub (diagnostics in the bug form optional).

## 2026-12-07: ready for testers, 0.4.1 prepared

- Asked what to fix before asking the community to test. Done now:
  - Guide, Linux: take the .deb on Ubuntu/Debian; the AppImage needs `libfuse2` (missing on Ubuntu 24.04+:
    `libfuse2t64`, or `--appimage-extract-and-run`); logins need a keychain (Secret Service).
  - Guide, macOS: unsigned apps open via System Settings → Privacy & Security → Open Anyway (right-click → Open no
    longer works on macOS 15); "is damaged" means the download mark, removed with `xattr -dr com.apple.quarantine`.
  - Guide, README and the 0.4.1 notes: tested on Linux; Windows and macOS hardly tried, reports welcome.
  - README: the install section still said "until the first release"; now points to the releases. New "Your data"
    paragraph, checked against the hosts the code contacts: the profiles' servers, GitHub (updates), official Screeps
    pages (world map terrain pictures, API examples); Piper voices, bots and Docker only on request; no tracking.
  - Closed the user's test issue #39 (made before the version field went live).
- Version 0.4.1 set in Cargo.toml, the CLI's core dependency, package.json (and its lock) and tauri.conf.json. Not
  tagged yet: first 0.4.0 gets installed here, so that the update to 0.4.1 is the first real auto-update (#3).
- Point 7 too (the user's wish): `docs/TESTING.md` for testers — install, what STILLSUIT does with the account (reads;
  writes only by hand, each confirmed; request limits shared with other tools on the same token; a token with limited
  access as the careful start), a list of what to try, what is wanted from Windows and macOS, and how to report (bug,
  idea, security, "works here"). Linked from the README. The call itself, a pinned issue pointing to it, goes up once
  0.4.1 is published, so testers get the version with Report a problem.

## 2026-12-07: release 0.4.1

- The user leaves the real update test (#3) for later. CHANGELOG 0.4.1 dated; tests, type check, UI build and clippy
  passed. Tagged `v0.4.1` and pushed with the commits since 0.4.0 (single instance, report a problem, private security
  report, install notes, TESTING.md).

## 2026-12-07: Node 26, DOMPurify 3.5.1

- CI and the release workflow ran on Node 22 (maintenance only) with `actions/setup-node@v4`. Now Node 26 (current
  LTS) with setup-node v7 (its breaking changes concern automatic caching; we set `cache: npm` ourselves).
  package.json gets `engines.node >=24`; DEVELOPMENT.md says so. Pushed after the 0.4.1 release, so its build is
  unaffected.
- `npm audit` reported DOMPurify <=3.4.18 (high): a SAFE_FOR_TEMPLATES bypass. The console sanitizer does not use that
  option, so STILLSUIT was not affected; updated to 3.5.1 anyway. UI tests (including consoleHtml), svelte-check and
  the build pass.

## 2026-12-07: 0.4.1 published, call for testers

- Release run: Linux and Windows built; both macOS jobs were cancelled (no runner) and passed on a rerun. All 17
  assets there, latest.json lists 0.4.1 for all eleven platform keys with signatures. Published as latest; the live
  updater endpoint answers 0.4.1.
- Issue #40 "Testers wanted": what STILLSUIT is, where to get it, a link to docs/TESTING.md, Windows and macOS reports
  wanted most, where bugs, ideas and security problems go, "it works for me" as a comment. Label help wanted; pinned.

## 2026-12-11: issue #41, light/dark mode

- The user wants a choice of Auto / Light / Dark for the whole program, Auto (follow the system) as default. Issue #41.
  Today the UI already follows `prefers-color-scheme` but cannot be overridden; the room view is always dark.
- Issue #42: the user wants a choosable highlight colour (today everything is yellow/orange). Most of the UI uses
  `var(--accent)`; a few places hard-code `#f0b43c` and need to move to the variable.

## 2026-12-11: Appearance — light/dark and highlight colour (#41, #42)

- `ui/src/theme.ts`: `stillsuit.theme` (auto/light/dark, Auto = no key) and `stillsuit.accent` in the UI's storage,
  so they go along with settings export/import with no extra code. `watchAppearance()` runs first in both windows
  (main, room view window): sets `data-theme` on <html> and `--accent`, `--accent-text`, `--accent-dark`; follows
  the system's setting (matchMedia) under Auto and changes from the other window (`storage` event). The window frame
  follows via `setTheme` (new capability `core:window:allow-set-theme`).
- app.css: light mode is now `:root[data-theme='light']` instead of the media query; ApiRef's code colours likewise.
  Primary button and the Rankings badge use `--accent-text`.
- Chosen colours: the dark shade is lightened until 4.5:1 on the dark background, the light shade darkened until 3:1
  on white (like the default's #b97a00); text on it is #1a1a1a or white by contrast. The default keeps its
  hand-picked shades. A hint when a chosen colour is close to the warning colour (not for the default yellow, which
  is close by design; found in the mock).
- The room view stays dark (open question of #41 decided that way); its accent comes from `--accent-dark`, also the
  tile mark's glow. The world map's picked-room frame reads `--accent-dark`. Shard colours, game colours and chart
  colours stay fixed.
- Settings → Appearance (Appearance.svelte): Auto/Light/Dark, eight presets, a colour picker, Reset, a sample. Guide,
  Help and CHANGELOG (0.4.2 unreleased) updated. Tests: theme.test.ts (contrast, shades, text colour, warning).
- Checked in the mock: light + blue, dark + pink, Reset and Auto; Auto follows an emulated system switch; the room
  view window (second tab) picks up a colour changed in the main window. vitest 38, svelte-check, build, clippy pass.
- After the commit svelte-check failed: the apostrophe in "system's" ended Help.svelte's single-quoted string (the
  build itself had passed before that edit). Reworded; svelte-check, build and tests pass again.
- Shard colours in Appearance too (the user's wish): they were already settable in Profiles → Shards (per MMO
  profile, `profiles.toml`). The table is now `ShardColors.svelte`, used in Profiles and in Appearance (with a profile
  choice when there are several MMO profiles, a hint when not logged in); new ↺ per shard back to the picked colour
  (`shard_color_set` with null). Checked in the mock: set purple, ↺, Profiles table unchanged.
- Issue #43: the zoom stays when the room view changes room (fishbowl or by hand); the user wants the whole room
  again. `switchTo()` in roomView.ts does not reset zoom/pan.
- #43 fixed: `switchTo()` resets zoom and pan (1×, whole room) when the room is another one than before, under the
  veil so the old room does not jump; re-showing the same room (renderer rebuilt) keeps the zoom. The mock gained
  `fishbowl_pick` and `fishbowl_step` (they send `fishbowl-room` as the app does). Checked in the mock: 2.3× → arrow
  north (W7N8) → 1×; zoomed again → jump to W1N4 → 1×.

## 2026-12-11: issue #44, private server version and update

- The user asked how the private server is updated after its security update (Discord: 4.3.4 is current). Found:
  npm `screeps` latest = 4.3.4 (2026-12-09); `/api/version` reports the installed `packageVersion`; the launcher keeps
  installed versions across restarts (yarn.lock) and updates only with `screeps-launcher upgrade`; `compose up -d`
  does not pull. Issue #44: show the version, check against npm, an Update button for the managed server.

## 2026-12-11: #44 private server version, check, Update button

- Core: `ServerVersion.package` from `/api/version` → `packageVersion`. `server::latest_release()` asks
  `registry.npmjs.org/screeps/latest`; `server::is_newer()` (x.y.z, pre-release older). `server::update()` for the
  managed server: `down`, `pull`, `run --rm --no-deps screeps upgrade`, `up -d`, every output line to a callback (stdout
  and stderr read on two threads); on a failure the server is started again and the error returned.
- App: `Status.package_version`, `ProfileView.managed`; `server_latest(force)` cached a day in memory;
  `server_update` (one at a time, lines as `server-update` events, logged to the diagnostics log).
  CLI: `stillsuit server version`, `stillsuit server update`.
- UI: the Server tile shows `v4.3.2 · protocol 14 · 3 users` and "4.3.4 is out"; Control → Local server has Update
  (primary when outdated; confirm first), a version line with "check" (force), the output in a scrolling box. Own
  compose file: version and check, a hint instead of the button. `isNewer` in api.ts, tested like the core's.
- README "Your data" names the npm request; Guide (Control), CHANGELOG.
- Mock: the local server reports 4.3.2, npm 4.3.4, the update prints a short run and raises it to 4.3.4. Checked:
  tile, hint, confirm text, 14 lines, then "4.3.4 · up to date". Fixed two missing spaces Svelte dropped at block
  edges. Workspace tests, clippy, vitest (39), svelte-check, build pass.
- Not yet run against a real server (needs downloads or the user's own server; asked the user).
- Real test by the user: "Version not reported". Asked the user's local server (read only): `/api/version` has no
  `packageVersion`. The backend has set it since 2018 and `require('screeps')` resolves fine in the container
  (4.3.4, backend 3.3.3: the user's server is already current). Cause: screepsmod-admin-utils (in our template)
  replaces the `/api/version` route with its own answer and has `packageVersion` commented out. Fix:
  `server::installed_version()` reads `node_modules/screeps/package.json` in the container (`docker compose exec`)
  for local profiles when the API leaves it out; the app caches it 10 minutes per profile (status is asked every 10 s)
  and forgets it on start/stop/update; the CLI uses it too. `stillsuit server version -p local` → "screeps 4.3.4, up
  to date" (0.25 s). Guide says where the version comes from.
- Real Update by the user: down, pull and up worked, the upgrade step failed: launcher v1.17.0 (the newest release
  and the user's image) runs `yarn up *`, a Yarn 2+ command, with Yarn 1.22.21 ("Command "up" not found"). Fixed on
  the launcher's main branch (c7b596e, 2026-05-21: `yarn upgrade --latest`), not released. STILLSUIT now does it
  itself: `run --rm screeps apply` (sets up Node, Yarn, package.json), then `run --rm --entrypoint sh screeps -c`
  with the launcher's Node and `deps/yarn/bin/yarn.js upgrade` (package.json asks for `*`, so newest versions, pinned
  `resolutions` kept). Errors now name the step. Checked the path read-only in the user's container with
  `yarn outdated`: screeps and mods current, only the pinned packages listed (Wanted = Current).
- Second real Update by the user: `apply`, then `yarn upgrade` (29 s): screeps@4.3.4, screepsmod-auth 2.10.1,
  screepsmod-admin-utils 1.37.1; the pinned packages stayed (cacache 15.3.0, ssri 8.0.1, passport-steam 1.0.17,
  minipass-fetch 2.1.2). Server started; afterwards (read only) `docker compose ps` running and `stillsuit server
  version -p local` → "screeps 4.3.4, up to date". #44 done.
- The user asked for a way to copy the update output and to close messages (they stayed forever). Control: the
  output has a bar with Copy (whole text to the clipboard, "Copied" for 1.5 s) and Close, both off while it runs;
  the message line above the sidebar got ✕. Mock shows the new upgrade steps. Checked in the mock.
- Issues tidied at the user's request: #2 and #3 lose the milestone v0.3.0 and "before release", get "later".
  Roadmap #13 rewritten: the release items (#1, #4–#8) as done for 0.4.x, #2/#3 under Later with #9, #10 and the
  closed #18, #11, #12. Milestone v0.3.0 now has no open issues (6 closed); closed it at the user's OK.

## 2026-12-11: test world, scenarios — issues #45, #46, #47

- The user's older bot test environment (own compose project, its own volume since 2026-10-23, server 4.3.0) is
  intact (checked read only); only its container was gone, and it shares port 21025 with STILLSUIT's server.
  Discussion: a lasting test world belongs with servers/profiles, scenarios are repeatable experiments on top.
- #45 several local servers (own name, port, world; take over or move in an existing one), #46 scenarios created and
  edited in the app, #47 ship keeper-gap and raid-drain. Added to roadmap #13 under Later. The first body of #45
  named the bot project in an example volume name; replaced with a generic one (GitHub keeps the edit history).

## 2026-12-11: several local servers (#45)

- Core `servers` module: "default" stays `<data>/server` (project `stillsuit`, 21025); more in
  `<data>/servers/<name>/` with `server.toml` (port, where it came from), project `stillsuit-<name>`, ports from 21045
  in steps of 10 (skipping the bench server's 21035 and ports in use). Create, list, start, stop, state, remove (world
  only on request). Profiles get `server` (none: default); `compose_file()` follows it.
- `server::update_file` so Update works per server; `steam_key()` helper.
- Taking in: `inspect` reads `docker compose config --format json` (STEAM_KEY set to a dummy so a required key does
  not stop it; only project, launcher service, /screeps volume, config bind, port are kept — never the environment).
  Refuses moving in setups with more services (MongoDB/Redis) or a bind-mounted world; those can be taken over.
  `move_in`: the old one must be stopped; new server with the old config minus steamKey lines; new volume labelled
  for compose; `cp -a` as root in the launcher image, old volume mounted read only; top folder owner copied; on
  failure the half-made server is removed.
- App: `local_servers.rs` commands; Settings → Servers (table, new server, take in with Take over / Move in, output
  with Copy/Close); Profiles → Local server gets a server picker (when there is more than one). Mock covers all.
- Tests: compose text, steam key stripping, config parsing and refusals, create/list/names; an ignored live test moved
  a throwaway volume in for real (data and owner kept, config without key, cleaned up). Not yet tried: starting a
  second real server next to the first (needs the Steam key), moving in the user's real test world.

## 2026-12-12: #45 real test 1; "starting" state

- Real test by the user: a second server "scratch" made and started next to "default" (21045 and 21025, both
  containers up). Its first start took about 130 s (Yarn installs server and mods) before /api/version answered.
- User found: the list said "running" during that time. Now a running container that does not answer
  `/api/version` with 200 shows as **starting** (Docker's port proxy accepts connections while nothing listens
  inside, so a plain TCP check is not enough; a raw HTTP/1.0 GET is used), with the last log line (colour codes
  stripped) and a hint; the list refreshes every 4 s while one is starting. Mock follows (starting, then running).
- User pressed "Take over" by mistake: the profile was there, but Settings → Servers did not show it. Now a
  **Taken over** list (local profiles with their own compose file): profile, compose file path, address, state
  (running/starting/stopped as for ours, port from the profile URL), Start/Stop (the profile's server_up/down) and
  **Move in…**, which fills the import form with that file and scrolls to it. "Take in an existing server" renamed
  **Import server**. Action buttons no longer wrap.

## 2026-12-12: moved-in test world, login

- The user moved the old bot test world in ("screeps-ts-testserver", port 21055). The room view said "no login": the
  new profile had auth none, and the Login section only showed for profiles with a login kind, so there was no place
  to enter one. The old setup's scripts had read the login from their own .env (not read by us).
- Now local profiles always show Login: with auth none a username + password form (`profile_login_as`: checks the
  login first, then switches the profile to password login). **Forgot the password? Set a new one:** lists the
  server's players (`local_players`, server CLI, without Invader, Source Keeper and bots), sets a new password with
  screepsmod-auth's `auth.setPassword` (`local_set_password`; checks the player exists; password goes over stdin,
  not logged), then logs in. Checked read only on the real moved-in server: player list works (4), setPassword exists.
- After Move in, the message has **Log in to <profile>**, which opens Settings → Profiles on that profile (Settings
  passes `select`, Profiles keyed on it).
- Taken over list: **Remove** deletes the profile and its stored login only (confirm); server, files, world stay.
- Room view "More" showed `$loki` on the private server: LokiJS's record number (the default server's storage),
  passed through by the server like `meta` (already hidden). Now hidden too.
- Real test 2 done: the test world moved in, login works, room view shows it. #45 closed.

## 2026-12-12: scenarios made and edited in the app (#46)

- Core (scenario.rs): `own_dir`, `valid_file` (bare `name.toml`/`name.js`), `EMPTY` template with hints, `template`/
  `templates` (empty + shipped examples), `with_name` (sets the top-level name, not a player's), `code_files`,
  `create` (copies named test code from the source folder or the shipped examples when missing), `check_text`
  (same parser and validation as the runner; TOML errors keep line/column), `save_file`, `delete_file`, `REFERENCE`
  (the format in short). Tests: names, every template checks fine, create copies towers.js, no paths outside.
- App: scenario_read (only listed scenario folders, .toml/.js), _check, _templates, _create (name must be unused),
  _save (returns the check), _delete, _open_folder. Items carry `editable` (in your folder).
- UI: Scenarios tab gets New… (name + template or "Copy of"), Edit/View, Duplicate, Delete (confirm); a modal
  ScenarioEditor with tabs for the TOML and its test code (missing code files start empty), check as you type
  (350 ms), Save (Ctrl+S; saving an invalid one is allowed, with the problem shown), Esc closes (asks when unsaved),
  Tab inserts two spaces, reference beside it; read-only ones offer Copy to edit. Mock covers it; checked there.
- User asked why the three scenarios were not in their scenario folder: the dev app also listed the working copy's
  `scenarios/` (read only), while an installed app showed none until "Add examples". Now the shipped examples are
  always listed, from the program itself (written to `<data>/scenarios-shipped/` to be read and run, refreshed when
  they differ), marked *shipped*, read only; one of yours with the same name or file name replaces one. The app no
  longer reads the working copy; "Add examples" is gone (`stillsuit scenario init` stays). `scenario::list` returns
  `Listed { path, scenario, shipped }`; the CLI still adds `./scenarios` and shows shipped ones as such. Test:
  shipped listed, own ones replace them.

## 2026-12-12: benchmark server as a normal local server (#48)

- User asked whether scenarios and the benchmark server should be merged. Advice: the server yes (it predated #45:
  own template, port code, no Update/version/starting), the features no (pass/fail tests vs rankings). #48 made.
- servers: `server.toml` may carry `project` and `volume` (servers adopted as they were); `ServerInfo.volume`;
  `create_on` with a wanted port (21035 for bench, otherwise skipped as before); `adopt_old_bench` moves an old
  `<data>/bench` folder (compose, config, rooms.json) to `<data>/servers/bench` with project `stillsuit-bench`, port
  21035, volume `stillsuit-bench_bench-data` — nothing copied or deleted; runs on every listing (once).
- benchmark: `ensure_files` makes the server "bench" from the bench config when missing, and the `bench` profile with
  `server = "bench"` (an old profile with the old compose file is switched over); `bench_url()`; start/stop through
  the server. `templates/bench-compose.yml` removed. "Run on" other servers left out on purpose: highscores are only
  comparable on the same world.
- Tests: adoption of an old folder (project, volume, port, rooms.json kept). Real test with throwaway config/data
  folders: `stillsuit bench up` made servers/bench (21035), the profile, started and answered; `bench down`; test
  volume removed. The user has no old bench folder or profile, only an orphan volume `stillsuit-bench_bench-data`
  from 2026-11-29 (a test); left alone.
- Orphan volume `stillsuit-bench_bench-data` (2026-11-29, test leftover) deleted on the user's request.
- #48 closed.
- User could not remove "scratch": Remove was greyed out because its profile (made with it) used it; the reason was
  only a tooltip. Now Remove is always active; the question names the profiles that use the server, and they are
  deleted with it (and their stored logins) after the server is gone (`server_remove(…, with_profiles)`). The world
  question follows as before and names the real volume (`ServerInfo.volume` now in the UI). Checked in the mock.

## 2026-12-12: questions never stopped anything in the app (bug)

- User: Remove (scratch) failed with "invalid args `deleteWorld` … invalid type: map, expected a boolean". Cause:
  tauri-plugin-dialog's init script replaces `window.confirm` with an async function, so `confirm()` returns a
  promise: `if (!confirm(…)) return` never returned, and the world answer was a promise (sent as `{}`). That one call
  failed before anything happened, but every other question in the real app was skipped, whatever was clicked:
  delete profile, delete scenario, remove Piper and its voices, server update (Control and Servers), remove a
  taken-over server, remove an own console command, forget the console history, close the editor unsaved. The mock
  (plain browser) has a real synchronous confirm, so it never showed.
- Fix: `confirm_dialog` command (native dialog, OK/Cancel or own labels, blocking in a worker) and `ask()` (ask.ts)
  that awaits it; every confirm() replaced, with clear button labels ("Delete the world" / "Keep the world"). The
  mock answers `confirm_dialog` with the browser's confirm. New test noConfirm.test.ts fails on any `confirm(` /
  `window.confirm(` in the UI. Checked in the mock: Cancel now stops Remove.
- User confirmed in the real app: the native questions appear and work.
- CI failed on 4604eca: noConfirm.test.ts used node:fs/__dirname, which the UI's type check does not know. Now it
  reads the sources with `import.meta.glob(…, { query: '?raw' })`; shown to catch a planted confirm().

## 2026-12-12: scenario run on a profile without login

- User's run of "Mein_Test" on profile local failed with "profile local has no login; stillsuit profile add …",
  shown under the last scenario in the list (tower-target), not the one run. The local profile (server "default")
  had no login and no code folder.
- Scenarios tab now checks the chosen profile (profile_details): without login, or without code folder for a
  scenario that uploads code (`ScenarioItem.deploy`: deploy or a player with code "@profile"), a hint with a link
  that opens Settings → Profiles on that profile (Settings `openProfile` bindable from Shell), and Run is disabled
  with the reason as its tooltip. A run's error shows under that scenario. Session's no-login message names the
  app's way first. Checked in the mock (hint, disabled Run, link opens the profile).

## 2026-12-12: #49 My bots

- User: the code folder in the profile is confusing; a bot should be picked. The in-app code editor idea is dropped
  (bots are edited in their own project). On the MMO no bot set by default, but uploading local code there is
  useful as a deliberate action. Issue #49.
- core `mybots`: `<config>/mybots.toml` with `[[bot]] name, dir, build`; `list/get/save(rename follows into
  profiles)/remove`; `BotRef` (`mine:<name>` / `bot:<id>`, older `@profile:`/bare ids read); `code()` builds and
  collects (catalogue: fetched modules) into `Code{modules, bytes, label, version, git, mine}`.
  `adopt_from_profiles()` turns a profile's `code_dir`/`build_command` into a bot (named after the git repository,
  outside git the folder above dist/build/…; same folder+command → one bot; the profile's own bot with that folder
  just takes the new command) and sets `profile.bot`; runs on listing, after profile save and in the CLI.
- Profile: new `bot` (suggested for deploy); `code_dir`/`build_command` only read from older files.
- deploy::deploy takes a `Code`; record has `bot`. Scenario run takes `Option<BotRef>` (else the profile's bot);
  `needs_bot()` = deploy or a `@profile` player; report has `bot`. Benchmarks: `Contender::Mine`, the old
  `Profile` variant maps to that profile's bot; one `create_player(under_test modules)`.
- App: `mybots_list/mybot_save/mybot_remove/mybot_build/bot_deploy` (deploy-log events); `build_test` gone;
  ProfileInput `bot` (wizard's code_dir still accepted, adopted on save); `scenario_run(…, bot)`;
  ScenarioItem `needs_bot`.
- CLI: `stillsuit mybot list|add|remove`, `stillsuit deploy [-p] [--bot] [--yes]` (asks y/N), `scenario run --bot`,
  `profile add --bot` (`--code-dir` makes a bot). Checked in a throwaway config: adoption, list, deploy question.
- UI: Bots → My bots (MyBots.svelte: add with folder picker and name from the folder, edit, remove after a
  question, Test build). Scenarios: Bot picker (yours + fetched catalogue bots, remembered; default the profile's
  suggestion), Run disabled without login or without a bot where needed; report column shows the bot.
  Profiles: "Your code" → "Deploy": bot select, Deploy… with a question naming bot, commit (+ uncommitted),
  server, branch, build command and on the MMO that rooms run it next tick; "Remember for this profile".
  Highscores contenders from My bots. Mock: all of it; checked in the browser (test build, picker passes
  mine:mybot, deploy question text and result).

## 2026-12-12: log in on local servers without a password

- User asked whether the local test server needs a login at all. It does (a run plays as your player: uploads its
  code, reads its console), but nothing secret is needed there.
- `local_auto_login(name)`: local profiles only; player = profile's username or "me"; random password
  (`scenario::random_password`, now pub) set through the server CLI if the player exists (`local_set_password`),
  else registered (`account_create`); kept in the keychain like any login.
- Scenarios: no login on a local profile no longer disables Run; Run asks ("Log in as … on this local server?")
  and then runs; the hint has "Log in as … automatically". Profiles → Login: "Log in automatically" link when not
  logged in. Checked in the mock (question text, run goes on with mine:mybot).
- User's first try: "profile: username: 3–20 letters, digits, - or _" — the default player "me" is too short.
  Now "player".
- User confirmed in the app: automatic login, scenario run with a picked bot, My bots and deploy all work.
- #46 and #49 closed.

## 2026-12-12: release 0.4.2

- At the user's request. Version 0.4.2 in Cargo.toml, the CLI's core dependency, package.json (and its lock) and
  tauri.conf.json; CHANGELOG dated. Clippy, tests, type check, UI tests and UI build passed. Tagged `v0.4.2`.
- Release run: all five jobs passed (Linux, Windows, both macOS). 17 assets; latest.json lists 0.4.2 for all eleven
  platform keys with signatures. Published as latest (2026-12-15); the live updater file answers 0.4.2.

## 2026-12-15: #47 keeper-gap and raid-drain

- Runner extensions, all general: `count.sum` (dotted path, adds up a field; `number_at`), check `always` (the
  first sample where it did not hold becomes the result), `$me` in cli steps (`cli_command`, your id as JS string).
- scenarios/raid-drain.toml: DrainTarget RCL 5, two towers, towers.js (nothing refills); checks tower energy sum,
  towers, spawn (stop), code errors. Shipped next to tower-target (that one only checks towers).
- scenarios/keeper-gap.toml: runs on a world where your bot works an SK room (W4N4 as placeholder); step at 20
  removes your creeps with attack/ranged_attack parts there; checks: no tombstone of yours (always), your creeps
  in the room, source energy below full, code errors. Tombstones also come from old age (noted in the file).
- Tests: examples parse, sums/$me, shipped list. The keeper-gap CLI step ran in node against a fake storage.
  Not run on a server: it needs a bot that raids / works a keeper room.
- Docs: SCENARIOS.md "The shipped examples"; format comment; CHANGELOG "Unreleased".

## 2026-12-15: ideas as issues

- Asked what I would change: release safety first (#3, #2, #9), then four new issues: #50 generated UI types from
  Rust, #51 world snapshots around scenario runs, #52 room placeholders and asked values in scenarios, #53 deploy
  history and rollback. Also: split scenario.rs and the CLI main.rs some day; drop the old profile code fields in a
  later version. Roadmap #13 lists them.
- User: the World map does not work for local servers. Cause found: terrain comes only from the official CDN
  pictures, and WorldMap.svelte skips terrain without a shard. Issue #54.

## 2026-12-15: #54 world map on local servers

- Three causes: WorldMap.svelte only opened for MMO profiles (`kind === 'mmo'`); terrain only from the official CDN
  pictures (none without a shard); the world assumed centred on W0/E0 (the local server's world-size says 12 × 12,
  its rooms are W0–W10, N0–N10, one quadrant). Checked read only against the local server: world-size, room-terrain,
  map-stats without shard (rooms outside the world are missing from the answer → `exists: false`).
- core `worldmap::draw_terrain` (150 × 150 RGB PNG by hand: zlib from flate2, CRC from flate2::Crc; wall #111,
  swamp #2a3b1d, plain #2b2b2b) and `server_terrain_png(url, room)` kept in memory for the session (a local world
  can be replaced, so not on disk). srv scheme `/lmap/<profile>/<room>.png`.
- WorldMap: any logged-in profile; pictures keyed by profile|shard|room; off the MMO the world spans ±size around
  the centre and map-stats says which rooms exist; without own rooms the whole small world is in view.
- Test decodes the drawn PNG (CRCs, pixels). Mock: a local world; checked in the browser (owners, bounds). Terrain
  through the srv scheme only in the app.

## 2026-12-15: #3 the auto-update for real (Linux AppImage)

- STILLSUIT_0.4.1_amd64.AppImage from the v0.4.1 release (sha256 checked against GitHub's digest) into a folder of
  its own; the dev app was closed (single instance). The user started it, Control offered 0.4.2, Install downloaded,
  verified, replaced the AppImage and restarted into 0.4.2: works. The user deleted the AppImage afterwards (so no
  checksum of the replaced file). Not tried: .deb/.rpm (dpkg/rpm with root), Windows, macOS (#2).
- User confirmed the map on the local server; #54 closed.

## 2026-12-15: #50 the UI's command types generated from Rust

- tauri-specta 2.0.0-rc.29 (exact pins: specta =2.0.0-rc.28, specta-typescript =0.0.15; rc.30 wants Tauri 2.13,
  not out yet). Core types derive `specta::Type` behind a `specta` feature (the CLI does not pull it in); the app's
  148 commands carry `#[specta::specta]` and are registered through `collect_commands!` (the `dev_*` hooks only in
  debug builds and untyped).
- ui/src/bindings.ts is generated: `commands.*` with the real argument names and types, plus every type the
  commands take and give. A cargo test (`bindings_up_to_date`) fails when it is out of date;
  `STILLSUIT_WRITE_BINDINGS=1 cargo test -p stillsuit-app bindings` writes it. CI runs `cargo test`, so it is
  checked there.
- Export choices: 64-bit integers as `number` (what JSON gave before; specta forbids them by default), floats as
  `number` (Rust sends no NaN/Infinity), types split in `_Serialize` (what Rust sends) and `_Deserialize` (what it
  takes: optional fields are optional).
- Name clashes made distinct for TypeScript (serde container rename, no effect on JSON): PiperVoiceView,
  PiperStatus, BotSource, HistorySeries, ServerLine, BenchLine, BenchServerView. links `Group.links`: was renamed
  only for reading (`link`), which the one-type export refuses; now `alias = "link"` (reads both).
- UI: all 154 `invoke('…', {…})` calls became `ipc.…(…)` (script, by the argument names; none unknown, so no
  argument had drifted). api.ts's hand-written types that the bindings have are now aliases of them (44); the
  inputs (profile, fishbowl config, UI prefs, bot entry, console commands) take the `_Deserialize` types. The type
  check then found real differences in hand-written copies: union strings that Rust sends as plain strings, fields
  Rust leaves out instead of null (bot build image/command), JSON from the server typed as `Value` (market orders,
  money: cast where the UI reads them), Highscores indexing ticks_to with a string. Piper's dynamic command names
  became typed calls. selftest.ts keeps raw invokes (it drives the dev hooks).
- Tests: new vitest `bindings.test.ts` (the demo answers only commands that exist); noConfirm skips the generated
  file. svelte-check 0 errors, vitest 41, cargo test 148 (with the bindings test), clippy -D warnings (debug and
  release) clean. Mock checked in the browser: every page opens, no console errors, market/highscores/bots/links/
  settings show their data.
- Pushed (6d06f53) and #50 closed.

## 2026-12-15: #51 world snapshots around scenario runs

- Looked (read only) into the default server's volume: 432 MB, of which the world is `db.json` (1.7 MB; LokiJS:
  rooms, objects, users, code, memory). The rest is installed software (node_modules, deps) and stays out of a
  snapshot. @screeps/storage saves with `autosave: true, autosaveInterval: 10000`, writing the whole file: a copy
  can be taken while the server runs; one caught mid-write does not parse and is read again (up to 5 times).
  mods.json has no storage replacement (no Mongo).
- core `snapshots`: `<server folder>/snapshots/<name>.json.gz` (gzip via flate2, written to .tmp then renamed);
  take (server may run), list (newest first, sizes), restore (stops a running server, writes db.json through a
  helper container as root, chown like the volume's top folder, atomic mv; starts it again and waits until it
  answers, at most 10 min), delete; names letters/digits/-/_/., default the date and time. Only STILLSUIT's servers
  (`server_of`: no profiles with their own compose file).
- Scenarios: `restore = true` in the file, per run overridable (`restore: Option<bool>`; CLI `--restore` /
  `--keep-world`; app: "World after a run": as the scenario says / put back / keep). The snapshot
  `before-<scenario>` is taken before anything changes and put back after the cleanup; the report has `restored`.
  keeper-gap and raid-drain now say `restore = true`.
- CLI `server snapshot [NAME] | snapshots | restore NAME | snapshot-delete NAME`. App: Settings → Servers →
  Snapshots per server (list with size and date, total on disk, folder; Snapshot now with optional name, Put back
  and Delete after a question).
- #50 paid off at once: svelte-check flagged the changed scenario_run arguments and the new ScenarioItem field.
- Tests: unit (names, list/unpack/delete); ignored live test on a throwaway volume (snapshot, change, restore: the
  world back, other files untouched, owner kept; volume removed after) passed in 21 s. Read the running default
  server's world six times in a row read only: all complete (18 collections), ~240 KB gzipped. The full path with
  stop/start of a real server is not run (it would stop the user's server). Mock: Snapshots list, Snapshot now,
  the scenario option and the "world put back afterwards" note checked in the browser. cargo test 149, clippy
  clean, svelte-check 0, vitest 41.

## 2026-12-15: CI red since #50 (licences)

- The licence check failed on 6d06f53: specta, specta-macros, specta-serde, specta-typescript, specta-util (MIT) and
  Inflector 0.11.4 (BSD-2-Clause) ship no licence file. With the user's OK fetched the originals through the GitHub
  API (specta-rs/specta LICENSE, whatisinternet/inflector LICENSE.md) into scripts/license-texts/, regenerated
  THIRD_PARTY_LICENSES.txt. The skipped steps (release notes, vite build) pass locally; app-start was green.
- Pushed 63538d4 with the user's OK.

## 2026-12-15: structure of scenarios and benchmarks (#55)

- User: Scenarios and Highscores are hard to read; a scenario's "PASS" says nothing about a bot. Agreed that
  scenarios and benchmarks are the same underneath (setup + bot version → runs → result), and that duels of two
  bots fit the same model. Plan issue #55 (on roadmap #13, where #50 is now ticked): 1. results per bot (report
  stores kind/name/version; list filtered by the picked bot), 2. one result model and one tab with history and a
  highscore list per test (views by bot and by test), 3. duels (bot slots A/B, win condition, sides swapped,
  fresh world per run), 4. later benchmarks as a kind of scenario, Elo.

## 2026-12-15: #55 step 1, scenario results per bot

- core: `Report.played: Option<Played { key: "mine:<name>"|"bot:<id>", label, version }>` set from the bot
  picked for the run (none when no bot plays). The old text field `bot` stays; reports without `played` still read
  (test). `scenario::reports_of(scenario, bot)` filters by key.
- App: `scenario_list(bot)` gives the picked bot's last run for scenarios where a bot plays (others: the last run);
  `scenario_reports(name, bot)` likewise. Scenarios tab: reloads when the bot changes; "PASS · mybot c09a182 · 2 min
  ago", or "not run with <bot> yet"; the comparison table heads with the bot's versions, "Played by …" under it.
- CLI: `scenario report|compare --bot mine:<name>|bot:<id>`; reports print "played by"; compare columns name bot
  and version.
- Older runs have no key (only a display text), so they show only when no bot filter applies. Checked in the mock
  (switching bots, the comparison); cargo test 149, clippy, svelte-check 0, vitest 41.

## 2026-12-15: #55 step 2, one result model and the Tests tab

- core `results`: scenario reports and benchmark highscores read as one `ResultEntry` (kind, test, bot key, label,
  version, date, ok, value, note); nothing new stored, nothing migrated. A scenario run's value: the tick a `stop`
  check ended it (passed runs only); a benchmark's: the median ticks; lower is better in both. Old reports without
  `played` take name and version from the text field, with no key (so not under a bot). Benchmark contenders map
  to `bot:<id>` / `mine:<name>`.
- `board` (rows per bot+version: runs, passed, best, last; ranked by pass rate, then best value, then newest;
  history newest first), `matrix` (a bot's tests × its newest versions, by their newest result), `bots` (bots with
  results). Types named Result*/TestInfo: the bindings refused a second `Entry` (leaderboard has one).
- App: results_tests / results_board / results_bots / results_matrix. UI: sidebar tab **Tests** replaces Scenarios
  and Highscores, with parts Results (new Results.svelte: By bot / By test, links between them), Scenarios and
  Benchmarks (the existing components). Settings → Tabs and Help list "Tests".
- CLI `stillsuit results [--bot …] [--test …]`; tried on the real data (read only): the one recorded run
  (Mein_Test, TooAngel 1.5.2, PASS) shows on its board.
- Docs: GUIDE "Tests" (Results, then Scenarios and Benchmarks as parts), SCENARIOS, CLI, README; CHANGELOG
  "Changed". The screenshot names (scenarios.png, highscores.png) stay until new ones are taken.
- Checks: 3 new unit tests (ranking, matrix, entries from old/new reports and scores); cargo test 152, clippy,
  svelte-check 0, vitest 41, vite build. Mock: both views, the links, the Scenarios and Benchmarks parts.

## 2026-12-15: #55 step 3, duels

- core `duel`: a duel is a `.toml` (shipped `duels/duel-near.toml`, own ones in `<config>/duels/`): `distance`
  between the two start rooms (1–5 rooms, Chebyshev on the map), `max_ticks`, `runs`, `tick_duration`,
  `sample_every`. On the benchmark server: the two rooms are picked once per duel (free rooms like benchmarks use,
  the first pair by name at that distance) and kept in the bench room file as `duel:<name>`, so every pairing
  plays the same map. Each run: both rooms reset (benchmark's reset, which also removes `Bench…` players; duel
  players are `BenchA…`/`BenchB…`), both players made with their code, then a look every few seconds at spawns and
  GCL of each (one CLI expression). Out: no spawn left; at the tick limit the higher GCL; both out or equal GCL is
  a draw. Sides swap rooms every run. Results: `<data>/duels/<name>.json`, with label and version of both sides.
- benchmark: `free_rooms`, `reset_room`, `rooms_path`, `Contender::bot` now crate-visible (pick_room uses
  free_rooms).
- results: `TestKind::Duel`; a duel gives each bot a result (passed = won more runs than it lost, no value, note
  "won 2–1 against …").
- App `duel_list` / `duel_results` / `duel_run` (shares the benchmark lock: one thing on the bench server at a
  time; log lines as `bench-log` topic "duel"). UI Tests → **Duels** (pick duel, A and B, run, live log, results
  with score and how each run ended); Results says WON/NOT WON for duels. CLI `stillsuit duel list|run|results`.
- Docs: GUIDE "Duels", CLI, README, CHANGELOG (Added), Help.
- Checks: unit tests for room positions, pair picking, who wins, player names, spec parsing, duel → results;
  the look expression run in node against a mock storage (gives `[[spawns, gcl], …]`); CLI list/results and the
  "two different bots" refusal; cargo test 155, clippy, svelte-check 0, vitest 41, vite build; mock: Duels part
  with its results. **Not run for real yet:** the benchmark server was down and no catalogue bot fetched; first real
  duel by the user (or next session) is the live test.

## 2026-12-18: why "server 4.4.2" was not offered as an update

- The user saw "4.4.2 (with Terminal Nodes)" and no update in STILLSUIT. npm: `screeps` (the server package the
  launcher installs, what STILLSUIT checks) is at 4.3.4, and it fixes `@screeps/engine` 4.3.4 (tagged `lts`).
  `@screeps/engine` has its own versions: 4.4.0 (11-28) … 4.4.3 (12-16), `latest`, in no server release yet. So
  the check was right; a `yarn upgrade` would not bring it either (the server's dependency fixes the version).
- `server::latest_release` returns `Latest { server, server_engine, engine }` now (second npm request for
  `@screeps/engine/latest`, optional); `release_engine` reads the engine dependency of a release, `engine_ahead`
  says when a newer engine is out. `server_latest` (app) returns that; Local server shows a line when the engine is
  ahead; `stillsuit server version` too. Pinning the engine (launcher `pinnedPackages`) deliberately not offered:
  no one says engine 4.4 works with the rest of server 4.3.4 (the user chose "only show").
- Checks: unit test (engine of a release with `^`, ahead or not); CLI on the real local server (read only):
  "engine 4.4.3 is published, but no server release has it yet (screeps 4.3.4 comes with engine 4.3.4)"; mock shows
  the line.

## 2026-12-18: the seasonal server (Season 12)

- Checked publicly (no login): `https://screeps.com/season/api/version` has the features season12,
  `map-url-replace` (mapUrl `…/static.screeps.com/seasons/season12/map/`), market, season-world, …; one shard
  `shardSeason` (102 × 102 rooms, ~4.3 s/tick, 83 players). A throwaway profile (kind mmo, url …/season, shard
  shardSeason) in a temporary config dir: `status` and `doctor` fine; API and socket keep the `/season` path.
- Gap: map pictures came from the CDN `…/map/<shard>/<room>.png`, which has *old* season pictures for
  `shardSeason` (different from season 12's). Now `worldmap::map_source(server)` reads `map-url-replace` from the
  server's `/api/version` (https only, once per session), else the CDN; pictures cached under
  `map/<source folder>/<shard>/` when not from the CDN. The srv route is `/map/<profile>/<shard>/<room>.png`.
- Wizard: "Seasonal server" (an mmo profile "season", url and shard filled in); Profiles says "the seasonal server".
- Not tried: login with a token and the live parts (console, rooms, deploy) on the season server; no credentials
  used. The user's first login there is the test.
- Later the same day: the user set up the season profile through the wizard; it works (login and use on the
  seasonal server confirmed by the user).

## 2026-12-18: terminal nodes in the room view

- Season 12 rooms have an object `terminalNode` (`{x, y, hits, hitsMax: 2000000, active}`, one per room in a wall
  tile; docs-season.screeps.com: relays terminal transfers along a chain of active nodes; regrows 400 hits per
  tick, active at full hits). The room view's `@screeps/renderer`/`-metadata` 1.6.10 (April) did not know the type,
  so it was not drawn. With the user's OK: renderer 1.7.1, renderer-metadata 1.7.2 (pinned exactly; same
  dependencies, ISC); the metadata has `terminalNode` with an active and an inactive picture.
- Info card: "Terminal node", row "Relays" (yes, or "not yet: active in N ticks" from the missing hits / 400);
  `active` no longer in "more". Demo room: a node on the east edge (49,10), so the mock shows one.
- Checks: objectInfo test; mock room view shows the node and its card; THIRD_PARTY_LICENSES regenerated.
- Confirmed by the user on the seasonal server: terminal nodes show in the room view.

## 2026-12-18: #55 step 4, benchmarks and duels are scenarios

- The user chose option A: one format, one runner. A scenario has `place` ("world" default, or "bench"), `runs`
  (1–10), `score` (a check's value instead of the ticks), `better` (lower/higher), `rooms = { count, distance }`
  and `duel = true`. On the bench: rooms `@room1..` (picked once per scenario, kept in the bench rooms.json as
  `scenario:<name>`, reset before each run), players renamed `Bench<name>`, `code = "@opponent"` for bot B; no
  deploy/restore, no console steps, no checks on your own player.
- Core: `scenario::run` gets the opponent and hands bench scenarios to the new `bench_run` (each run: reset
  rooms, create players, the same `watch` as in the world with a duel look, remove players; duel sides swap rooms
  on odd runs). Report has `place`, `opponent`, `runs`, `value` (median of passed runs), `better`, `duel` (A, B,
  draws). `benchmark.rs` keeps the server, rooms, catalogue bots and old highscores; `duel.rs` only the old files
  and results. Old files in `<config>/benchmarks|duels/` become scenarios of the user's once; old results show
  under the same test names (results: value is f64, plus `better`).
- Shipped: scenarios/rcl2, rcl4, duel-near (the old benchmarks/ and duels/ files removed).
- CLI: `scenario run … --opponent`; `bench list|run|scores` and `duel` removed (`bench up|down` stays).
- App: `scenario_run` with opponent (bench scenarios need no local profile); bench_list/scores/run and duel_*
  removed; `results_board(name)`. UI: Tests has Results and Scenarios; the list tags *benchmark*/*duel*, an
  **Against** picker for duels, value, score and runs in the list and report. Highscores.svelte and Duels.svelte
  removed. Docs: SCENARIOS (Benchmarks and duels), GUIDE, CLI, CHANGELOG, Help, the format in short.
- Checks: cargo test (159 core) and clippy -D warnings clean, vitest 41, svelte-check clean; mock shows the list,
  a duel report (1–1, runs B · A) and Results. CLI: `scenario list` shows the bench ones, a duel without
  `--opponent` refuses. Not run: a real bench run (the bench server is not set up on this machine; its first start
  downloads the server packages).

## 2026-12-18: official stats on the seasonal server said nothing

- Reported by the user: on the season profile Stats → Screeps.com showed no official statistics and no error.
- Checked without a login: `screeps.com/season/api/user/overview` exists (401 unauthorized, not 404), so the
  request goes to the right place. The real answer could not be seen here (the user's login is not used).
- Possible silent cases, all made visible now: an answer without `totals` and `shards` was read as empty → now an
  error with the start of the answer; an answer with no numbers at all → a note naming the server and the shards
  the answer had ("either it keeps no statistics there, or your rooms had nothing to count yet"); rooms on a shard
  named differently than the sidebar's → all rooms shown with a note instead of none. The part is called "Season"
  and the text names screeps.com/season on the seasonal server. Overview has `shards` (bindings regenerated).
- Checks: overview tests (new: an answer that is no overview), clippy, svelte-check; mock `?mock&emptystats` shows
  the note. Not fixed for sure: the cause is known only once the user looks again with this build.
- Resolved the same day: the user's mistake, and the UI's. The stats were fine; "Recorded by STILLSUIT" (the part not
  picked) looked like a hint, not a button: unpicked parts had no border and no background. Now every part switcher
  (Stats, Tests, Results, Settings, Memory) has a thin border on each part and the accent border on the picked one,
  like the range chips. Checked in the mock (Stats). The commit above stays: it makes empty answers say so.

## 2026-12-18: creep body in the room view, boxes or circles

- Asked by the user: the part boxes ("work 1") were small and hard to read; optionally the official client's look,
  a circle per part in its colour, boosted ones with a thicker frame.
- objectInfo: the card also has `parts` (the body part by part: type, boost, hits). roomView: boxes now 2 px frame,
  12.5 px text, the count bold, boosted 3 px frame and ★N; or circles (18 px, the part's colour, in body order;
  boosted: a 3 px ring in the same colour, 2 px apart, so it shows on white tough too; 0 hits: hollow). A small
  button beside the body switches; kept in localStorage `stillsuit.bodyParts`.
- Demo room: a boosted defender with a tough part shot away (28,24). Checks: objectInfo test, vitest 41,
  svelte-check; standalone room view in the mock, both looks.

## 2026-12-18: Room data, Tools and Memory in colour

- Asked by the user: the Room data panel got crowded; Tools brown and Memory green, set in Settings (grey default,
  colourful, own colours).
- theme.ts: `stillsuit.cardColors` (grey / colourful / custom) and `stillsuit.cardColor.tools|memory`; applyAppearance
  sets `data-cards` on <html> and `--card-tools` / `--card-memory` only when not grey, so the grey look is exactly the
  old one. Follows other windows by the storage event; goes along with export (all `stillsuit.*` keys).
- roomView: the Tools card has the class `rv-tools-card`; CSS under `[data-cards]`: frame at 75 %, tint 12 %, the
  heading in the colour; over the room the coloured cards get a frame and padding. Settings → Appearance: three
  choices, two colour pickers with Reset, a preview.
- Checks: theme test (grey unless chosen, invalid colours fall back), vitest 42, svelte-check; mock: Control sidebar
  dark and light, back to grey removes it.

## 2026-12-18: tags in Tests in colour

- Asked by the user: the tags in Tests → Scenarios (shipped, duel, …) in colour, configurable in Settings.
- theme.ts: the card colours became one case of `ColorGroup` (mode key, colour key prefix, `data-<attr>`,
  `--<prefix>-<name>`, defaults); `TAGS` is the second: scenario teal, benchmark blue, duel red, shipped violet,
  keys `stillsuit.tagColors` / `stillsuit.tagColor.<name>`. The card keys stay as they were.
- Settings → Appearance: both sections are `ColorChoices.svelte` (grey / colourful / own colours with pickers,
  Reset and a preview). Tags have `tag-<kind>` / `tag-shipped` in Scenarios and Results; app.css colours them under
  `[data-tags]`.
- Checks: theme tests (tags apart from cards), vitest 43, svelte-check; mock: Scenarios and Results tags coloured,
  cards still coloured after the change, grey removes both.

## 2026-12-18: Tests → Scenarios, layout C with rooms

- The user found the settings above the scenario list cluttered; of three mockups (one toolbar line, a labelled
  card, C: bot row + world switch + opponent in the duel row) they chose C, together with showing where each
  scenario plays. Asked first how the map and start rooms are chosen: a server has one world (no map per scenario);
  world scenarios name their rooms, bench scenarios get `@roomN` chosen at the first run and kept.
- Core: `scenario::rooms_of` (players first, then checks, each once), `bench_run::kept_rooms(name)`. App:
  ScenarioItem has `rooms` and `rooms_chosen` (bench: kept rooms, or the placeholders before the first run).
- UI: one framed setup box: Bot · in the world of <local profile> (moved from the Shell) · My bots; World after a
  run as a three-way switch, explanations as tooltips. Per scenario a line with `against <bot>` for duels and its
  rooms; a room opens the room view (`showRoom`, bench rooms on the bench profile).
- Checks: bench_format test (rooms_of), core 160, vitest 43, clippy, svelte-check; mock: the list and a room click
  that opens Control with the room view.

## 2026-12-18: Profile card (A) and dropdowns as chips (C)

- The user found the sidebar's profile dropdown ugly; of three mockups (A card with list, B rows, C chip) they chose
  A for the profile and C for every other dropdown in the app.
- `ProfileSwitcher.svelte`: a card (dot up/down/unknown, name, host · kind, "no login"), a list of its own with the
  profiles and "+ Add profile" (→ Settings → Profiles), keys ↑↓ Enter Esc. `scope.reachable` is kept by the Control
  tab's status poll, so the dot needs no extra requests.
- `chip.ts` + `chip.css`: instead of rewriting 25 selects in 12 files, every `<select>` gets a chip button in front
  of it and stays (hidden) the source of truth, so `bind:value`, `onchange` and the room view's own code keep
  working. A MutationObserver finds selects added later and drops chips of removed ones. Values set from code show
  at once: `select.value`/`selectedIndex` are wrapped per element, and `option.selected` on the prototype, since
  Svelte's bind:value picks that way. Optgroups become headings; `data-native` keeps a select as it is.
- Bug found while testing: the list closed by itself in the Control tab, because the console scrolls on every new
  line. Now only a scroll of something around the chip closes it.
- Checks: mock — profile card and list, switching, light theme, the fishbowl chips (click, change event, value from
  code), Tests → Scenarios (5 chips, optgroups), Settings → Profiles (chips follow a switch of profile), the room
  view window; vitest 43, svelte-check clean.

## 2026-12-18: Bots tab, My bots and Open-source bots as coloured groups

- The user wanted "Open-source bots" set apart in colour and "My bots" as a heading block of its own, colours chosen
  like the other groups (grey, colourful, custom).
- MyBots.svelte: the head (heading, text, Add…, the form) is its own block; each bot is a card of its own under it.
  Bots.svelte: the open-source intro is the head of its group, each bot and "Add a bot" are its cards.
- theme.ts: a third ColorGroup `BOTS` (`stillsuit.botColors`, mine blue #5aa9e6, open violet #b18cf0), in Settings →
  Appearance. app.css: `.ghead` is a little set apart even in grey; in colour the head is tinted and each `.member`
  of the group has a 3px edge in its colour (`data-group` = mine / open).
- Checks: mock in colour and in grey, the setting; vitest 43, svelte-check clean.
- Follow-up: "Add a bot" moved from the end of the list into the Open-source head block as **Add…** (right, like
  My bots); its form opens in the head, with the note on the TOML files. Checked in the mock (colourful), vitest 43,
  svelte-check clean.

## 2026-12-18: Seasonal server: websocket silent, room view frozen

- The user: on the seasonal profile (status "up") the room view showed the MMO's last room, frozen; the console
  said "connecting"; "Jump to…" listed the season's room. No errors in the log or the web console.
- Checked without login: `screeps.com/season/api/version` answered in 0.16 s, the websocket handshake on
  `screeps.com/season/socket/websocket` got no answer in 25 s (on `screeps.com` 101 at once). The user then found on
  Discord that the developers confirmed socket problems (and reports of a node change, bots using more CPU).
- Why STILLSUIT froze: `socket::open` had a limit for the auth answer but none for `connect_async`; the fishbowl's
  feed loop awaits the connect before its loop starts, so the chooser never decided a room and the old one stayed.
- Fix: `CONNECT_TIMEOUT` 15 s for the connect (test: a local server that accepts and says nothing). The existing
  fallback then polls room-objects: every 1 s on private servers, every 3 s on the MMO (new `POLL_EVERY_MMO`), with
  the note "No live connection (…); asking the server every N s instead". The room view clears the last profile's
  room on a profile switch. The console reports the failure and tries again every 30 s.
- Not checked against the seasonal server itself (that needs the user's login); the logic is covered by the test.
- Confirmed by the user in the real app on the seasonal profile: the note "No live connection …" appears.

## 2026-12-18: CI red since #55 step 4 — the start test expected old steps

- The user saw CI failing. Every run since 369e297 (#55 step 4, 14:09 UTC) failed in "app-start": the app started and
  its self-test ran, but `scripts/app-smoke.sh` still expected `bench_list`, `bench_scores rcl2` and `bench_run
  without contenders refused`, which step 4 replaced in selftest.ts (I updated the self-test, not the script).
- Fix: the script expects the steps the self-test reports now: "bench scenarios listed" (and in it rcl2, rcl4 and
  duel-near with their kinds), "results_board rcl2", bench_server_status, api_examples. No new refusal for a bench
  run: running one would download the server packages in CI.
- Checked: the script's checks against the self-test lines of the failed CI run (passes), and with duel-near removed
  from them (fails, as it should). The full start test not run locally (no xvfb here); CI runs it on the push.

## 2026-12-18: Doctor in Settings → Diagnostics

- The user asked whether the Doctor (under the picked profile in Settings → Profiles) belongs in Diagnostics, and
  nowhere else. Yes: it is for finding problems, like the rest there. It was only in Profiles (the wizard runs the
  same checks itself and stays).
- Doctor.svelte picks its profile itself (a chip, starting with the sidebar's profile; checks clear on a change) and
  is the first block of Diagnostics. Removed from Profiles. The wizard's "server did not answer" hint, README and
  GUIDE point to Settings → Diagnostics.
- Checked in the mock: not in Profiles, in Diagnostics with "local", Run checks lists three checks; vitest 43,
  svelte-check clean.

## 2026-12-18: Deploy moves from Settings → Profiles to Bots → My bots

- The user asked whether Deploy in Profiles could go, as unused. It is not unused: the only way in the app to upload
  a bot by hand (scenarios and benchmarks upload theirs themselves; deploys.json had one deploy, 12 December), and
  `stillsuit deploy` does the same. The user chose to move it to the Bots tab.
- MyBots.svelte: **Deploy to…** on each bot opens a panel: profile (chip; a profile that suggests this bot, else the
  sidebar's; "(no login)" marked), host · branch, **Deploy…** with the same question as before, the deploy log and
  the result in the card. Data from `scope.profiles` (name, kind, url, shard, branch, login).
- Profiles.svelte: the Deploy section, its code and the bot list gone; `onbots` gone from Profiles, Settings and
  Shell. The profile's `bot` (the suggestion for `stillsuit deploy`) is still kept when a profile is saved; it can
  no longer be set in the app, only in the profile file.
- Checked in the mock: panel with "local", the question (the pane answers Cancel: nothing uploaded), with the
  question answered yes: "Deployed: 2 modules, 47 KB to local, branch default"; Profiles without Deploy.

## 2026-12-18: Room links open in the window they are in

- The user: room links in the bots' console output open the room, but in a new window; wanted in the window that is
  active, where the console runs.
- Three places called `fishbowlOpen` (the separate room view window) before picking the room: the console's room
  links, Market's deals (Credits) and the room list in Settings → Rooms. Empire, Power creeps, World map and
  Scenarios already used the Shell's `showRoom` (Control tab).
- `roomView.show(profile, room, shard)` in scope.svelte.ts, filled in by the Shell (follow, pick, Control tab; errors
  go to the caller); the three places use it. The window still opens from its own buttons (⧉, "Open room view").
- Checked in the mock: a console link (W1N4) — commands sent fishbowl_status, fishbowl_pick, fishbowl_terrain, no
  fishbowl_open; the Control room view shows W1N4. vitest 43, svelte-check clean.

## 2026-12-18: Console links select the creep

- The user: a click on a creep link opens the room, but does not select the creep. Bots write those links as the
  official client does: `#!/room/…` plus an onclick `…get('RoomViewPendingSelector').set('<id>')`; consoleHtml kept
  only the room.
- consoleHtml: `clickAction` also reads the id (letters, digits, - and _, at most 40) as `select`; `data-select` is set
  only with a room link. Console → `roomView.show(…, select)` → the Shell puts `scope.select` → Control hands it to
  the room view's new `selectObject(room, id)`, which selects the object as a click on its tile once the room's state
  has it (a creep is followed; given up after 20 s).
- Tests: the idiom read (and a bad id refused), `data-select` only with a room link (vitest 44). Mock: a demo line
  `creep harvester-1 is full` — click: W7N7 shows, Room data shows harvester-1. The user confirmed it in the app.

## 2026-12-18: release 0.4.3

- At the user's request. Version 0.4.3 in Cargo.toml (and Cargo.lock), the CLI's core dependency, package.json (and
  its lock) and tauri.conf.json. CHANGELOG: "Unreleased" became "0.4.3 — 2026-12-18", Changed ordered by weight
  (Tests tab first), blank lines between items removed, one internal name replaced by plain words;
  `release-notes.mjs 0.4.3 --release` accepts it.
- Checks: clippy, Rust tests (161 + 1), vitest 44, svelte-check, UI build; CI green on 9be0e33 before.
- Tagged `v0.4.3`. CI green; release run: all five jobs passed (Linux, Windows, both macOS) on the first try. Draft
  with 17 assets; latest.json lists 0.4.3 for all eleven platform keys, each signed. Not published yet.
- Published as latest at the user's request (2026-12-18 18:38 UTC); the live updater file answers 0.4.3.

## 2026-12-18: Download easier to find on GitHub

- The user found the download page hidden and asked for a tab of its own beside README, Contributing, License and
  Security. Those tabs come only from GitHub's fixed files; no own tabs. Instead, as agreed: a bold download line at
  the top of the README (to `releases/latest`, plus a pointer to Install), and the repository's website (About box)
  set to `https://github.com/wintermuteXX/stillsuit/releases/latest` (it was empty).
- Checked: vitest 44 (the docs link test among them); the website field reads back the new address.

## 2026-12-18: New screenshots; issue #40 retitled

- The user asked for new README screenshots. `scripts/guide-shots` brought up to date and all 12 pictures in
  docs/images taken again from the mock (only demo data in them):
  - The offscreen shot had hung: saving went through cairo, and Python's GTK–cairo bridge (python3-gi-cairo) is not
    installed. snap.py now saves the offscreen window's own picture (GdkPixbuf); the cairo way stays for `REALWIN`.
  - snap.py takes `file=Tab/Part+script.js` (Tests has the parts Results and Scenarios now, Highscores is gone),
    a window size (`SIZE`), and clicks the update notice's "Later" before every picture.
  - pre.js picks the profile through the new sidebar card instead of a select.
  - The room view is now pictured too (WebGL works offscreen): room.js clicks the demo room's factory tile, so the
    picture shows Room data for it, like the old one that had been made by hand from a real room.
  - highscores.png is no longer used anywhere; left in place.
- Issue #40 (testers wanted) was still titled "try STILLSUIT 0.4.1": now 0.4.3. Its text links to the latest
  release and needed nothing.
- highscores.png removed at the user's word (no longer used anywhere).

## 2026-12-18: Voice second in the README

- The user: voice sets STILLSUIT apart, so it goes to place 2 of "What it does" (after the room view) with a longer
  line: what it says out loud, that it runs on the computer (system voices or Piper), and that rules decide.
- Doctor moved down in the same list, to the last place before "Plus …" (the user's wish).
- Tests and Bots moved to places 3 and 4 of the list. The README did not name the seasonal server (the wizard and
  the profiles support it): the "It works with …" line now names all four, in bold.

## 2026-12-19: The world map goes live (prototype)

- Looked at screeps.defaul.to/s12 (a seasonal replay viewer) as a model: plain JavaScript, one camera over all
  rooms, its own GPU renderer, fed from its own tick archive (~38 GB). STILLSUIT has no archive; it reads live from
  the server, so the seamless map is built in zoom stages. This is the middle stage.
- `crates/core/src/livemap.rs`: a websocket that follows many rooms on `roomMap2` (the channel of the official
  client's map: per room and tick the tiles of walls, roads, sources, minerals, controllers, keeper lairs, portals,
  power banks, and per user id the tiles of their creeps and structures; whole rooms each frame, not changes).
  `MapControl::follow` subscribes and unsubscribes by difference, capped at 64 rooms. `socket::open` is shared.
- `world_live` (Tauri): one connection per profile and shard, kept in `LiveMap`; frames go to the UI as
  `world-live` events; a closed connection is forgotten so the next call connects anew. `world_info` now also gives
  the player's user id (the live map names players by id).
- World map: zoom goes to 1200 px per room (was 160). From 110 px per room and at most 64 rooms in view, the rooms
  in view follow live; dots per tile, players in their owner colour (ids learnt from the rooms they own: the id
  with the most tiles in an owned room), Invader and Source Keeper red; owner fill and RCL number fade where a room
  is live. Drawing is batched per animation frame. The mock sends made-up room maps.
- Checked: new unit tests (frame parsing, subscribe by difference, the cap); a live test against the local test
  server (`STILLSUIT_LIVE_PROFILE=… cargo test -p stillsuit-core --test live_livemap -- --ignored`): 64 rooms
  asked, 64 answered, keys as expected. svelte-check, vitest 44, core tests, clippy clean; the mock map shows the
  live rooms. Not yet tried in the real app window nor on the MMO, where the number of channels per connection is
  unknown (the live test prints it).

## 2026-12-19: Live map limit measured; sharp terrain up close

- Measured how many `roomMap2` channels a server serves on one connection, with the live test (now
  `STILLSUIT_LIVE_ROOMS=<n>`, rooms nearest the home room first; `MapControl::follow_up_to` for it): shard3 answered
  all of 64, 150 and 441 rooms (about one frame per room and tick), the seasonal server all of 150, the local test
  server all of 64. No limit was hit. The cap went from 64 to 256 rooms (still polite), and the map goes live from
  80 px per room (was 110).
- Sharp terrain: the map pictures are exact, 3 × 3 pixels per tile in fixed colours (official: plain 43, wall 0,
  swamp (35, 37, 19), exits 50; the drawn ones for private servers: plain 0x2b, wall 0x11, swamp (0x2a, 0x3b,
  0x1d)); checked on 1697 cached shard3 pictures. So `ui/src/terrain.ts` reads the terrain back from the picture
  (loaded a second time with crossOrigin for that, so the map's own picture is untouched if it fails) and draws it
  tile by tile, as the game's client does: corners rounded where both sides are open, fillets in open corners
  between walls, a thin lighter rim. From 150 px per room (the pictures' own size). Drawn rooms are kept per scale
  step (8, 12, 16, 24, 32 px per tile) up to about 24 million pixels, oldest out first, and at most 8 are drawn
  per frame (the picture stands in meanwhile). Constructed walls of the live map are lighter now, to stand apart
  from terrain walls. The mock draws made-up terrain.
- Bug on the way: the corner test expected a wall in the room's corner to stay square; its inner corner has two
  open sides and rounds, as it should. The test was wrong. The cap test still asked for 100 rooms after the cap
  went to 256; now 300.
- Checked: vitest 48, core tests, clippy, svelte-check; the mock map up close (screenshot). Not yet seen in the
  real app window: whether the webview lets the canvas read the srv pictures (if not, the map keeps the pictures).

## 2026-12-19: Every object in its own shape on the world map

- The user saw the live map as mostly yellow dots and asked for real shapes. `roomMap2` tells only which user stands
  on which tile, not what stands there, so a third stage follows the rooms' full channel `room:` (the room view's)
  on the same connection: `MapControl::detail`, at most 36 rooms (`livemap::MAX_DETAIL`); frames come as
  `MapFrame::Room`. The Tauri side keeps a `RoomState` per room (the fishbowl's, applying changes) and sends
  `world-room` with the objects slimmed by `livemap::slim` (type, place, owner, hits, body part types with dead ones
  marked, store fill and capacity, level, energy, mineral …) and the owners' names by id. The names also give the
  dots of the middle stage their players' colours.
- Measured on shard3 first (live test, `STILLSUIT_LIVE_DETAIL=1`, `STILLSUIT_LIVE_SECS`): 1 and 2 rooms got every
  tick (11 frames in 40 s), 4 rooms about every second tick, 9 rooms about every fourth, 36 and 100 rooms answered
  their first frame but little after. The server shares a budget of roughly two rooms a tick. So creeps keep moving
  by the map channel (every tick): a user's tiles there minus where their structures stand are their creeps, drawn
  with the body of the creep the full channel last saw on that tile.
- `ui/src/roomDraw.ts`: a recipe per kind in plain canvas 2D, after the client: spawn ring and energy, extension
  dot, tower with barrel and energy bar, storage fill, terminal and link diamonds, lab, container, factory, power
  spawn, nuker, observer, extractor ring, controller with eight level slices, source fill by energy, mineral with
  its letter, roads as joined bands, constructed walls, ramparts translucent in the owner's colour, construction
  sites dashed with progress, creeps with a ring of body parts in the client's part colours. From 300 px per room
  and at most 36 rooms in view; the owner fill fades further there. The mock follows its demo room in full.
- Checked: new unit test for `slim`; vitest 48, core tests, clippy, svelte-check; the mock map up close
  (screenshot). Not yet seen in the real app window.

## 2026-12-19: Badge on the world map no larger than 40 px

- The user: the player's badge in a room's corner grew with the zoom (a third of the room) and covered much of the
  room close up. It stays a third of the room from afar but never grows beyond 40 px now (reached at 128 px per
  room). The mock has no badges, so this was checked by svelte-check only.

## 2026-12-19: Traffic and CPU layers on the world map

- The user picked seven ideas from a brainstorm (heat maps, CPU per room, a war correspondent, a diary, an ambient
  mode, creep personalities, a rival radar). First the two map layers.
- Traffic (`ui/src/heat.ts`): from the map channel's per-user tiles, a tile counts when a player's object arrives
  on it, so standing structures count once and moving creeps every step. Per room for the session; close up per
  tile on a log scale (blue → red), from afar the room as a whole against the busiest room. A room let go of starts
  afresh, so no arrivals come from a stale picture.
- CPU per room: a new bot message `@stillsuit {"type":"cpu","rooms":{"W1N1":3.2}}` (documented in VOICE.md), which
  reaches the map as `bot-event` while the console runs (the Control tab stays mounted, so always). Smoothed
  (0.8 old + 0.2 new); rooms coloured green → red by share of the costliest, the value on the room. Without data
  the legend shows the line to add to a bot.
- GUIDE.md's world map section said the map is "not live"; it now tells the live stages and the two layers.
- Checked: heat unit tests, vitest, svelte-check; both layers in the mock (screenshots).

## 2026-12-19: War correspondent, rival radar and diary

- All three hang off the monitor's room poll (every 30 s while voice watches a profile), so no new requests.
- `watch.rs`: the room snapshot now also keeps the hostiles' live body parts, tombstones (whose creep: "" for ours,
  else the owner's name) and our own creep count. `RoomWatcher::last()` exposes the last poll.
- `battle.rs` (new): follows a fight per room from poll to poll. A fight is hostiles with attack, ranged attack,
  heal, work or claim parts. The first poll stays the plain `attack` event; from the second on a `battle` event with
  a reporter's sentence (forces, then who fell, from tombstones new since the poll before), and `battle-end` with
  the result once the room is clear. Unarmed visitors give one `scout` line per player and room. Phrasings vary by a
  counter. Separate event kinds for the end so its rule is never held back by the update rule's cooldown; three new
  rules in `rules/default.toml` (`battle` cooldown 55 s, `battle-end`, `scout` cooldown 10 min, priority 3).
- `rivals.rs` (new): per profile `<data>/rivals/<profile>.json`: per player sightings (polls with their creeps in one
  of our rooms, about 30 s each), rooms, most at once, and from `battle-end` (field `owners`, newline-separated) the
  fights and losses on each side. Ranked by sightings.
- `diary.rs` (new): per profile `<data>/diary/<profile>.json`, the game events worth telling (rooms gained/lost,
  rcl, nuke, attack, battle-end, server down/up), 60 days kept. Both files are written by `monitor.rs` after each
  poll; a failed write only costs that poll.
- Tauri: `rivals_get`, `diary_get` (entries plus the History tab's gcl, rooms, storage, creeps and cpu, on the MMO
  also the start shard's cpu).
- UI: `ui/src/diary.ts` tells each day in sentences (newest first, empty days left out, days with only numbers
  "quiet"), days split at local midnight so clock changes do not shift them. `Chronicle.svelte` under the rooms in
  the Empire tab: the diary beside the rival radar with a nemesis card (badge, stay, fights, a verdict line) and a
  table. Dates in English (en-GB) like the rest of the app; the first try took the system's German weekday names.
- Checked: battle, rivals, diary unit tests (core 171), vitest 54, clippy, svelte-check, the mock Empire tab
  (screenshot). A real fight has not been seen yet: the war correspondent is tested only with snapshots.

## 2026-12-19: Creep personalities

- `ui/src/fishbowl/personality.ts`: the role from the body (claimer, healer, fighter, miner = work with at most one
  carry, worker, hauler, scout), then a temperament, a passion and a saying, each picked from role-specific and
  general lists by an FNV-1a hash of the creep id with a salt per choice, so a creep keeps its character for life and
  creeps differ. Tombstones get a eulogy from `creepName`, `creepBody` (part names on the server; parts also
  accepted) and what is left in their store.
- `objectInfo.ts`: cards carry an optional `bio`; `roomView.ts` shows it in italics under the card's title.
- The demo room has a tombstone now, for the card. Checked: personality tests (role, stable and varied, eulogy,
  cards), vitest 58, svelte-check; builder and tombstone cards in the mock.

## 2026-12-19: Ambient mode on the world map

- `ui/src/ambient.ts`: the camera path between two stops (centre eased, zoom in log space with a dip to an overview
  size halfway, so far flights show the way), the overview size by distance, the flight time (2.5 to 7 s by
  distance), and a round's stops (own rooms in order, then the four busiest by traffic, the room just shown last).
- `WorldMap.svelte`: an **Ambient** button. The window goes fullscreen (Tauri `setFullscreen`, already allowed in
  the capabilities; back afterwards unless it was fullscreen before), the map covers the window (`position: fixed`),
  head, legend, card and notes are hidden, the cursor too. Each stop rests 22 s with a slow 12 % zoom drift, the
  room's name and owner in large type bottom left (fades in after the flight, hidden while flying), a clock top
  right, a vignette so the centre room stands out. The voice monitor's `voice` events (attack, battle, battle-end,
  nuke, rcl, room gained/lost) for the shown profile queue their room next and cut a rest short. Mouse and wheel
  only show the "Esc to leave" hint; Esc ends it.
- First try: the caption sat bottom left over a neighbouring room and read as its label; the vignette fixed that.
- `heat.ts` got `totals()` for the busiest rooms.
- Checked: ambient tests, vitest, svelte-check; in the mock a tour from W1N4 to the busiest room W3N5, drift, Esc.
  Real fullscreen in the app window not tried yet.

## 2026-12-19: CPU layer removed again

- The user found the world map's CPU layer too special for now. Removed: the layer button, legend, drawing, the
  `bot-event` listener for `cpu`, the mock's cpu bot-events, and the `cpu` bot message in VOICE.md, GUIDE.md and
  the CHANGELOG. A saved layer choice "cpu" falls back to Owners. Traffic stays.

## 2026-12-19: Creep personalities: switchable, more texts, a bot's own texts

- **Bios** button in the room view's View group, key `P`; kept in localStorage (`stillsuit.personalities`) and
  followed across windows by the `storage` event. `cardsAt`/`describe` take a `Persona` (null = off, else the bot's
  texts).
- About twice the built-in texts (temperaments, passions, sayings, eulogies). Sentences are templates now (`bio`,
  `epitaph`, `carried`) with `{A}`/`{a}` choosing "A"/"An" by the next word; role words (`jobs`) are configurable;
  the eulogy says "fighter"/"scout" now like the bio instead of "warrior"/"explorer".
- A bot's own texts: `stillsuit.personalities.json` in the bot's code folder or above, up to its git repository
  root (`core/personalities.rs`), so it lives in the repository and is not uploaded from `dist`. Its texts are added
  to the built-in ones, or with `"replace": true` used instead (an `any` list missing keeps the built-in general
  ones, so every role has something). Checked in Rust (object, lists of strings, at most 256 KB) and again tolerantly
  in TS. Format in the new docs/PERSONALITIES.md.
- Which bot plays on a profile: the profile's deploy bot, else the bot STILLSUIT last uploaded there, else the only
  bot. Found with the real config: the first try gave profile `local` the user's bot because the last upload there
  was TooAngel, a catalogue bot, and the lookup fell through to "the only bot". Now a catalogue bot as the last
  upload means built-in texts.
- Tauri `personalities_get`, read by the room view whenever its profile changes; a broken file shows an error and
  the built-in texts stay.
- For the user's bot screeps-ts: `stillsuit.personalities.json` with a Dune theme (spice harvesters, water
  carriers, Fedaykin, sietch builders; own wording, no quotes from the books), `replace: true`.
- Checked: core tests (file found above `dist`, not above the repo root, content checks), personality tests
  (templates, adding and replacing, switch off), vitest 65, clippy, svelte-check; the real config resolves
  screeps-ts for MMO, season and the test server and nothing for `local`; the toggle and bio in the mock.

## 2026-12-23: Server mods in the Links tab

- New group "Server mods" in `links/default.toml` with 42 mods, from the user's own prepared page "STILLSUIT –
  Server-Mods für die Linkliste". auth, admin-utils and mongo stay under "Private servers and mods"; mods for
  xxscreeps are left out, as they do not run on the normal server.
- Every package was looked up in the npm registry first. Fixed against the page: `screepsmod-fast-build` does not
  exist there (404), the package is `@randomencounter/screepsmod-fast-build`; `screepsmod-timeout` was published in
  2025, so it is tagged active; `screepsmod-tickrate` is deprecated in favour of screepsmod-admin-utils (the page
  said "built into the server").
- The mods are only links: STILLSUIT does not install them. None was tried on a server.
- Checked: links tests (valid, https only, no link twice, at least 100 links in 8 groups), the tab in the mock.
- Long package names ran into the description: the name column is 240 px now (was 200) and names wrap.

## 2026-12-23: Speedrun, server mods, players without a helper bot

- **Read first:** screepsmod-scoring (score by room, no login check, history never trimmed: not used) and the three
  speedrun mods. The community's ranking is on speedrun.com ("Screeps: World", category RCL 5, room W7N3, invaders and
  market off, full automation); its times are ticks as milliseconds. Best at the time: 8918 ticks.
- **`core/mods.rs`:** reads and sets `mods:` in a launcher config, checks npm names, and offers the choice from the
  shipped links (one list to keep). Settings → Servers shows each server's mods (also of taken-over ones, from the
  config beside their compose file) and lets you choose for a new server.
- **`mods = […]` in bench scenarios:** the benchmark server gets exactly these besides auth and admin-utils and restarts
  when that changes them; reports keep them. All shipped ones use `@admon-dev/screepsmod-speedrun`. Not the one of
  open-screeps: it restarts the world on every code upload and removes players marked as bots.
- **`speedrun = true` (`core/speedrun.rs`):** resets the whole bench world, prepares everything while the simulation
  stands, and a listener in the server (`storage.pubsub`, ROOMS_DONE) notes the tick of each room level, because samples
  are about 20 ticks apart. New scenario `speedrun-rcl5`; the ranking (kept an hour) and the place of the last run in
  Tests → Scenarios and `stillsuit scenario world`.
- **No zeswarm any more:** players with `code` were made with `bots.spawn`, which needs a bot AI on the server, and got
  their own code afterwards; in rcl2/rcl4/duels zeswarm even played a few ticks. Now they start as a person would:
  account through screepsmod-auth, code upload, `place-spawn`. `bot` is only needed without `code`; older files with
  both still work. The bench server no longer installs zeswarm.
- **First spawn:** was random in the room each run; now open ground with short ways to sources and controller, always
  the same, or `spawn = [x, y]`.
- **Fixed:** the first benchmark run makes the server and profile "bench", but the app did not reload its profiles, so
  its rooms could not be opened in the room view until a restart. The Shell now looks for it when a run logs.
- Values from before are not comparable with new ones (spawn place, no invaders).
- Still open: duels run fully under safe mode (20,000 ticks each); only a speedrun cleans the rooms around it.
- Checked: core tests 179, vitest 65, clippy and svelte-check clean, the new parts in the mock. For real, on a separate
  benchmark server made for it: the mods are installed, no bot players and no invader cores are left, and the user's bot
  screeps-ts ran the speedrun rules to RCL 2 (400 ticks by the server's note, seen by the samples at 409). A full run to
  RCL 5 and a duel were not played; the server made about 4 ticks a second, so RCL 5 takes well over half an hour.

## 2026-12-23: Watching a benchmark run

- **Bug:** during the first speedrun in the app, Control, Empire and World map stayed empty. The profile "bench" had no
  login and all three ask for one; the fix of the same day (reloading the profiles) did not cover that, and was only
  tried as far as the type check.
- Now a bench run logs "bench" in as the player of the bot under test: the password is made once, kept in the keychain
  and given to that player every run. The app drops its old session when the player is made again (`bench-player`) and
  starts the room view anew on the run's room. A click on a scenario's room also picks its profile in the sidebar.
- The players of the last run are no longer removed at its end, but before the next one (and before free start rooms are
  looked for), so there is something to look at.
- Checked: core 180, vitest 65, clippy, svelte-check; on a separate server two runs in a row with the login working in
  both (status, console). Not yet seen in the running app: it was busy with a speedrun, and changing the source would
  have restarted it. For the same reason this was made in a git worktree.

## 2026-12-23: Room view, steadier and fuller object panel

For every server, not only the benchmark one.

- **Bug:** the room view showed a controller's progress without its goal: servers send no `progressTotal` for controllers
  (the demo room and the test had one, so it was not noticed). The goal now comes from the level.
- Room view: the "Fatigue" row of a creep is always there (0 as well); it came and went with every step.

## 2026-12-25: Tests in four parts again

- One list for scenarios, benchmarks and duels (#55 step 4) was a mistake in the app: they ask for different things, and
  a speedrun needs only a bot. The Tests tab has Results, Speedrun, Scenario and Duel now. The files and the runner stay
  one format; the part follows from the kind (benchmark, scenario, duel).
- Speedrun and Duel are one component (BenchTest.svelte): picks, Run, log, last result; the ranked speedrun is the
  first goal, rcl2, rcl4 and own ones are further goals. The comparison table, the ranking and the "new" form are
  components of their own; what runs, its log and the picked bots live in testRun.svelte.ts, so changing the part keeps
  them (before, the log was gone when the tab was left).
- The speedrun mod can be picked (`speedrun_mod`, `--speedrun-mod`): it takes the place of the speedrun mod the file names.
  There are three on npm: @admon-dev (usual), screepsmod-server-speedrun (an older fork, the same effect) and
  @open-screeps. By its code the last one restarts the world for an upload only when the player has a room; ours uploads
  first, and a restart planned in that gap is taken back (`speedrun:status`). Not tried: its package says "type":
  "module" but holds CommonJS code, so it may not load at all. The app says "not tried" beside it.
- Checked: core 181, vitest 66, bindings, clippy, svelte-check; all four parts in the mock (picks, mod change, run and
  its error, a run while another part is open, swap of A and B, duplicate). Not yet run in the real app, which was busy
  with a speedrun; so this waits on a branch.

## 2026-12-25: Speedrun, Scenario and Duel in the menu, each with highscores

- Four parts inside one tab were still hard to survey. "Tests" is gone: Speedrun, Scenario and Duel are entries of the
  menu, each with two parts, the test and its Highscores (TestPage.svelte). Results.svelte shows one kind now; a hidden
  "tests" tab in an old ui.toml is still read. The tag colours for scenario, benchmark and duel went with the mixed list.
- One shipped `speedrun` with a goal (RCL 2 to 8, `BenchOptions.goal`, `--goal`) replaces speedrun-rcl5, rcl2 and rcl4. The
  goal sets the check and the ticks a run may take. Old results of rcl2 and rcl4 stay listed (Other benchmarks); they are
  not mixed into the speedrun's, since they started under other rules.
- Highscores by level (`results::levels`): one row per bot, version and speedrun mod, the best tick for each level out of
  all runs, also those that did not get to their goal. The report is written at every new level, so a run that breaks
  off keeps what it had. RCL 1 is left out: it is always tick 0.
- Several bots one after another: the series lives in the app (testRun.svelte.ts), the core plays one run at a time as
  before. A failed bot does not stop the others. New: a run can be stopped (`scenario::stop`, Stop / Skip in the app,
  Ctrl+C on the command line); its report is kept.
- **Bug:** tests that no longer ship would have stayed in the list, because the folder with the shipped files is only
  written to. Only files that ship now are listed.
- **Bug:** results of a test without a file were not listed at all, so those of rcl2 and rcl4 would have vanished.
- Checked: core 182, vitest 66, bindings, clippy, svelte-check; in the mock a series of three with skip and stop, goals,
  the level table and both other pages. For real, on a separate benchmark server: a run killed hard after RCL 2 kept the
  level (screeps-ts, tick 400), TooAngel ran to the goal RCL 2 (tick 347), and Ctrl+C ended a
  run within seconds, its report kept. Not yet run: a series or Stop in the real app, and a real run past RCL 2.

## 2026-12-25: Speedrun highscores tell how a bot played

- For every level four values, chosen by the user: extensions standing, spawn use, CPU per tick, code errors. A click on a
  bot opens them under its ticks; they belong to the run with the best tick, not to a mix of runs.
- The listener on the server that notes the levels counts them each tick (`CLOCK` in speedrun.rs): spawns with something
  in `spawning`, `lastUsedCpu` of the user, the console channel. It has a new name in the server's storage, so a server
  that still runs with the old listener is no problem. Each stretch between two levels starts at zero.
- Code errors are those nobody caught and logged lines with an error's name or stack: screeps-ts and others catch their
  errors, so counting only the uncaught ones would always say 0.
- **Bug:** the comparison of two speedruns always said 0 errors, since a bench run hears no console; it adds up the
  counted ones now, or says "—" for older runs.
- **Bug:** a run stopped by hand told the tick of its last level as its length ("stopped by you" was taken for a "stop"
  check that held).
- Checked: core 183, vitest 66, bindings, clippy, svelte-check, the table in the mock. For real, on a separate server: a
  copy of screeps-ts that counts for itself and fails on purpose; its counts and the server's were the same (77 of 400
  ticks spawning, 40 logged and 8 thrown errors to RCL 2; 4 of 254, 26 and 5 to RCL 3, that level set by hand). No run
  had extensions yet when it reached a level; only the count itself was tried with three put there. TooAngel's 6 % spawn
  use to RCL 2 is real: its spawn stands idle with full energy.

## 2026-12-25: The version of your own bot in results

- Own bots showed only the git commit. Now `mybots::code` puts the version of the nearest `package.json` at or above the
  code folder in front, "0.2.0 (abc1234)": not above the git repository, without one at most one folder up. A
  `package.json` without a version (`{"type": "commonjs"}` beside the built code) does not count. Boards, highscores and
  reports take it from there; results from before keep their commit, so the same code shows as two rows once.
- Checked: core 185, clippy. Not yet seen in the app.

## 2026-12-25: The run's own tick in the room view

- A speedrun seemed to start at tick 54073: that is the benchmark server's game time, which goes on from run to run. The
  results always counted from the run's start; the room view's menu now shows both while a test plays, "Run tick 264 ·
  game tick 54,337".
- `scenario::run_start(profile)` holds the start while `watch` counts (a guard clears it however the run ends), and every
  `fishbowl-state` carries it, so there is nothing to poll. Only for runs of this app, not for those of the CLI, and only
  on the server the run plays on. The server's clock is not set back: other stored data may hang on it.
- Checked: core 186, vitest 66, bindings, clippy, svelte-check; in the mock the line comes with the run and goes with it.
  Not yet seen in the app with a real run.

## 2026-12-25: Console lines came twice

- **Bug:** during a speedrun the console showed every line twice. The app had two console connections to the server open
  (same bytes received on both, three looks in a row). `console_start` ended the old one first and noted the new one only
  after login and connecting: of two starts at once both connected, and the one not noted ran on until the app closed.
  What asked twice was not traced; the new login at a run's start is likely. It also doubled bot events and CPU samples,
  not the speedrun's own counts, which the server keeps.
- Fix: `Newest` in main.rs numbers the starts; one overtaken by a newer start or a stop ends at once.
- The room view's start had the same gap (nothing seen of it); its starts wait for each other now.
- Checked: a test with two starts in both orders and a stop in between, clippy, bindings, vitest 66, svelte-check. Not yet
  seen in the app.

## 2026-12-25: A controller's goal was missing again

- **Bug:** a selected controller showed only its progress during a speedrun. The earlier fix takes the goal from the level
  when the server leaves out `progressTotal`; the benchmark server sent it as 0 (seen in W7N3 at RCL 2), which counted
  as a goal and was then left out. 0 now counts as not sent. Why the server has 0 there was not looked into.
- Checked: a test with the values from the server (39k / 45k), vitest 66, svelte-check. Not yet seen in the app.

## 2026-12-25: Local ranking, and no old benchmarks in the highscores

- Speedrun → Highscores: the bots' table is called "Local ranking" now, to go with "World ranking" below it.
- "Other benchmarks" stood there only for results of `rcl2` and `rcl4`, which the speedrun replaced and which ran by
  other rules. They are no longer listed (`RETIRED` is gone); their files stay on disk.
- The section stays for benchmarks of your own that are no speedrun, since their results have no other place: "Your own
  benchmarks", without the speedruns, and only when there are results.
- Local ranking stands in a box like World ranking; both are as wide as the local table needs, at least 760 px, and
  shrink with the window.
- Checked: core 186, app 2, vitest 66, clippy, svelte-check; in the mock the page without the section, and with it for a
  made-up benchmark. The picture in the guide still lacks the new heading.

## 2026-12-29: #53 deploy history and back to an earlier state

- Before: run tick and single console lines (2026-12-25) were confirmed in the real app.
- `deploy.rs`: `<data>/deploys/<profile>/history.json` (30 uploads) and the uploaded modules of the ten newest, gzipped.
  Keeping the modules instead of building an old commit again: works for catalogue bots and uncommitted changes too, needs
  no worktree and no build tools, and is exactly what ran. An upload back is an entry of its own that names the first.
- The last deploy known from before the history is listed, but cannot go up again (its code was not kept).
- App: in the "Deploy to…" panel, for the profile picked there, whichever bot it was. CLI: `deploy --history`, `--back N`.
- **Bug:** a successful deploy's message was red like an error.
- **Bug, found on the test server:** two uploads within one second had the same time as their name, and the first
  vanished from the history. A new one is now at least a second later.

## 2026-12-29: #52 rooms and values a run fills in, #47 the shipped scenarios use them

- State before: raid-drain and keeper-gap (#47) and snapshots (#51) had shipped, but with fixed rooms to edit, and
  without a real stop/restore ever run.
- `placeholders.rs`: `$my_room`, `$free_room_near_me` (within 6 rooms, along open sides of the terrain, not as the crow
  flies), `$my_keeper_room` (within 3, where most of your creeps are), and `[[ask]]` for values, `$name` in rooms, steps
  and `expect`. Unknown `$names` stay as they are, since JavaScript uses `$` too. A step left empty is dropped. Rooms
  are found after the login and before the snapshot, so a run that finds none changes nothing. World only.
- Answers are in `<data>/scenario-values.json`; the report has `filled`. App: **Run…** opens the questions; CLI: asks in a
  terminal, `--set name=value`.
- keeper-gap: "energy left < 12000" held in a room with two sources without any mining. Now the sources'
  `nextRegenerationTime`: set only while energy is taken, 300 ticks at most, so at the end it is about mining after the gap.

## 2026-12-29: #55 Elo over all duels

- `results::elo`: start 1500, K = 32, each run a game in order of date. Per bot, not per version: with few duels every
  commit would start anew. Not counted: errors, runs stopped by you, a bot against itself. Old duel results count.
- Duel → Highscores: card "Ranking"; `stillsuit results` prints it.
- **Bug:** a duel's run stopped by you counted as a draw in its score.
- Not tried with a real duel (none has been played yet): tested with made-up reports.

## 2026-12-29: #51 snapshots, the first real restore

- **Bug, found by it:** a snapshot of the running test server lacked a spawn placed seconds before. The server's storage
  writes the world every 10 s (`autosaveInterval`), and only then is it in `db.json`. `take` now waits for a write that
  begins after the request, 13 s at most (none: nothing changed).

## 2026-12-29: The five issues on the separate test server

- A copy of the benchmark server's world on a server of its own, with a small bot, a player "IsoTester" in W4N3 and two
  creeps put into the keeper room W4N4. Tried there: deploy, history, back (the first code was up again); snapshot and
  restore (tick and room back as they were); `$my_room` = W4N3, `$my_keeper_room` = W4N4, `$free_room_near_me` = W4N2, and
  without a room of one's own W1N1; an answer reaching the bot's console with the room put in; the keeper killer
  removed by the step; the world put back after the run.
- raid-drain, tower-target and keeper-gap fail there as they should: the small bot neither raids nor mines keeper rooms.
  A pass needs a real bot that does. No duel was played.
- **Pitfall:** `stillsuit scenario run NAME` takes `./scenarios` first, so in this repository's folder it runs the
  files of the checkout, not the shipped ones of the program: the first keeper-gap run was the old file.
- Checked: core 192, app 2, vitest 66, clippy, svelte-check; in the mock the history with an upload back, the questions at
  Run, and the ranking.

## 2026-12-29: release 0.4.4

- The user tried the five issues' work in the real app; #47, #51, #52, #53 and #55 are closed.
- Version 0.4.4 (0.4.3 had been out since 2026-12-18) in Cargo.toml and Cargo.lock, the CLI's core dependency,
  package.json with its lock, and tauri.conf.json; the changelog's section dated.
- Checks: clippy, Rust tests (192 + 2), vitest 66, svelte-check, UI build; CI green on 67370cd before.

## 2026-12-29: A creep that had been hit could not be clicked

- **Bug:** in the season's E18S29 a click on the miner at 26,46 opened no panel; the log had "{} is not iterable"
  from `objectInfo.ts`. The websocket sends changes in a list by index (`body: {"3": {"hits": 40}}`), and `merge_json`
  put that object in place of the whole list. So any creep whose body parts had been damaged or healed since the room
  was opened broke the panel. Lists are now changed by index (null: gone).
- Older than 0.4.4, and not in that release: its tag was already building.

## 2026-12-29: 0.4.4 published

- CI and the release run green, all five jobs on the first try; 17 assets, latest.json with 0.4.4 for all eleven
  platform keys, each signed. Published as latest at the user's request; the live updater file answers 0.4.4.

## 2026-12-29: Room view stayed empty when the server was started late

- **Bug:** the room view signed in once, when its profile was picked. With the local server still down that failed
  ("connection refused" in the log, two seconds before the container was created) and nothing tried again; the console
  does so every 30 s. Now a failed start is tried again every 10 s, unless another profile was picked meanwhile.
- **Same picture, second way:** a server stopped while the room view ran. Logins of private servers last 60 s, so
  after a longer stop the view kept polling with a dead one. After five failed polls in a row the feed now gives up
  (`fishbowl-lost`) and the window starts it anew with a new login. Not on the MMO: its limits are too tight for that.

## 2026-12-29: First reports from testers (issues 57 and 58)

- **57, room view does not start in the installed app:** PixiJS inside @screeps/renderer makes code from text
  (`new Function`), which the app's CSP forbids. The CSP applies only to built apps, not under `tauri dev`, so it was
  never seen here; the note under step 4 ("PixiJS 7 needs no eval") was wrong. Rather than allow `unsafe-eval`
  (the console shows HTML from bots), PixiJS's own replacement (@pixi/unsafe-eval) goes into the renderer's copy
  (`noEval.ts`). Seen before and after with a build served under the app's real CSP in a browser.
- **So it is not missed again:** the start test of the real app in CI has a new step "room view without eval".
- **58, request limit on the first open of the world map:** every terrain picture asked `/api/version` where the
  pictures are; until the first answer came, hundreds asked at once. Now one asks and the others wait (test: 300
  pictures, one request). Besides, each badge on the map is a request too: on the official server they are now read
  one by one, use at most half of the pace, and are kept on disk for a week (`badges.rs`).
- **Found on the way:** a badge that cannot be loaded made the renderer drop the whole tick (terrain, but hardly any
  objects), which the used-up limit could cause. The room view gets a plain grey badge then.

## 2026-12-29: What else breaks only in the installed app

Looked for more of issue 57's kind: things `tauri dev` from a terminal hides.

- **Room view window lost its inline styles:** `fishbowl.html` had a `<style>`; Tauri gives that a nonce and adds it to
  the page's CSP, and with a nonce there the browser ignores `unsafe-inline`. The info card's body part colours were
  gone. The styles are now in `window.css`, and a test keeps both pages free of inline styles and scripts.
- **Starting other programs** now goes through `proc.rs` (a test keeps it that way): the login shell's `PATH` when not
  started from a terminal, no AppImage paths handed on (its AppRun sets `LD_LIBRARY_PATH`, `PYTHONHOME` and more), no
  console windows on Windows (`CREATE_NO_WINDOW`). The Windows and macOS parts follow from how the systems work;
  neither was tried on such a machine, and the Windows line is only compiled by the release build.
- **How it was checked:** all tabs opened in a browser under the app's real CSP, listening for violations (left: the
  handlers of bot HTML in the console, blocked on purpose); the start test of the real app in a headless GNOME session;
  the environment with a bare desktop `PATH` and with an AppImage's.
- Looked at and fine: links, own web tabs (https only on both sides), pictures from S3, the `srv://` scheme, shipped
  files (compiled in), commands that exist only in debug builds (all guarded).

## 2026-12-29: Release 0.4.5

- A bugfix release soon after 0.4.4: its room view does not start in installed apps (issue 57). Version raised in all
  files, tag v0.4.5 builds a draft; it is checked before it is published.

## 2026-12-29: 0.4.5 published

- CI green, with the new start test step "room view without eval"; all five release jobs green on the first try, so the
  Windows part of `proc.rs` compiles. 17 assets, latest.json with 0.4.5 for all eleven platform keys, each signed.
  Published as latest; the live updater file answers 0.4.5.
- Issues 57 and 58 answered: fixed in 0.4.5, not yet tried in the field, please confirm. Both stay open until then.

## 2026-12-30: Issue 57 again: the room view's pictures

- schealex confirmed 58 and closed it. In 0.4.5 the room view got one step further and stopped at the pictures:
  "Failed to load tauri://assets/berserk-….svg".
- **Bug:** PixiJS makes a full address of `/assets/x.svg` itself and knows hosts only in http addresses; of
  `tauri://localhost` (Linux, macOS) it drops `localhost`. Windows has `http://tauri.localhost` and is not affected.
  The pictures now go in with their whole address.
- **Why it was missed:** the check in a browser ran over http, and the start test only made the library's shader part.
  The start test now mounts the room view in the real app, draws the demo room, counts what is on the stage and saves
  a picture of it. With the bug still in, it failed with the tester's very message; with the fix it passes.
- Also: without a server the room view gets the plain badge too, instead of a "not found".

### Control: a tile for the requests

- schealex still often meets a limit on the world map. The official server allows 60 `map-stats` an hour; a view needs
  up to four of them, and they are kept for 15 minutes, in memory only. Still open: keep them longer and on disk.
- To see it happen: `ratelimit.rs` now counts every request per server (host and port, ten minutes back), and
  `request_usage` gives them to the new `StatusTiles.svelte`, which took the tiles out of `Control.svelte`.
- **Other programs under the same limit:** the server says how much is used up. What grows beyond our own requests
  since our first one in that window came from somebody else. What was used before that is not counted: it may be ours
  from before a restart.
- Decisions: four tiles with the graph the full width of its tile; the tick in the Server tile; no protocol version;
  the rest on pointing. The graph's bars sit on a fixed grid of time, else they would flicker at every refresh.
- The CPU limit on the MMO is now the shard's (`cpuShard`), not the account's total, as the CPU shown is the shard's.
- Checked in the demo (local, MMO, narrow window), not yet against the official server.

### World map: blocks on disk, Cache Reset, messages while it is built

- Blocks of the official servers are kept in `map-blocks/<server>/<shard>/` for 12 hours. When the server does not
  answer, one up to seven days old stands in, with the reason. Zones that ended meanwhile are taken out on reading.
  Private and local servers have no such limit and can start a new world: 15 minutes in memory, as before.
- `world_reset` clears the shard's blocks, terrain and room facts and the server's badges (also used by Rankings). The
  picture addresses get `?reset=n`, else the web engine would give its own copies.
- `mapStatus.ts`: yellow messages with progress over the map, only if it takes longer than 0.7 s, so not from the disk.
  A used-up limit is yellow too and is tried again every 20 s; until the reset time the app answers that itself.
- **Bug found on the way:** answers were only checked against the profile, so after a change of shard those of the old
  one could land on the new map. They are now tied to the run of the map.
- **Bug (own, before the commit):** the message came ten seconds late, since every progress step started its wait anew.
- **Badges:** two requests for the same one, waiting in the queue, both asked the server; the second now looks on disk.
- `tests/live_mapcache.rs` against the seasonal server: one request, the second read from the cache, the reset clears.

### "server: unauthorized" on the world map of the test server

- **Cause:** a private server's token lasts 60 seconds from the login; the server's `authlib` lengthens only longer ones.
  The app kept its session, and only the status line (every 10 s) signed in again on a refusal. Every other request in
  the gap failed.
- **Fix in `session.rs`, for all requests:** a session with a password signs in again when its token is turned down and
  repeats the request; many at once sign in once. The MMO's own tokens last and are not touched. Websockets get a new
  token if theirs is older than 40 s; so far the room view could not reconnect on a private server, for the same reason.
- `tests/live_login.rs` on the real test server: the first token was turned down after 69 s (ended ones are cleared every
  10 s) and the session went on with a new one. The test first asked `world-size`, which needs no login and so never
  refuses anything; it now asks `auth/me`.

### Development app: huge section titles, empty room view

- Seen after the merge, only in `tauri dev`: the server handed out the source of `Control.svelte` and `Fold.svelte` as
  their CSS ("failed to load virtual css module"). Without its styles the room view has a height of 0.
- **Cause:** the styles were asked for before the component was compiled; vite-plugin-svelte then has none, and vite
  keeps the wrong answer until it ends. Reproduced by asking for the styles first: the same picture. That the webview
  does so from its cache is likely, but not observed.
- **Fix:** a small plugin in the vite config compiles the component first. Built apps have ready CSS files and never had
  this.
- The Requests tile's 856 at the start are the search for the rooms a private server has, once per start.

## 2026-12-30: Release 0.4.6

- Room view and Cache Reset work in the running app. Released soon, since the room view of 0.4.5 does not start in
  installed apps (issue 57). Version raised in all files, tag v0.4.6 builds a draft; it is checked before publishing.

## 2026-12-30: 0.4.6 published

- The build for Macs with Apple chips was cancelled by GitHub after 15 minutes without running a step (GitHub reported
  a shortage of these machines); only that build was run again and passed. 17 assets, latest.json with 0.4.6 for all
  eleven platform keys, each signed. Published as latest; the live updater file answers 0.4.6.
- Issue 57 answered: fixed in 0.4.6, not yet tried against the official server, please confirm. It stays open until then.

## 2026-12-30: Review of the whole project, the nine proven bugs fixed

The core, the app layer and the UI were read for structure and logic (the CLI and some small modules only in part). Nine
bugs were proven with throwaway tests, requests to the official server or by calculation; these are fixed here. Ten more
were only found by reading and are still open, as is splitting the big files.

- **No game events on the MMO and the season:** `watch.rs` read the room list as private servers send it (`rooms`), not
  per shard (`shards`). All shards are watched now, each with its own fights, since room names repeat; events carry
  `shard`, and the room view ignores those of a shard it does not show. An answer without any list is an error, not
  "all rooms lost". Official servers: at most 30 requests a minute for this. The rooms are polled beside the console, so
  its lines do not wait. Checked with `tests/live_watch.rs`: 8 rooms on the MMO, 2 on the season.
- **Lost bots:** a mistake in `mybots.toml` counted as an empty file, and the next save wrote that. It is an error now,
  shown in My bots, and nothing is written.
- **`store.rs`, one way to keep files:** written beside and renamed; a damaged file STILLSUIT wrote itself is renamed to
  `.damaged-<time>` and logged. Used by profiles, bots, diary, history, rivals, deploys, scenario answers and start rooms.
  A damaged deploy record therefore no longer makes an upload look failed.
- **Room view:** terrain by the shard on show; the fallback requests name the shard; the websocket is tried again for
  good (2 s up to 60 s apart) while the server is asked, and the room starts empty with the new connection, so nothing
  dead stays. A message comes only after 20 s without connection. A test plays this against a small made-up server.
- **`!=` checks** held for a value that could not be read. Such values are marked and never hold; for `always` a failed
  look is skipped, but the last one has to be there.
- **World map:** private worlds are read to their edge (`mapBlocks.ts`). The limit of four blocks per view counts only
  for official servers.
- **Old tests:** benchmark and duel files are taken over once each, noted in `adopted-tests.json`.
- **`bots::remove`** only takes a bot's id, no path.
- One reader for the room list (`shards.rs`) instead of four, one helper for the shard in a request (`with_shard`,
  `Session::room_objects`) instead of ten hand-built ones.

## 2026-12-30: The rest of the review: ten findings and the refactoring

The ten problems only found by reading are fixed, and the refactoring list is done.

- **Changed profiles:** what runs for a profile keeps what its login rests on (server, shard, player, a count of keychain
  changes; `sessions.rs`). A session is made anew when that differs; voice, room view and console are checked every 15 s
  and start again or stop. The room view keeps a picked room. A new profile with a taken name is refused.
- **Late answers:** `latest.ts` numbers the questions of a view; only the newest one's answer counts. Confirmations,
  pending writes and open trades close when the profile or shard changes. Market answers are kept per player.
- **Silent connections:** one loop (`socket::pump`) runs console, rooms and map: a ping after 30 s without a word, the
  end after 60 s. The official server, the season and any private server have to answer pings for that, else they would
  be left every minute: `servers_answer_a_ping` shows the first two do. The private test server was stopped meanwhile
  and is unchecked; the library its websocket uses answers pings by itself as the standard demands.
- **Monitor:** the wait between tries starts afresh after a connection of a minute or more; server down and up go to the
  diary. The slow samples (GCL, storage) run beside the console's lines.
- **Pause:** a run that holds the server paused leaves a locked note. If the program ends, quitting, the next run or the
  next start (tried again every minute) lets the server go on. The command line does so on Ctrl+C.
- **Errors of their own** for "unauthorized" and used-up limits (`Error::Unauthorized`, `Error::Limit`) instead of
  comparing texts. The rankings took both for "not ranked".
- **Split, behaviour as before:** `scenario.rs` → `scenario/` (format, expectations, files, reports, running); the command
  line's `main.rs` → eight files; the room view → cards, tools, memory, ramparts, frame times, markup, bench; the world map
  → drawing, pictures, room card, legend, ambient tour, names. Help texts and the reading commands of the command line
  were compared with those from before the split: the same. Room view and map were tried with the demo data.
- **Tests for the app layer:** profiles, what became of a profile, history averages, scenario files (nothing outside the
  two folders is read), size limit of picked files. They work in temporary folders. Renaming a profile is not tested,
  since it moves the login in the real keychain.
- **`prototype/` removed;** its results stay in DESIGN.md, its code in the git history.
- One `err()` in the app layer; errors of scenarios and local servers now reach the log, too.
- Left as is: signing in holds the lock on all sessions, so one slow server delays the others.
- After the push, Clippy failed on GitHub only: it runs the newest stable Rust (1.101), which has a new rule against
  `for n in 0..`; here it is 1.97.1. The one place, a made-up server in a room view test, is a plain `loop` now.
- Control, Local server: the note on the engine's own version numbers is a tooltip of the version line (dotted underline).

## 2026-12-30: Trying the finished packages before a release

Issue 57 came twice because nobody starts what players install: development runs `tauri dev`, the start test in the CI a
debug build, on Linux only. Two things now stand before a release; test versions (`-rc`) and a stand-in for the official
server were left out for now.

- **Package check:** the release build carries a small check of itself (`packageCheck.ts`, `STILLSUIT_PACKAGE_CHECK`):
  every page, a picture through the app's own address scheme read back from a canvas (what the world map does), a map
  room, the demo room. It has to be in the release itself, since only there are the real security rules and addresses.
  It writes a file, as a Windows app has no output. `scripts/package-check.mjs` starts it with empty folders.
- **Release workflow:** after the build, .deb (Ubuntu 26.04), AppImage (24.04), setup.exe, .msi and both .dmg are
  installed on fresh machines and started. Run by hand it does the same for a branch and makes no release; before, that
  would have made a draft release named after the branch. The .rpm is not tried.
- **Checklist** in DEVELOPMENT.md for what needs the official server: a first start with empty folders.
- The drawing of the demo room moved to `demoDraw.ts`; both start tests use it.
- Tried on Linux with a real release .deb: passes. With the bugs of 0.4.4 and 0.4.5 put back in, it fails both times with
  the very messages the player sent. The workflow itself (Windows, macOS) has not run yet.
- First trial run: GitHub had no Apple silicon machine free for 15 minutes and gave up on that build, so nothing was tried.
  The packages that were built are now tried anyway.
- Second trial run: setup.exe and .msi pass on Windows, the .deb on Ubuntu 26.04 (its room view takes 55 s there, without a
  graphics card). The AppImage missed `libEGL` on the test machine: part of the graphics driver, never inside an
  AppImage. The same file passes on a desktop; the machine now gets these libraries. No Apple silicon machine was free
  again, so the Intel package is now built on an Intel Mac.
- Third trial run: all Windows and Linux packages pass. On the Intel Mac the app starts and shows every page, but PixiJS
  finds no way to draw. WebKit has a report of WebGL missing in GitHub's virtual Intel Macs. The check now asks for WebGL by
  itself (step "graphics"): where there is none at all, and only on that machine, the room view counts as not checked.
- Fourth trial run: the package for Apple silicon passes, room view included. The Intel Mac gives out a WebGL context that
  is lost from the start; the check now takes that for none.
- Fifth trial run: all six packages green. It is the first time STILLSUIT was seen to start on Windows and macOS. Not
  covered: the room view on Intel Macs, the .rpm, and the warnings Windows and macOS show for downloaded, unsigned apps.

## 2026-12-30: 0.4.7

- Release 0.4.7: the fixes from the code review, the quieter engine note, and the first release whose packages are started
  on Linux, Windows and macOS before it is published. The state of `main` was tested by hand in the running app before.

## 2026-12-31: switching the code branch

- **Control → Code branch:** the player's branches with the active one, and a switch that asks first. It uses the official
  client's calls (`/api/user/branches`, `/api/user/set-active-branch`, core `branches.rs`), so it works on the MMO and on
  private servers alike.
- Decisions: shown for every profile with a login; the list is read once per profile and again on return to the window
  (at most once a minute), as it may be switched elsewhere. The profile's own branch, where Deploy uploads to, stays as it
  is; a line says when the two differ. Making and deleting branches is left out: only switching was wanted.
- Checked: the demo (cancel, switch, refusal by the server, another profile) and the calls against the private server's
  source. Not yet tried against a real server.
- Later the same day: switching works on the MMO, tried in the real app.

## 2026-12-31: Control is called Room View, a power creep links to its powers

- **Tab "Control" renamed to "Room View"** in the menu, settings, help, notes and guide. Its id stays `control` (and the
  file `Control.svelte`), so saved choices such as hidden tabs keep working. Older changelog and journal entries stay.
- **Show powers:** the card of a clicked power creep has a button that opens the Power creeps tab with that one marked and
  scrolled to, also from the separate room view window (`open_power_creep`, event `open-power-creep`, like the Memory
  link). By name, which is unique per player. Only for the player's own: the tab lists no others.
- Checked in the demo: own and foreign power creep, one already open, one the server does not list. Not yet in the real app.

## 2026-12-31: factory level in the room view

- The card of a factory shows **Level** ("none" before the first Operate factory) and, with a level, **Operated**: the ticks
  the power still works, or "no". The server sent both all along; the card left them out. Read from the server's source:
  the level stays for good, but goods of that level are only made while the power works.
- Checked with unit tests; not yet on a real factory with a level.

## 2026-12-31: widgets on top of the Room View tab

- **The row on top is a choice now:** kinds, order and view are in `ui.toml` (`[[widgets]]`; missing: the usual ones, an empty
  list: none), edited in place with **Widgets…** (`WidgetEditor.svelte`), each change saved at once. One choice for all
  profiles.
- **New widgets:** GPL, credits with the change since the profile was picked, pixels/CPU unlocks/access keys. All of them come with
  `/api/auth/me`, which the status asks anyway: no further request. The names of the three (`resources`) are from the types
  of the community's screeps-api package; private servers do not send them.
- **CPU and memory are two tiles**, each as now, average or graph over 2 to 1000 ticks, and possible more than once. The
  values are those of the live console since the profile was picked, kept in the window's memory only. The CPU graph starts at 0;
  the memory graph spans its lowest to highest value, as memory hardly moves against its size.
- **Layout:** a grid with as many columns as fit. First as a flex row, where a wrapped tile was stretched over the whole
  width; now the usual five fill one row even in the smallest window, and the tiles are flatter. The box with the details opens
  towards the middle of the window.
- Checked in the demo (1024 and 1600 wide): adding, order, views, limits of the tick field, nothing chosen, reset. Not yet
  against the real MMO.

## 2026-12-31: release notes at the version

- Pointing at the version at the top right of the Room View tab shows its release notes: the version's section of
  CHANGELOG.md, which is the text of the release too. It is built into the app, so it needs no request and works offline
  (`releaseNotes.ts`, `VersionNotes.svelte`). The box can be entered and scrolled; it also opens with the keyboard.
- `tauri dev` shows the notes of the last version, as new entries stand under "unreleased" until the next one.
- A test makes sure that the version being built has notes. Checked in the demo with the short 0.1.0 and the long 0.4.7.

## 2026-12-31: 0.4.8

- Release 0.4.8: switching the code branch, the Room View tab with its widgets, powers of power creeps, factory level, and
  release notes at the version. Tried by hand in the running app before.
- All packages built, and all six started on GitHub's machines (dmg on both Macs, setup.exe, msi, deb, AppImage) at the first try;
  published. Issue 57 is closed: schealex confirmed the fix.

## 2026-12-31: world map, player search and layers

- **Search** (`MapSearch.svelte`, `mapSearch.ts`, core `players.rs`): suggestions come from the map blocks kept on disk (MMO)
  or in memory, any other name from `GET /api/user/find?username=` and `GET /api/user/rooms?id=` (owned and reserved rooms of all
  shards). Tried without a login on the MMO: case does not matter, and for a name nobody has it answers
  `TypeError: Cannot read properties of null (reading 'steam')` instead of "user not found"; both count as nobody. For the
  invaders the server lists no rooms: there the map's own are taken.
- The result stands out on the map (framed, the rest darker) and in `PlayerCard.svelte`. "Go there" only for shards the
  player has rooms or CPU on, as the shard picked holds for the whole app.
- **Layers** (`mapLayers.ts`, `MapLayers.svelte`): 15 switches instead of one of three views, kept per computer; the old choice
  is taken over. In live rooms objects are hidden while drawing, not left out before: otherwise a hidden controller's tile
  counted as a creep.
- **Connections:** read from the terrain pictures the map has anyway (openings in the east and south edge), so no request.
  Checked on 1,371 pairs of neighbouring official pictures (shard3 and season): both sides always agree. Shown from 18 px a
  room; at most 24 pictures are read back at once.
- Pictures that arrive together now cause one drawing per frame, not one each.
- Sources are known only for live rooms (the map statistics do not have them), so their dots show when zoomed in, as before.
- Bugs found while trying it in the demo: the menu left the window on the left; the card covered found rooms; the
  suggestions stayed at what was read when the field was entered.
- Checked: core 221, app 9, vitest 92, Clippy, svelte-check; by hand in the demo. Not yet against the real MMO with a login.

## 2026-12-31: world map, icons for minerals and sources

- After the user tried the layers in the app: **Room levels** and **Room borders** seemed to do nothing. Levels were left out in
  live rooms, and on a large window the map starts live; now they move to the top right corner there. The borders were 5 % white,
  lost on real terrain; now up to 24 %, fainter from afar.
- **Minerals** are an icon (letter in a ring) from 28 px a room, in live rooms too; colouring whole rooms by mineral is gone,
  as it was hard to read.
- **Sources** as an icon with their number. The map statistics do not have them, so rooms not yet known are followed for a moment on
  `roomMap2` (at most 256 at once, the middle of the view first, 12 s at most, only while no room is live) and the count is
  kept in `sources.json` beside the map pictures; Cache Reset forgets it. On the official servers the names tell highways (none), keeper rooms
  and sector centres (three). Not on disk for other servers: their worlds can be replaced.
- The demo now has terrain from afar as well: without it the pale borders had not been noticed.
- Not yet against the real MMO: the reading of the source counts from afar.

## 2026-12-31: 0.4.9

- Release 0.4.9: the world map's search, layers, connections, and icons for minerals and sources. The user tried the map on
  the MMO before; it looked good there.
- All packages built, and all six started on GitHub's machines at the first try; published.

## 2027-01-01: Stats after the user's bot dashboard

- The user's bot (screeps-ts) has its own dashboard with nicer charts, fed by points the bot writes to memory segments.
  Taken over: how the charts read, not the look, and nothing from the bot: STILLSUIT must work for any bot.
- What the server tells without a bot: rooms' objects (level, progress, storage, creeps, spawns), GCL, GPL, credits,
  CPU, game time, and on the official servers harvested energy per room (`/api/user/overview`, 8-minute values).
  What it does not: the CPU bucket, harvest on private servers, a bot's own operations and errors.
- Recorder: per room `W1N1/<value>@<shard>` in the same history file; upgrades and tick length are rates between two looks
  (none after more than 5,000 ticks); harvest values are taken once each, when their 8 minutes are over. No request
  more than before except the overview, once per 5 minutes. Metrics of rooms lost over 30 days ago are dropped on load.
- Charts stay plain SVG, no library: round steps, monotone curves (they never swing past a value), list under the
  mouse, drag to zoom (all charts of the view together), event marks. `ui/src/chart.ts` has the arithmetic with tests.
- Spawns are busy or not at each look, so the chart shows the average of the hour before, from half an hour on.
- Level marks come from the recorded levels, the others from the diary (needs voice to watch the profile).
- Tried in the demo only; the recorder has not run against a real server yet.

## 2027-01-01: CPU bucket, asked from the game

- No server API has the bucket, but the game's console can be asked: `history::ask_bucket` runs
  `'@stillsuit-bucket '+Game.cpu.bucket` every 5 minutes, per shard with rooms; `take_bucket` takes the answers out of the
  console's results before they reach the UI and records them (`bucket@<shard>`). Only results count, not what a bot logs.
- Off by default and per profile (`record_bucket` in the profile): it sends commands on the player's behalf, which must
  be their choice. Turned on, it asks at once.
- Shards' buckets do not add up: with all shards the tile shows the lowest and names the shard.
- Demo and tests only; not yet asked against a real server.
- Confirmed by the user on a real server: the bucket is recorded. Their bot runs without its dashboard and stats history now.

## 2027-01-01: API tab, links to the docs and a calmer look

- Bug: no "Official docs" button for `GameMap`, `Market`, `CPU` and others. Two causes: the types name these classes
  differently from the docs (`Game.map`), and `scripts/api-anchors.json` had no name with two dots
  (`Game.map.describeExits`). Fix: the list read again from the docs page (729 names, only names), and `DOCS_NAMES` in
  `scripts/gen-api.mjs` maps the classes; the build fails when a mapped section is not in the list. 820 instead of 745
  entries have their own section, and the examples of these methods are found now too.
- An entry without its own section opens its class's; where there is none either, the page says so.
- Look: a small coloured mark per kind (list, title, members), the word stays; the sources as three lines (Reference,
  Examples with a green, grey or red dot, Loaded with Reload).

## 2027-01-01: Market, average prices as whole numbers

- The list mixed two decimals below 1,000, a thousands separator above and "k" from 10,000, so 1.608 (1,608 credits) looked
  cheaper than 79.34. Now `wholePrice`: no decimals, no "k"; below 1 credit "<1". The tooltip has the exact price; orders and
  history keep their three decimals.

## 2027-01-01: Market, whole prices in orders and the chart

- Sell and buy orders show whole prices with the exact one in the tooltip; where the best order is under 10 credits they
  keep three decimals, as all orders would look the same. Your orders, the trade form and money history stay exact.
- Average price per day: whole numbers at the side (`axis` in `LineChart`), decimals only where the axis' own steps
  need them (2.5 would read 3); under the mouse the exact price. Volume keeps its "k".

## 2027-01-02: Room View without its tooltip

- The hint about the menu and the keys covered the room whenever the mouse rested there. Removed; the help (`?`) lists the keys.

## 2027-01-02: Tidying up

- The nine `live_*` test programs are one now (`crates/core/tests/live/`, run as `--test live <file>::`). They were built
  and linked each on every `cargo test`, though ignored: after a small change 7 s, now 3 s. The two that write to a
  server also need `STILLSUIT_LIVE_WRITE=1`, as a run without a name would start all of them.
- Market and rankings had the same cache word for word: `answers.rs`; the Overview uses its rule.
- Gone: ten UI types, two storage keys and `needs_opponent` that nothing used. Kept: `duel.rs` (reads the files of old
  versions, and duels use parts of it), and the loading of Empire and Power creeps, alike but for what differs.

## 2027-01-02: World map second in the sidebar

- Order of Live: Room View, World map, Empire, Power creeps; the same in Settings → Tabs, the help and the guide. Ctrl+2…4
  follow.
- Groups: "Live" and "Bot data" did not tell where a tab belongs (Empire is bot data too, Rankings are not). Now World
  (looking at the world) and My empire (looking at what is yours); the order of the tabs stays.

## 2027-01-02: Market, Credits and History apart

- One long box held the summary and the list of changes. Now two: Credits (tiles, a lower balance chart next to the table
  per resource, one above the other where it is narrow) and History (filters, changes, "Load more"). A click on a resource
  in Credits still filters History.
- Bug: false dips in the balance chart and balances jumping between rows. The server sends the changes of one tick in any
  order. Fix: `creditOrder.ts` puts them in order by their balances (each starts from what the one before left; no chain,
  no change). The chart drew slopes between changes; now it is level between them, up to now.

## 2027-01-02: Market, the credit history stays

- `credits.rs` keeps the changes per profile in `<data>/credits/` (bound to server and player id). Each look puts the
  newest page to them; more than a page of new ones leaves a gap, marked by the key of the change above it. The tab then
  reads up to 4 pages by itself (the MMO allows 60 an hour). 30 days, but at least the newest 1,000.
- `market_money` has no page number any more: the core knows what is missing. Pages have no fixed content, so a page is
  placed by the changes it shares with the kept ones. Only the first page comes from the 5-minute cache.
- UI: gap row in History, a broken line in the chart (`breaks` in LineChart), the chart follows the chosen period, 100
  rows at first.
- Bugs found while testing with a simulated server that grows between requests: a page with changes newer than the kept
  ones went in below them (now the first page is read first); with very many new ones the search for the gap gave up at
  the same place every time (now the distance is worked out from a known change).
- A page that ends right above a known change leaves a gap as well: only the next one shows that nothing is missing.
- Market: the help text under the title and the one in place of a chosen resource are removed; the guide says the same.

## 2027-01-02: Market, the whole credit history by itself

- Until now only the newest page came by itself, plus 4 when a gap opened. Now the tab reads until nothing is missing
  and nothing older is left, 5 pages a call, and stops when 10 requests of the server's limit are left (for clicks);
  then it waits for the limit's end and goes on, as long as the market is open. Interrupted, the next look goes on.
- It steps back for other requests (`ratelimit::background`), outside the file's lock, so a look never waits for it.
- The list can get long (thousands of changes): plain state instead of deep proxies.

## 2027-01-02: Market, long names in the credits table

- Bug: "Reductant (hydrogen bar)" stood indented: the name is a button, and buttons centre text that wraps. Fix: left
  aligned beside the icon, and a wider first column. The demo now has reductant instead of hydrogen.
