# Fishbowl prototype (step 0)

`@screeps/renderer` in a Tauri window. It scans the local private server for the most active rooms and
cycles through them every 8 seconds. Results: [DESIGN.md](../DESIGN.md#prototype-results-2026-11-29).

Needs Rust, Node and the Tauri system libraries (on Ubuntu: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
`librsvg2-dev`, `libayatana-appindicator3-dev`), plus a private server on `127.0.0.1:21025` (for example
`npm run server:up` in the bot project).

```bash
npm install --ignore-scripts
```

```bash
npx tauri dev
```

- `STILLSUIT_HOST`: server URL (default `http://127.0.0.1:21025`).
- `STILLSUIT_BENCH=1`: measure, save snapshots of the top rooms to `$STILLSUIT_OUT` (default `out/`), print
  results as `[stillsuit] {...}` lines, then quit.

Buttons: ◀ ▶ switch rooms, "lock" stays in the current room.
