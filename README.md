# STILLSUIT

**S**creeps **T**elemetry, **I**nsights, **L**ogs, **L**auncher, **S**pectator, **U**nattended **I**ntegration **T**esting.

A standalone desktop tool for Screeps players: set up and run a private server, connect to servers and
deploy code, watch the game in a fishbowl view, hear important events, and run test scenarios.

Early stage. What exists:

- the `stillsuit` command line tool ([crates/cli](crates/cli)) on the core library ([crates/core](crates/core)):
  profiles, `doctor`, server status, local server setup and up/down;
- the fishbowl prototype ([prototype/](prototype/README.md)).

See [DESIGN.md](DESIGN.md) for the plan and [JOURNAL.md](JOURNAL.md) for how it got here.

## Command line

```bash
cargo build --release
```

```bash
target/release/stillsuit doctor
```

| Command | What it does |
|---|---|
| `stillsuit doctor [-p NAME] [--json]` | checks Docker, server files, Steam key, port, server, tick rate, login, Steam client, MCP; a fix for each problem |
| `stillsuit status [-p NAME]` | protocol, users, tick rate per shard, mods |
| `stillsuit setup` | writes the local server's compose file and config, stores the Steam key in the keychain |
| `stillsuit server up\|down\|ps [-p NAME]` | starts, stops or lists the local server |
| `stillsuit profile list\|show\|add\|remove\|default\|login\|logout` | manages profiles; `login` checks the password or token with the server and stores it in the keychain |

Profiles live in `~/.config/stillsuit/profiles.toml` (no secrets); without that file there is one profile,
`local` on `http://127.0.0.1:21025`. To use an existing server setup instead of the managed one:

```bash
stillsuit profile add mine --kind local --url http://127.0.0.1:21025 --compose-file ~/screeps/docker-compose.yml
```
