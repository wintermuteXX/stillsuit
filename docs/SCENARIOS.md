# Test scenarios

A scenario sets up a situation on the local private server, uploads your bot, runs a number of ticks, watches
checks and saves a report. Run one, change your code, run it again and compare: did it get better or worse?

In the app this is the tab Scenario, and Speedrun and Duel for those on the benchmark server
([user guide](GUIDE.md#speedrun-scenario-and-duel)); on the command line it is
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
  then the towers, then the spawn. The target goes into the nearest free room; how your bot is told to raid is asked
  at Run (left empty, your bot has to come by itself).
- **keeper-gap:** on a world where your bot works a source keeper room (found when it runs): at tick 20 a `cli` step removes your
  creeps with ATTACK or RANGED_ATTACK parts there (`$me` is your player's id). No creep of yours may die there
  (`always = true`: at no sample a tombstone of yours), your creeps are in the room at the end and its sources are
  mined again.

Copy one (New… → from an example) to change rooms or numbers.

### Rooms and values filled in at Run

A room can be named by what it is for you, in players, checks and steps. The run finds it before anything changes:

| | |
|---|---|
| `$my_room` | your room with the highest level |
| `$free_room_near_me` | the nearest room, by walking, with a controller nobody has, no source keepers and nothing of a player's; within 6 rooms of yours (without a room of your own: any free one) |
| `$my_keeper_room` | the source keeper room within 3 rooms of yours where most of your creeps are |

What only you know is asked at Run:

```toml
[[ask]]
name = "raid"
question = "Console command that tells your bot to raid"
default = ""       # optional
optional = true    # may stay empty: a step with nothing left in it is skipped

[[step]]
at = 5
console = '$raid'
```

`$raid` then stands for the answer in steps, rooms and `expect`. An answer can name rooms itself:
`Memory.raid = "$free_room_near_me"`. In the app **Run…** shows the questions, on the command line they are asked in the
terminal, or given with `--set raid='…'`. The answers are remembered for the next run of the scenario; the report says
which rooms and values were used. On the bench there is nothing to fill in: its rooms are `@room1`…

### In the app

The Scenario tab makes and edits them too (Speedrun and Duel: **View**, **Edit** and **Duplicate** beside the test):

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
minute. Taking it can wait up to 13 seconds: a running server writes its world only every 10 seconds. The snapshot is `before-<scenario>` in Settings → Servers → Snapshots (one per scenario, replaced by the
next run). Only for STILLSUIT's own servers, not for servers taken over with their own compose file. In the app:
**World after a run** above the list.

```bash
stillsuit scenario report smoke
```

Change your code, run it again, then compare the last two runs:

```bash
stillsuit scenario compare smoke
```

A result belongs to the bot that played it: each report keeps the bot and its version (of yours the one in its
`package.json` and the git commit, `0.2.0 (abc1234)`; without one, the commit; of a catalogue bot its version). `--bot mine:<name>` or `--bot bot:<id>` on `report` and `compare` takes only that
bot's runs, so `compare --bot mine:mybot` puts two versions of your bot side by side. In the app the list shows the
last result of the bot picked above it ("PASS · mybot c09a182"); scenarios where no bot plays show their last run.

**Highscores** in each of the three tabs shows the results: by test as a board with its history, or by bot over its
versions; for speedruns the best tick of every room level; for duels first the ranking (below). `stillsuit results`
prints them.

## Benchmarks and duels

Benchmarks and duels are scenarios too, with `place = "bench"`: they run on a separate benchmark server (the server
"bench" in Settings → Servers, made when the first one needs it; `stillsuit bench up|down` starts and stops it), not in
your profile's world, so they need no local profile and no login.

```toml
name = "my-rcl4"
place = "bench"        # the benchmark server
rooms = { count = 1 }  # free start rooms: @room1, @room2, … (count 1–4; distance 1–5 rooms between them)
runs = 3               # 1–10; the value is the median of the passed runs
ticks = 40000

[[player]]
name = "Bot"
room = "@room1"
code = "@profile"      # the bot picked for the run

[[check]]
name = "RCL"
room = "@room1"
rcl = true
expect = ">= 4"
stop = true
```

- **Rooms:** `@room1`, `@room2`, … stand for start rooms the benchmark server picks once per scenario (free, with a
  controller and two sources; `distance` rooms apart) and keeps, so every bot plays on the same map. Before each run
  they are reset.
- **Runs and value:** a bench scenario runs `runs` times. Each run has a value: the ticks until a `stop` check held,
  or with `score = "<check name>"` that check's value. The scenario's value is the median of the passed runs (it
  passes when more than half of them did); `better = "lower"` (default) or `"higher"` says which way is better, for
  the board under Highscores.
- **Duels:** `duel = true` and two players, `code = "@profile"` (bot A, the one picked for the run) and
  `code = "@opponent"` (bot B: `--opponent` on the command line). A bot is out when it has no
  spawn left; when the ticks run out, the higher GCL wins. The sides swap rooms every other run, so a better room
  does not decide it; the result is the score, e.g. 1–1.
- **Ranking:** Duel → Highscores ranks the bots over all duels, whatever their rules, with an Elo rating as in chess:
  all start at 1500, and every run moves up to 32 points from the loser to the winner, more when the winner was the
  weaker one; a draw moves some from the stronger to the weaker. A bot keeps its rating over its versions. Runs with an
  error or stopped by you do not count, nor a bot against itself.
- **Server mods:** `mods = ["@admon-dev/screepsmod-speedrun"]` names the mods a bench scenario plays with, besides
  screepsmod-auth and screepsmod-admin-utils, which are always there. The benchmark server gets exactly these before the
  run; when that changes them, it installs them and restarts (minutes). Without `mods` it stays as it is. The shipped
  ones all use the speedrun mod: no invaders, no strongholds, no NPC bots. Each report keeps the mods it ran with.
  Another speedrun mod can take the place of the named one for a run: **Mod** in Speedrun, `--speedrun-mod` on
  the command line.
  Scenarios in the world play with the mods of your server; Settings → Servers shows them.
- **Players:** a `[[player]]` with `code` starts as a person would: an account on the server (screepsmod-auth), the
  code uploaded, the first spawn placed. Nothing else plays for it. `code` is the bot picked for the run
  (`"@profile"`), a duel's second bot (`"@opponent"`), a fetched bot (`"@bot:<id>"`) or a file next to the scenario.
  Instead of `code`, `bot = "<name>"` takes a bot AI that is installed on the server. (Older files have both; then
  `code` plays and `bot` does nothing.)
- **First spawn:** `spawn = [25, 25]` says where it goes. Without it: open ground with short ways to the sources and
  the controller, always the same place, so every run starts alike.
- **What the bench leaves out:** deploy and restore (every run starts on fresh rooms), console steps, and checks on
  your own player (errors, events, console, memory, `user = "me"`); players are named `Bench<name>` there.

The shipped ones: **speedrun** and **duel-near** (one room between two bots).

```bash
stillsuit scenario run speedrun --goal 4 --bot mine:mybot
stillsuit scenario run duel-near --bot mine:mybot --opponent bot:tooangel
```

- **Watching:** the profile "bench" is logged in as the bot under test (A in a duel) as soon as its player is made; pick
  it in the sidebar, or click the room below the picks. The players of the last run stay, and keep playing, until
  the next bench run or until the server stops.

### The speedrun

**speedrun** is the community's speedrun: ticks from a fresh respawn to RCL 5 in room W7N3, with invaders and
market off and the bot fully automatic. The worldwide ranking is on
[speedrun.com](https://www.speedrun.com/Screeps_World); times there are ticks as milliseconds (8.918 s = 8918 ticks).
Speedrun → Highscores shows the ranking and the place your best run would take (`stillsuit scenario world`
prints it). Only then speedrun.com is asked; nothing about you or your bot is sent. To be listed, submit a run there
yourself; it needs a video.

`speedrun = true` in a scenario does this:

- the whole world of the benchmark server is reset before a run, not only the start room: fast bots mine next door;
- the bot's own code is in place before the first tick, with 300 energy and 20,000 ticks of safe mode, as after a
  respawn;
- the server itself notes the tick of every room level, so the value is exact (to a tick or so) and not rounded to
  the last sample; the report shows them as "RCL 2 at …";
- if your bot wants its first spawn elsewhere, duplicate the scenario and set `spawn = [x, y]`.

It needs one player with `code = "@profile"` in a named room and a check with `rcl = true` and `stop = true` there.
Another room works too, but only W7N3 is compared with the ranking.

**Goal:** the level in that check is where a run ends. Another one can be picked for a run (**Goal** in Speedrun,
`--goal 2` to `8`); the ticks a run may take then follow the level: 5,000 (RCL 2), 20,000, 40,000, 80,000, 200,000,
500,000 and 1,200,000 (RCL 8). Runs to different goals share the highscores: a run to RCL 7 has times for RCL 2 to 6 as
well. RCL 1 is not listed, it is always tick 0.

**On the way to each level** the server also counts, in the run's room: the extensions standing when the level was
reached, the share of its time a spawn was at work, the CPU per tick (the server's own measure) and code errors. Errors
are the ones nobody caught plus logged lines with an error's name (`TypeError: …`) or a stack in them, since many bots
catch and log their errors; a bot that logs only its own words shows none. Runs from before have no such values.

**Saved as it goes:** the report is written anew at every level reached. Stopped (**Stop**, or Ctrl+C on the command
line) or broken off, a run keeps the levels it reached.

Benchmark and duel files from before (`<config>/benchmarks/`, `<config>/duels/`) become scenarios of yours on the
first start, and their results stay under the same test names.
