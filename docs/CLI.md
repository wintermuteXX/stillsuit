# The `stillsuit` command line

Everything the command line does also works in the desktop app; the command line is handy on a server without a
display, in scripts, and for debugging. Build it from source ([DEVELOPMENT.md](../DEVELOPMENT.md#building-and-running)):

```bash
cargo build --release
```

```bash
target/release/stillsuit doctor
```

`stillsuit --help` and `stillsuit <command> --help` list every option.

## Commands

| Command | What it does |
|---|---|
| `stillsuit doctor [-p NAME] [--json]` | checks Docker, server files, Steam key, port, server, tick rate, login, Steam client; a fix for each problem |
| `stillsuit status [-p NAME]` | protocol, users, tick rate per shard, mods |
| `stillsuit setup` | writes the local server's compose file and config, stores the Steam key in the keychain |
| `stillsuit server up\|down\|ps [-p NAME]` | starts, stops or lists the local server |
| `stillsuit server snapshot [NAME]\|snapshots\|restore NAME\|snapshot-delete NAME [-p NAME]` | copies of the world of a server STILLSUIT runs: take one (default name: date and time; the server may run, it then waits up to 13 s for its next save), list them with the disk they take, put one back (stops and starts the server), delete one |
| `stillsuit profile list\|show\|add\|remove\|default\|login\|logout` | manages profiles; `login` checks the password or token with the server and stores it in the keychain |
| `stillsuit console [EXPR] [-p NAME]` | follows the live console, or runs one expression and prints the result |
| `stillsuit watch [-p NAME] [--silent]` | follows console, bot events and room events live and speaks what the rules select |
| `stillsuit voice test [TEXT] [--wav FILE]` | speaks a test sentence with the profile's voice settings |
| `stillsuit rules init\|check [-p NAME]` | copies the default voice rules for editing, or checks them ([VOICE.md](VOICE.md)) |
| `stillsuit scenario list\|init\|run\|report\|compare` | test scenarios: run one (`--restore` / `--keep-world`: put the world back afterwards or not; `--opponent mine:<name>\|bot:<id>`: bot B of a duel; `--speedrun-mod <npm name>`: another speedrun mod; `--goal 2..8`: a speedrun to this room level; `--set NAME=VALUE`: an answer to what the scenario asks, else asked in the terminal; Ctrl+C ends a run and keeps what it reached), see its report, compare the last two runs. Benchmarks and duels are scenarios on the benchmark server, e.g. `scenario run speedrun --goal 4 --bot bot:tooangel` ([SCENARIOS.md](SCENARIOS.md)) |
| `stillsuit results [--bot mine:<name>\|bot:<id>] [--test NAME]` | results of scenarios, benchmarks and duels: the bots and tests with results and the ranking over all duels; one bot over its newest versions; one test's board and history, for a speedrun also the ticks to each room level |
| `stillsuit room ROOM [-p NAME] [--dump]` | follows one room over the websocket and prints the changes (`--dump`: every frame as JSON), for debugging |
| `stillsuit bots list\|get\|remove` | open-source bots: the catalogue, fetch one (Git bots are built in a container) |
| `stillsuit bots add <folder\|url>` / `forget <id>` | add a bot from a folder, npm page, GitHub repository or `.tar.gz`; remove it again |
| `stillsuit mybot list\|add\|remove` | your own bots: a name, the folder with the built code, `--build "npm run build"` |
| `stillsuit deploy [-p NAME] [--bot mine:<name>\|bot:<id>] [--yes]` | uploads a bot to the profile's branch (asks first; default: the bot the profile suggests) |
| `stillsuit deploy --history\|--back N [-p NAME] [--yes]` | what went up to the profile, newest first; or uploads number N of that list again |
| `stillsuit bench up\|down` | starts or stops the benchmark server (benchmarks and duels start it themselves) |
| `stillsuit settings export [FILE]` | writes the settings into one file, for another computer (no logins in it) |
| `stillsuit settings import FILE [--yes]` | shows what importing the file would change; with `--yes` imports it, keeping a copy of replaced files |
| `stillsuit api PATH [--post JSON]` | signed-in API request, for debugging |

## Profiles

A profile is one server and how to log in there: the local test server, another private server, or the official
MMO. The app and the command line share them. Profiles live in `~/.config/stillsuit/profiles.toml` (no secrets:
passwords and tokens go into the system keychain); without that file there is one profile, `local` on
`http://127.0.0.1:21025`.

To use an existing server setup instead of the managed one:

```bash
stillsuit profile add mine --kind local --url http://127.0.0.1:21025 --compose-file ~/screeps/docker-compose.yml --auth password --username me
stillsuit mybot add mybot ~/screeps-bot/dist --build "npm run build"
```

```bash
stillsuit profile login mine
```

`-p NAME` picks the profile for one command; `stillsuit profile default NAME` sets the one used without it.
