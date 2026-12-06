# STILLSUIT

**S**creeps **T**elemetry, **I**nsights, **L**ogs, **L**auncher, **S**pectator, **U**nattended **I**ntegration **T**esting.

A standalone desktop tool for Screeps players: set up and run a private server, connect to servers, watch the
game in a room view with a fishbowl autopilot, hear important events, and run test scenarios and benchmarks.

Early stage. What exists:

- the desktop app ([src-tauri/](src-tauri), UI in [ui/](ui)): tray, control window with status tiles, live
  console, server start/stop, doctor, voice output, test scenarios, open-source bots and benchmarks with
  highscores, a room view whose autopilot (the fishbowl) picks the liveliest room by itself, community links,
  and an offline API reference;
- the `stillsuit` command line tool ([crates/cli](crates/cli)) on the core library ([crates/core](crates/core));
- the fishbowl prototype ([prototype/](prototype/README.md)).

See [DESIGN.md](DESIGN.md) for the plan and [JOURNAL.md](JOURNAL.md) for how it got here.

## Install

**New here? The [user guide](docs/GUIDE.md) explains installing, the first start and every tab, with pictures.**

Installers for Linux, Windows and macOS come from [GitHub Releases](https://github.com/wintermuteXX/stillsuit/releases).
The app updates itself from there (it asks first). The installers are not code-signed yet, so Windows and macOS
ask before the first start.

## Desktop app (from source)

Needs Rust, Node and the Tauri system libraries (Ubuntu: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
`librsvg2-dev`, `libayatana-appindicator3-dev`).

```bash
npm install --ignore-scripts
```

```bash
npx tauri dev
```

On the first start a setup wizard asks what to connect (local test server, another private server, or the
MMO), checks the login and optionally the code folder (for scenarios and benchmarks); everything can be changed later in the
Settings tab (Profiles). Closing the window keeps STILLSUIT in the tray; quit from the tray menu. The room view opens from the tray, the Control tab or Settings → Rooms: arrow keys or the edge buttons move to the
neighbour rooms, `G` types a room name, `M` shows a map, `B` bookmarks, `A` switches the autopilot (the fishbowl,
which picks rooms by itself; set it up in Settings → Rooms), `L` locks the room, `F` fullscreen, `D` frame rate, `+` / `-` / `0` zoom (or the mouse wheel; drag to move); each
key also has a button in the view's menu. For UI work without Tauri, run
`npm run dev` and open `http://localhost:1430/?mock` (canned data).

Tests: `cargo test` (core, CLI, app), `npm test` (the UI's logic, with Vitest), and a start test of the real app,
`scripts/app-smoke.sh`, which CI runs under a virtual display (build the UI with `VITE_SELFTEST=1 npx vite build`
and the app with `cargo build -p stillsuit-app --features tauri/custom-protocol` first).

## Command line

```bash
cargo build --release
```

```bash
target/release/stillsuit doctor
```

| Command | What it does |
|---|---|
| `stillsuit doctor [-p NAME] [--json]` | checks Docker, server files, Steam key, port, server, tick rate, login, Steam client; a fix for each problem |
| `stillsuit status [-p NAME]` | protocol, users, tick rate per shard, mods |
| `stillsuit setup` | writes the local server's compose file and config, stores the Steam key in the keychain |
| `stillsuit server up\|down\|ps [-p NAME]` | starts, stops or lists the local server |
| `stillsuit profile list\|show\|add\|remove\|default\|login\|logout` | manages profiles; `login` checks the password or token with the server and stores it in the keychain |
| `stillsuit console [EXPR] [-p NAME]` | follows the live console, or runs one expression and prints the result |
| `stillsuit watch [-p NAME] [--silent]` | follows console, bot events and room events live and speaks what the rules select |
| `stillsuit voice test [TEXT] [--wav FILE]` | speaks a test sentence with the profile's voice settings |
| `stillsuit rules init\|check [-p NAME]` | copies the default voice rules for editing, or checks them |
| `stillsuit scenario list\|init\|run\|report\|compare` | test scenarios on a local server: run one, see its report, compare the last two runs |
| `stillsuit room ROOM [-p NAME] [--dump]` | follows one room over the websocket and prints the changes (`--dump`: every frame as JSON), for debugging |
| `stillsuit bots list\|get\|remove` | open-source bots: the catalogue, fetch one (Git bots are built in a container) |
| `stillsuit bots add <folder\|url>` / `forget <id>` | add a bot from a folder, npm page, GitHub repository or `.tar.gz`; remove it again |
| `stillsuit bench list\|run\|scores\|up\|down` | benchmarks on a separate server: e.g. `bench run rcl4 tooangel @profile:local` |
| `stillsuit api PATH [--post JSON]` | signed-in API request, for debugging |

Profiles live in `~/.config/stillsuit/profiles.toml` (no secrets); without that file there is one profile,
`local` on `http://127.0.0.1:21025`. To use an existing server setup instead of the managed one:

```bash
stillsuit profile add mine --kind local --url http://127.0.0.1:21025 --compose-file ~/screeps/docker-compose.yml --auth password --username me --code-dir ~/screeps-bot/dist --build-command "npm run build"
```

```bash
stillsuit profile login mine
```

## Voice rules

Voice rules say which events are spoken: game events (attack, nuke, rcl, room-lost, room-gained), server
down/up, console errors, regex matches on console lines, and events a bot sends itself:

```js
console.log('@stillsuit ' + JSON.stringify({ type: 'say', text: 'Claimed a new room' }));
console.log('@stillsuit ' + JSON.stringify({ type: 'focus', room: 'W7N7', weight: 250 })); // pulls the autopilot there
console.log('@stillsuit ' + JSON.stringify({ type: 'rooms', remote: ['W1N2'], operations: ['W5N5'] })); // rooms it works in
```

`stillsuit rules init` writes an editable copy of [rules/default.toml](rules/default.toml) with all options
explained.

## Scenarios

A scenario sets up a situation on the local server, uploads your code, watches checks and saves a report:

```toml
name = "smoke"
ticks = 60

[[check]]
name = "code errors"
errors = true
expect = "== 0"
```

See the comment at the top of [crates/core/src/scenario.rs](crates/core/src/scenario.rs) for every option,
and [scenarios/](scenarios) for examples (`stillsuit scenario init` copies them into the config folder).
Run one, change your code, run it again, then:

```bash
stillsuit scenario compare smoke
```

## Releases (maintainers)

1. Once: add the repository secrets `TAURI_SIGNING_PRIVATE_KEY` (content of `~/.tauri/stillsuit.key`; set it with
   `gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/stillsuit.key`, never print the file) and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (empty).
2. Set the new version in `src-tauri/tauri.conf.json` and give its section in [CHANGELOG.md](CHANGELOG.md) the
   date (the section becomes the release text and the update notice; a tag without one stops the release). Check it
   with `node scripts/release-notes.mjs`. Commit, tag and push:

```bash
git tag v0.1.0 && git push origin main v0.1.0
```

3. The Release workflow builds everything into a draft release. Publish it; installed apps then see the update.

## Contributing

Bug reports and ideas are welcome as issues; building, testing and the ground rules are in
[CONTRIBUTING.md](CONTRIBUTING.md). Security problems please privately, see [SECURITY.md](SECURITY.md).

## Licence

STILLSUIT is under the [MIT licence](LICENSE). It ships libraries of other people, each under its own licence; their
texts are in [ui/public/THIRD_PARTY_LICENSES.txt](ui/public/THIRD_PARTY_LICENSES.txt) (generated by
`npm run licenses`) and in the app under Settings → About. Open-source bots, resource icons and API examples are not
shipped: STILLSUIT fetches them from their sources when you ask.

STILLSUIT is not an official Screeps product and is not affiliated with or endorsed by the makers of Screeps.
Screeps is a trademark of its owners.

