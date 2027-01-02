# Developing STILLSUIT

How STILLSUIT is built, run from source, tested and released. How to report problems and what a pull request
needs is in [CONTRIBUTING.md](CONTRIBUTING.md); why things are the way they are is in [DESIGN.md](DESIGN.md), and
what was done when in [JOURNAL.md](JOURNAL.md).

- [The layout](#the-layout)
- [Building and running](#building-and-running)
- [Working on the UI without Tauri](#working-on-the-ui-without-tauri)
- [Tests](#tests)
- [Live tests against real servers](#live-tests-against-real-servers)
- [Third-party licences](#third-party-licences)
- [The user guide's pictures](#the-user-guides-pictures)
- [Releases (maintainers)](#releases-maintainers)

## The layout

| Folder | What is there |
|---|---|
| `crates/core` | Everything that is not UI: server API, profiles, sessions, the request brake, market and trading, memory, room actions, the world map, rankings, scenarios, benchmarks, voice rules. Most tests live here. |
| `crates/cli` | The `stillsuit` command line ([docs/CLI.md](docs/CLI.md)), a thin layer over the core. |
| `src-tauri` | The desktop app: Tauri commands the UI calls, the console socket, the fishbowl (room view autopilot), history recording, the tray, updates. |
| `ui/src` | The Svelte 5 UI; `ui/src/fishbowl` is the room view (`@screeps/renderer`). `mock.ts` is canned data for working without Tauri. |
| `scripts` | `gen-api.mjs` (the API tab's reference, made before each build), `gen-licenses.mjs` (third-party licences), `release-notes.mjs` (release text from the changelog), `app-smoke.sh` (start test of the real app), `package-check.mjs` (start test of a finished package), `guide-shots/run.sh` (the README's and the user guide's pictures). |
| `docs` | The user guide, the CLI reference, voice rules, scenarios, and the guide's pictures. |
| `scenarios`, `benchmarks`, `bots`, `links`, `rules`, `templates` | Data the app ships: scenario and benchmark definitions, the bot catalogue, checked links, the default voice rules. |

## Building and running

You need Rust (stable), Node 24 or newer (CI uses 26) and the Tauri system libraries (Ubuntu: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
`librsvg2-dev`, `libayatana-appindicator3-dev`, `libssl-dev`).

```bash
npm install --ignore-scripts
```

```bash
npx tauri dev
```

`tauri dev` rebuilds the app when Rust code changes and reloads the UI when Svelte code changes. Building takes a
lot of memory; on a small machine limit the jobs, e.g. `CARGO_BUILD_JOBS=4`.

The command line alone:

```bash
cargo build --release
```

```bash
target/release/stillsuit doctor
```

## Working on the UI without Tauri

```bash
npm run dev
```

Then open `http://localhost:1430/?mock`: the UI with canned data, no server and no Tauri. This is the quickest way
to work on a view; add what the view needs to `ui/src/mock.ts`. `?mock&wizard` shows the setup wizard. The room view
needs WebGL; in the mock it shows a small demo room.

## Tests

CI runs these; please run them before a pull request:

```bash
cargo clippy --all-targets -- -D warnings
```

```bash
cargo test
```

```bash
npm run check
```

```bash
npm test
```

- `cargo test`: core, CLI and app (Rust logic, with the servers' answers as test data).
- `npm run check`: types and Svelte checks of the UI.
- `npm test`: the UI's logic (Vitest, `ui/src/**/*.test.ts`).
- A change to the app's start (Tauri setup, capabilities, CSP) is worth one run of the start test, which CI runs
  under a virtual display: `VITE_SELFTEST=1 npx vite build`, then
  `cargo build -p stillsuit-app --features tauri/custom-protocol`, then
  `scripts/app-smoke.sh target/debug/stillsuit-app` (needs a display).

## Live tests against real servers

Some tests talk to a real server and are ignored by default. Each names in its first lines what it needs and how to
run it. Those in `crates/core/tests/live/` are one program (`--test live`); name the one to run:

| Test | Against | What it does |
|---|---|---|
| `crates/core/tests/live/memory.rs` | a private server (refuses the MMO) | writes, reads and deletes Memory and segments of a test player |
| `crates/core/tests/live/actions.rs` | a private server (refuses the MMO) | plays a whole life with a throwaway player: first spawn, flags, sites, a creep, safe mode, destroy, unclaim, respawn |
| `crates/core/tests/live/official.rs` | the MMO, read only | power creeps and the Overview stats; prints counts only |
| `crates/core/tests/live/worldmap.rs` | the MMO, read only | the map's answer (one of 60 map requests an hour) and one room's objects; prints keys and counts only |
| `servers_answer_a_ping` in `crates/core/src/socket.rs` | any servers | asks their websockets for a sign of life, without a login |

For example:

```bash
STILLSUIT_LIVE_WRITE=1 STILLSUIT_LIVE_PROFILE=<private profile> cargo test -p stillsuit-core --test live actions:: -- --ignored --nocapture
```

The tests that write need `STILLSUIT_LIVE_WRITE=1`.

Never write to the MMO from a test: market trades, room actions and memory writes act on a real account.

## Third-party licences

When you add or update a dependency that ships with the app (Rust crates of the app and CLI, npm `dependencies`),
run `npm run licenses` and commit `ui/public/THIRD_PARTY_LICENSES.txt`; CI checks it is current.

## The user guide's pictures

The pictures in [docs/images](docs/images) come from the mock UI. Start it on port 1431
(`npm run dev -- --port 1431`), then run `scripts/guide-shots/run.sh` from the repository root. It needs Python
with GTK 3 and WebKit2GTK 4.1 (the app's own system libraries), and draws offscreen: nothing shows on the screen.
The README's room view is the demo room with its factory selected (`room.js` clicks its tile).

## Releases (maintainers)

1. Once: add the repository secrets `TAURI_SIGNING_PRIVATE_KEY` (the content of the signing key; set it with
   `gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/stillsuit.key`, never print the file) and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (empty).
2. Set the version in `Cargo.toml` (workspace), `crates/cli/Cargo.toml` (its core dependency), `package.json` and
   `src-tauri/tauri.conf.json`. Give its section in [CHANGELOG.md](CHANGELOG.md) the date: the section becomes the
   release text and the update notice, and a tag without one stops the release. Check it with
   `node scripts/release-notes.mjs`. Commit, tag and push:

```bash
git tag v0.4.0 && git push origin main v0.4.0
```

3. The Release workflow builds the installers for Linux, Windows and macOS into a draft release. Then it installs each
   on a fresh machine and starts it once (jobs `try …`): every page, pictures through the app's own address scheme, a
   room of the world map, a whole demo room. All of them have to be green; the picture of the room is kept with each.
   GitHub's Intel Macs cannot draw: the room view is not checked there, nor is the .rpm tried at all. At times GitHub has
   no Mac free and gives a job up after 15 minutes ("not acquired by Runner"): use "Re-run failed jobs".
4. Go through the checklist below with the draft's package.
5. Publish the draft; installed apps then see the update.

The packages of a branch can be tried without a release: Actions → Release → Run workflow. On your own machine:
`node scripts/package-check.mjs <path to the installed program>` (needs a display; a running STILLSUIT is left alone).

### Checklist before publishing

The automatic checks have no server and no login. These few minutes cover what they cannot see: a first start against
the official server, with nothing kept from before. Every bug found by a player in 0.4.4 and 0.4.5 would have shown here.

Quit STILLSUIT (tray → Quit; also `tauri dev`), load the draft's AppImage and start it with empty folders:

```bash
gh release download v0.4.0 --pattern '*.AppImage' --dir /tmp/stillsuit-try && chmod +x /tmp/stillsuit-try/*.AppImage
```

```bash
STILLSUIT_CONFIG_DIR=/tmp/stillsuit-try/config STILLSUIT_DATA_DIR=/tmp/stillsuit-try/data /tmp/stillsuit-try/*.AppImage
```

Logins are kept in the system's keychain by profile name, also with empty folders: call the new profile `release-test`,
never like one of your own.

- [ ] The setup wizard comes up; a profile `release-test` for the official server can be made and signed in.
- [ ] Settings → About shows the new version.
- [ ] Room View: the room view draws a room with terrain, buildings, creeps and badges, and moves on with the ticks.
- [ ] Room View: the console is live; `Game.time` gives an answer.
- [ ] World map, first opening: terrain, owners and badges fill in, without a message about the server's limit.
- [ ] World map: zoom in until creeps show, open a room, come back.
- [ ] The "Requests" tile stays clearly under the limit while doing this.
- [ ] Each other page once; switch to another shard once.
- [ ] Settings → Diagnostics: no errors in the log.
- [ ] Delete the profile `release-test` (this also removes its login), quit, delete `/tmp/stillsuit-try`.
- [ ] After publishing: the installed app of the version before offers the update, and starts after it.
