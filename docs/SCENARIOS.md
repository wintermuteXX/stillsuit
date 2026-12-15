# Test scenarios

A scenario sets up a situation on the local private server, uploads your bot, runs a number of ticks, watches
checks and saves a report. Run one, change your code, run it again and compare: did it get better or worse?

In the app this is Tests → Scenarios ([user guide](GUIDE.md#tests)); on the command line it is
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

### The shipped examples

- **smoke:** deploy and run 60 ticks without code errors.
- **fresh-start:** your bot as a new player in a free room: how far it gets from RCL 1.
- **tower-target:** a target player with RCL 5 and two towers; are the towers gone after your attack?
- **raid-drain:** the same kind of target, for a drain raid: first the towers' energy (`sum = "store.energy"`),
  then the towers, then the spawn. Change the room to one next to yours and tell your bot to raid it.
- **keeper-gap:** on a world where your bot works a source keeper room: at tick 20 a `cli` step removes your
  creeps with ATTACK or RANGED_ATTACK parts there (`$me` is your player's id). No creep of yours may die there
  (`always = true`: at no sample a tombstone of yours), your creeps work the room again and the sources are
  mined. Change the room (in the checks and in the step) to yours.

Copy one (New… → from an example) to change rooms or numbers.

### In the app

Tests → Scenarios makes and edits them too:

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

A run changes the world: players, rooms, what your bot built. For runs that should start from the same world each
time, `restore = true` in the scenario (or `--restore` for one run, `--keep-world` against it) takes a snapshot of
the server's world before the run and puts it back afterwards; the server stops and starts again for that, about a
minute. The snapshot is `before-<scenario>` in Settings → Servers → Snapshots (one per scenario, replaced by the
next run). Only for STILLSUIT's own servers, not for servers taken over with their own compose file. In the app:
**World after a run** above the list.

```bash
stillsuit scenario report smoke
```

Change your code, run it again, then compare the last two runs:

```bash
stillsuit scenario compare smoke
```

A result belongs to the bot that played it: each report keeps the bot and its version (the git commit of yours,
the version of a catalogue bot). `--bot mine:<name>` or `--bot bot:<id>` on `report` and `compare` takes only that
bot's runs, so `compare --bot mine:mybot` puts two versions of your bot side by side. In the app the list shows the
last result of the bot picked above it ("PASS · mybot c09a182"); scenarios where no bot plays show their last run.

Benchmarks are related: they run open-source bots against your code on a separate server and keep highscores
(`stillsuit bench`, Tests → Benchmarks). Tests → Results (`stillsuit results`) shows both together: by bot over
its versions, or by test as a board with its history.
