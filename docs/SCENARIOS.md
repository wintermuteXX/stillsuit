# Test scenarios

A scenario sets up a situation on the local private server, uploads your bot, runs a number of ticks, watches
checks and saves a report. Run one, change your code, run it again and compare: did it get better or worse?

In the app this is the Scenarios tab ([user guide](GUIDE.md#scenarios)); on the command line it is
`stillsuit scenario` ([CLI.md](CLI.md)). Scenarios need a profile with a local server that is logged in (a run plays
as its player), and a bot: pick one above the list, one of yours (Bots → My bots: its folder and build command) or a
fetched open-source bot. On the command line `--bot mine:<name>` or `--bot bot:<id>`; without it the bot the profile
suggests for deploy. Players with `code = "@profile"` play that bot too.

## A scenario

```toml
name = "smoke"
ticks = 60

[[check]]
name = "code errors"
errors = true
expect = "== 0"
```

Every option is explained in the comment at the top of
[crates/core/src/scenario.rs](../crates/core/src/scenario.rs). The examples in [scenarios/](../scenarios) ship with
STILLSUIT and are always in the list (read only); one of yours with the same name replaces one. To copy them into
your folder for editing:

```bash
stillsuit scenario init
```

### In the app

The Scenarios tab makes and edits them too:

- **New…**: a name, and what to start from: an empty one with hints, one of the shipped examples, or a copy of
  any scenario in the list. Test code it names (`code = "towers.js"`) is copied along.
- **Edit** opens the scenario with its test code files in tabs. It is checked as you type, with the same parser the
  runner uses (unknown keys, wrong types, room names, `expect`), and the format in short stands beside it. Ctrl+S
  saves, Esc closes.
- The shipped examples (marked *shipped*) open read only; **Copy to edit** makes one of yours. **Duplicate**, **Delete** (its reports stay) and **Open folder** do what they say.

Your scenarios are the files in `scenarios/` of the config folder; settings export/import carries them.

## Running and comparing

```bash
stillsuit scenario run smoke
```

```bash
stillsuit scenario report smoke
```

Change your code, run it again, then compare the last two runs:

```bash
stillsuit scenario compare smoke
```

Benchmarks are related: they run open-source bots against your code on a separate server and keep highscores
(`stillsuit bench`, the Highscores tab).
