# Contributing to STILLSUIT

Thanks for helping. Bug reports and ideas go into [issues](https://github.com/wintermuteXX/stillsuit/issues) (there
are templates); security problems go privately, see [SECURITY.md](SECURITY.md).

## The layout

| Folder | What is there |
|---|---|
| `crates/core` | Everything that is not UI: server API, profiles, sessions, the request brake, market, memory, rankings, scenarios, benchmarks, voice rules. Most tests live here. |
| `crates/cli` | The `stillsuit` command line, a thin layer over the core. |
| `src-tauri` | The desktop app: Tauri commands the UI calls, the console socket, the fishbowl, history recording, the tray. |
| `ui/src` | The Svelte 5 UI. `mock.ts` is canned data for working without Tauri. |
| `scripts` | `gen-api.mjs` (the API tab's reference, made before each build), `gen-licenses.mjs` (third-party licences), `app-smoke.sh` (start test of the real app), `guide-shots/run.sh` (the user guide's pictures from the demo data). |
| `docs` | The user guide and its pictures. |
| `scenarios`, `benchmarks`, `bots`, `links`, `rules`, `templates` | Data the app ships: scenario and benchmark definitions, the bot catalogue, checked links, voice rules. |
| `DESIGN.md`, `JOURNAL.md` | Why things are the way they are, and what was done when. |

## Building

You need Rust (stable), Node 22 and the Tauri system libraries (Ubuntu: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
`librsvg2-dev`, `libayatana-appindicator3-dev`, `libssl-dev`).

```bash
npm install --ignore-scripts
```

```bash
npx tauri dev
```

The UI alone, with canned data and no server: `npm run dev`, then open `http://localhost:1430/?mock`. This is the
quickest way to work on a view; add what the view needs to `ui/src/mock.ts`.

Building the app takes a lot of memory; on a small machine limit the jobs, e.g. `CARGO_BUILD_JOBS=4`.

## Before a pull request

CI runs these; please run them first:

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

- When you add or update a dependency that ships with the app (Rust crates of the app and CLI, npm
  `dependencies`), run `npm run licenses` and commit `ui/public/THIRD_PARTY_LICENSES.txt`; CI checks it is current.
- A change to the app's start (Tauri setup, capabilities, CSP) is worth one run of the start test:
  `VITE_SELFTEST=1 npx vite build`, `cargo build -p stillsuit-app --features tauri/custom-protocol`, then
  `scripts/app-smoke.sh target/debug/stillsuit-app` (needs a display).

## Some ground rules

- **No secrets, no personal data.** Tokens, passwords and the Steam key belong in the system keychain, never in
  files, logs, URLs or tests. Test data uses made-up names, not real players or rooms.
- **Be kind to the official server.** Every request to the MMO goes through the shared request brake
  (`crates/core/src/ratelimit.rs`); keep answers cached where the server limits an endpoint (market, rankings).
- **Bot code is the player's.** STILLSUIT shows, records and tests; it does not trade or play.
- Plain English in the UI and docs; short sentences.
- New behaviour gets a test where it can: Rust logic in `crates/core`, UI logic in `ui/src/**/*.test.ts`.
- One topic per pull request; say in the description how you checked it. A change players notice gets a line in
  the unreleased section of [CHANGELOG.md](CHANGELOG.md).

By contributing you agree that your work is published under the project's [MIT licence](LICENSE).
