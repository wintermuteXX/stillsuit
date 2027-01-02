# Changelog

What changed in each version of STILLSUIT, for people who use it. The day-by-day working log is
[JOURNAL.md](JOURNAL.md).

The section of a version becomes the text of its release and of the update notice in the app, so write it for
players, not for developers. Before tagging, replace "unreleased" with the date.

## unreleased

### Added

- Market: the credit history is kept on disk and read back by itself, as far as the server has it (30 days, at least
  the newest 1,000 changes). On the MMO about 1,000 changes an hour are possible; while the market is open it goes on
  when the limit is over. Where changes are still missing, the history and the chart show a gap. **Load more** and
  **Load missing changes** read a page at once.
- Market: the two lines of help text are gone, which leaves more room for orders and credits.
- Market: long resource names in the credits table no longer stand indented.
- Stats: **Rooms** shows every room on its own: a table with level, harvest, upgrades, storage, progress, creeps and
  busy spawns, and charts of the rooms you pick (up to 8).
- Stats: tiles with the values now and how they changed, and new charts: harvested energy (official servers),
  controller upgrades, GPL, credits and seconds per tick.
- Stats: **Record the CPU bucket** (off at first). No server tells the bucket, so STILLSUIT asks the game's console for
  it every 5 minutes; that works with any bot.
- Stats: attacks, nukes, gained and lost rooms and new room levels are marked in the charts.

### Changed

- All charts have round steps, soft lines and a list of all values under the mouse. In Stats, drag to zoom into a part;
  all charts follow. Double-click goes back.
- Stats opens on the values STILLSUIT recorded, now called **Overview**; **Screeps.com** is still there.
- API: classes, methods, properties, constants and types have a quiet colour each, and the notes about the sources are
  three short lines.
- Market: average prices in the list are whole numbers in full, so a longer number is a higher price; the exact price is
  in the tooltip. Sell and buy orders and the price chart's side do the same, except for resources under 10 credits.
- Room View: no more tooltip over the room when the mouse rests; the keys are in the help (`?`).
- The sidebar has new groups: **World** (Room View, World map) and **My empire** (Empire, Power creeps, Stats, Memory,
  Market, Rankings). World map is second now; Ctrl+2 to Ctrl+4 follow the new order.
- Market: **Credits** is smaller, with the balance next to the resources, and the list of changes is a part of its own,
  **History**.

### Fixed

- API: **Official docs** was missing for the map, the market, the CPU, shards, terrain, cost matrices and spawning. It now
  opens the exact method, and their examples are shown.
- Market: several credit changes in one tick stood in the wrong order, and the balance chart showed dips that never were.
  It now moves in steps, as the balance does.

## 0.4.9 — 2026-12-31

### Added

- World map: **Find a player or room** finds any player of the server by name and shows all their rooms, on other shards
  too. A click on the owner in a room's card does the same.
- World map: **Layers** switches every part of the map on and off: owners, badges, levels, zones, minerals, sources,
  creeps and structures, roads and walls, controllers and portals, traffic, terrain and borders.
- World map: every room shows how many sources it has, as a yellow icon with the number.
- World map: strokes between rooms show where you can walk from one to the next; room names can be shown.

### Changed

- World map: a room's mineral shows as an icon at every zoom from which there is room for it. The Minerals view, which
  coloured whole rooms, is gone. Traffic is under Layers and can be combined with everything else.
- World map: the room level also shows in live rooms, and the room borders are easier to see.

## 0.4.8 — 2026-12-31

### Added

- Room View: **Code branch** shows which of your code branches the world runs and switches to another one, on the official
  server (for all shards) and on private servers. It asks first, and says when Deploy uploads to a branch that is not
  the active one.
- Room View: choose what the row on top shows. **Widgets…** at the top right adds, removes and orders them. New ones: GPL,
  credits (with the change since the start), and pixels, CPU unlocks and access keys. CPU and memory are separate now and
  show the last tick, the average or a graph of the last 2 to 1000 ticks; you can have several of them.
- Room View: point at the version at the top right for its release notes.
- Room view: a click on one of your power creeps offers **Show powers**, which opens it in the Power creeps tab.
- Room view: a factory shows its level, and how long a power creep's Operate factory still works on it (goods of its level
  can only be made meanwhile).

### Changed

- The Control tab is now called **Room View**.

## 0.4.7 — 2026-12-30

### Changed

- With more than 15 rooms on the official server, voice looks at them a little less often than every 30 seconds, to
  stay well within the server's limit.
- The diary notes when a server stops answering and when it is back.
- Adding a profile under a name that exists already is refused; before, it replaced the other profile.
- Control: the note that a newer game engine is not in a server release yet shows when you point at the version, no
  longer all the time.

### Fixed

- Official server and season: attacks, nukes, new room levels and gained or lost rooms are now noticed, on every shard.
  Announcements, war reports, the rival radar and the diary got nothing of them there.
- Room view: on another shard than the profile's own, a room was drawn with the wrong terrain.
- Room view: when the live connection breaks off, the server is asked for the room meanwhile (this failed on the
  official server), and the live connection comes back by itself. What died in between no longer stays on the map.
- Bots: a mistake in `mybots.toml` is now shown. Before, no bots were listed, and saving one lost all the others.
- Damaged files with the diary, history, rivals or deploys are kept beside the new one instead of being overwritten.
- Scenarios: a check with `!=` no longer passes when its value could not be read. An `always` check no longer fails
  because of a single look the server did not answer.
- World map: on private servers whose rooms all lie on one side of the centre, the owners of the outer rooms were
  missing.
- A profile with a changed server, shard or login is used at once by everything: before, the console, voice, the room
  view and the world map could go on as the old player until a restart.
- Memory, Market, Rankings, Empire, Power creeps and Credits: after switching the profile or shard, a late answer of the
  one before no longer shows up. Open confirmations and trades close with the switch. Orders and credits of two players on the
  same server are kept apart.
- Console, room view and world map notice within a minute when a connection has gone silent (standby, another network)
  and connect again.
- After a long good connection, voice connects again quickly, not after up to a minute.
- Rankings: a used-up server limit or an ended login is shown as such, no longer as "not ranked".
- Speedruns, scenarios and duels: when STILLSUIT ends while it holds the server paused, the server goes on again by itself.
- Old benchmark and duel files no longer come back after you delete them. One you deleted before may come back once more.

## 0.4.6 — 2026-12-30

### Added

- World map: **Cache Reset** forgets everything kept for the map (owners, terrain, badges) and builds it again.
- World map: while it is built for the first time, yellow messages over the map show what is still missing and how far
  it is. They also say when the server's limit is used up and when the map goes on, which it does by itself.
- Control: a Requests tile with a small graph of what STILLSUIT asks the server, tick by tick, and the server limit
  closest to its end. Point at it for what was asked, all limits, and whether another program uses up the same limit.
- Control: point at any of the tiles for more: users, tick range and mods; points and time to the next GCL, GPL and
  credits; average and highest CPU, memory and the CPU limit per shard.

### Changed

- World map: on the official server, owners are kept on disk for 12 hours instead of 15 minutes in memory, so moving
  over the map and starting the app use far fewer of the 60 map requests an hour. If the server gives no new ones, the
  map shows the old ones. The top row says how old they are; Refresh asks again.
- Control: the tick time is in the Server tile, the memory is labelled, and on the official server the CPU limit shown
  is that of the shard.

### Fixed

- Private and local servers: "server: unauthorized" on the world map and elsewhere. These servers end a login after a
  minute; STILLSUIT now signs in again by itself.
- Room view: it still did not start in the installed app on Linux and macOS ("Failed to load tauri://assets/…").

## 0.4.5 — 2026-12-29

### Fixed

- Room view: a creep that had been hit could not be clicked any more.
- Room view: it stayed empty when the server was started after its profile was picked; it now tries again every 10 s.
  The same after the server was stopped for more than a minute and started again.
- Room view did not start in the installed app ("Current environment does not allow unsafe-eval").
- World map: opening it on the official server for the first time used up the 100 requests a minute. It now asks once
  where the terrain pictures are, and reads the players' badges bit by bit and keeps them for a week.
- Room view: one player badge the server did not give no longer leaves the whole room empty.
- Room view window: the body parts of a selected creep had no colours in the installed app.
- Installed app started from the desktop: docker, git, npm and the like are now found where your shell finds them
  (Homebrew and Docker on macOS, nvm on Linux). On Windows they no longer flash up console windows.
- AppImage: programs it starts (git, npm, speech, the browser) no longer get the AppImage's own libraries.

## 0.4.4 — 2026-12-29

### Added

- **World map, live (first version):** zoom in close and the rooms in view come alive: walls, roads, sources,
  minerals, controllers and every player's creeps and structures as dots in that player's colour, updated every
  tick. Up to 256 rooms at once; a "Live" badge says how many. It uses the same small map feed as the game's own
  map, so it costs no map requests.
- **World map, sharp up close:** zoomed in further than the map pictures go, the terrain is drawn tile by tile,
  with rounded walls and swamps as in the game, instead of a blurred picture. It is read from the pictures the map
  already has, so this costs no requests either.
- **World map, every object in its own shape:** closer still (a room about a third of the screen), spawns,
  extensions, towers, storage, terminals, labs, links, controllers with their level, sources, minerals, roads,
  ramparts, construction sites and creeps with their body parts are drawn as in the game, each player in their
  colour. Creeps keep moving every tick; on the official server their body ring may lag a few ticks behind.
- **World map, Traffic layer:** a heat map of where creeps walk, tile by tile, counted while the rooms are live.
- **War correspondent:** during a fight in one of your rooms, voice reports like a reporter on the scene: the
  attackers' forces ("6 attack, 3 ranged attack and 2 heal parts"), who fell on each side, and the result when the
  room is clear. Unarmed scouts get one wry line. New voice events `battle`, `battle-end` and `scout`.
- **Empire tab, Diary:** the last 14 days in a few sentences each: rooms gained and lost, levels, attacks and how
  the fights ended, with the day's GCL, storage, creeps and CPU.
- **Empire tab, Rival radar:** who keeps turning up in your rooms, for how long and where, and the fights with the
  losses on each side; the one seen most is your nemesis.
- **World map, Ambient mode:** a fullscreen camera tour for a second screen: your rooms and the busiest rooms,
  about 20 s each, drawn close up and live, with a gentle drift; it goes at once to a room where voice reports a
  fight, nuke, new level or room. Esc ends it.
- **Room view, creep personalities:** a creep's card tells its made-up character ("A curious worker who writes
  poems about the controller") and what it would say; a tombstone's card has a short eulogy. **Bios** in the room
  view's View group (or `P`) turns them off and on. A bot can bring its own texts in `stillsuit.personalities.json`
  in its repository, added to the built-in ones or replacing them, with its own role words and sentences
  ([PERSONALITIES.md](docs/PERSONALITIES.md)).
- **Speedrun:** plays the community's speedrun with your bot: a fresh respawn in W7N3 to a room level of your choice (RCL 2
  to 8; RCL 5 is ranked worldwide on speedrun.com). It counts the ticks exactly. Several bots can play one after another,
  and a run can be stopped or skipped.
- **Run tick in the room view:** while a test plays, the room view's menu shows the run's own tick beside the server's game
  tick, which goes on from run to run.
- **Speedrun highscores:** the best tick of every bot and version for each room level (**Local ranking**), above the worldwide one.
  Every level counts the moment it is reached, also when the run does not get to its goal. A click on a bot shows its
  extensions, spawn use, CPU per tick and code errors on the way to each level.
- **Deploy history:** Bots → My bots → **Deploy to…** lists what went up to a profile, with bot, commit and branch, and
  **Back to this one…** uploads an earlier one again when a deploy went wrong (also `stillsuit deploy --history` and
  `--back N`). The code of the ten newest uploads is kept.
- **Scenarios fill in rooms and ask for values:** `$my_room`, `$free_room_near_me` and `$my_keeper_room` in a scenario are
  found when it runs, and `[[ask]]` asks for what only you know, e.g. how your bot is told to raid; the answers are
  remembered (`--set name=value` on the command line). The report says which were used. **raid-drain**, **keeper-gap**,
  **tower-target** and **fresh-start** use them, so they run on your world without editing.
- **Duel ranking:** Duel → Highscores ranks the bots over all duels (Elo).
- **Server mods:** Settings → Servers shows the mods of each server, and a new server can be made with mods of your
  choice: the active ones from the Links tab, older ones, or any by its npm name. Benchmarks and duels name the mods
  they play with (`mods = […]`), and each result keeps them.
- **Links tab, Server mods:** a new group with 42 mods for private servers (markets, testing, speedruns, monitoring,
  tools, leaderboards), each with a short description and a link to npm.

### Changed

- **Your bot's version number in results:** boards, highscores and reports show the version from your bot's
  `package.json` with the git commit, "0.2.0 (abc1234)", instead of only the commit. Older results keep theirs.
- **Speedrun, Scenario and Duel are tabs of their own** instead of one Tests tab, each with its Highscores. The log of a
  running test stays when you change the tab, and **Stop** ends it.
- The benchmarks `rcl2` and `rcl4` are gone: a speedrun with the goal RCL 2 or 4 replaces them. Their old results are no longer
  shown.
- **Settings → Appearance:** only the tag "shipped" is left to colour; the tags scenario, benchmark and duel are gone.
- **Benchmarks and duels start cleaner:** your bot plays from the first tick (no helper bot places its spawn), the
  first spawn always goes to the same good place, and invaders are off. New values are therefore not comparable with
  older ones. In scenario files `bot` is no longer needed when `code` is given; `spawn = [x, y]` sets the place.

### Fixed

- **Snapshots of a running server could be up to 10 seconds old**, so what happened just before was missing after
  putting one back. They now wait until the server has written its world.
- Duels: a run stopped by you no longer counts as a draw.
- Bots → Deploy to…: the message of a successful deploy was red.
- Console: every line could come twice, e.g. during a benchmark run; only one connection stays open now.
- Room view: a selected creep always shows its fatigue, also at 0, so the panel no longer jumps.
- Room view: a selected controller shows its progress with the goal (3588 / 45k), also on servers that do not send it or send 0.
- **Benchmarks can be watched:** during a benchmark, duel or speedrun the profile "bench" is logged in as the bot that
  plays, so the Control tab, Empire, World map and console show it. A click on its room goes
  there. Its base stays after the run until the next one starts.

## 0.4.3 — 2026-12-18

### Changed

- **Tests tab:** Scenarios and Highscores are one tab now, with the parts **Results** and **Scenarios**.
  Benchmarks and duels (new, below) are scenarios now: one list, one format, run like any scenario, marked
  *benchmark* or *duel*. Their files are scenario files with `place = "bench"` (runs, start rooms, a value and which
  way is better, `duel = true`); yours from before are taken over on the first start, and their results stay.
  `stillsuit bench run` and `stillsuit duel` are now `stillsuit scenario run` (with `--opponent` for a duel). Results shows scenario runs, benchmark scores and duels together,
  always with the bot and version that played: *by bot* every test over its newest versions, *by test* a board of bots and versions and the test's
  history (also `stillsuit results`).
- **Tests → Scenarios, tidier:** the bot and the world to run in share one line, "World after a run" is a
  three-way switch, and the long explanations moved into tooltips. A duel picks its opponent in its own row. Each
  scenario shows its rooms, and a click opens one in the room view; benchmarks and duels show the start rooms the
  benchmark server chose for them (or that it will choose them at the first run).
- **Profile in the sidebar:** a card with a dot for whether the server answers, the profile's name and its server; a
  click lists the profiles to switch to and "Add profile".
- **Every dropdown is a chip:** a small rounded button with its choice and a ▾, with a list in the app's colours
  (light and dark, and dark in the room view) instead of the system's; keys as before.
- **Bots tab in two groups:** "My bots" and "Open-source bots" are each a heading block with one card per bot, and
  can stand out in colour (Settings → Appearance: grey, colourful, own colours). Both have their **Add…** in the
  heading.
- **Deploy moved to Bots → My bots:** each of your bots has **Deploy to…** with a choice of profile (from Settings →
  Profiles, where it was). `stillsuit deploy` is unchanged.
- **Doctor moved to Settings → Diagnostics** (from under the profile in Profiles), with a choice of profile that
  starts with the one in the sidebar.
- **Room links open in this window:** a room link in the console, a room in Market's deals and in Settings → Rooms
  show the room in the Control tab's room view instead of opening the separate room view window.
- **Console links select their object:** a link to a creep or structure, as bots write it for the official client, opens
  its room and selects it there (a creep is followed).

### Fixed

- **A server whose live connection does not answer** (its HTTP API does) no longer leaves the room view frozen on the
  last profile's room and the console at "connecting" for good: after 15 s the room view asks the server every few
  seconds instead and says so, and the console reports it and tries again every 30 s. Switching profile clears the
  old room at once.
- **Newer engine, no update offered:** the game engine has version numbers of its own (4.4.x while the server is
  4.3.4) and is published before a server release includes it. An update cannot bring it yet, so none was offered,
  which looked like a missed update. Local server (and `stillsuit server version`) now says when a newer engine is
  out and that no server release has it yet.
- **Scenario results say which bot played:** a "PASS" in the Scenarios list was the last run of any bot. Now each
  run keeps the bot and its version, and the list and the comparison show the runs of the bot you picked
  (`stillsuit scenario report|compare --bot …` in the command line).
- **World map on local and private servers:** it was for the MMO only. Now it shows any server you are logged in
  to, with the terrain drawn from the server itself (the official pictures exist only for the MMO) and the world
  where it really lies (a local one is W0–W10, N0–N10).

### Added

- **Room data in colour:** Settings → Appearance can give the Tools and Memory cards of a clicked tile a colour of
  their own (Tools brown, Memory green, or your own colours), so they are easier to find. Grey stays the default.
  The tags in Tests (scenario, benchmark, duel, shipped) can be coloured the same way.
- **Creep body in the room view:** the part boxes are bigger and easier to read; boosted parts have a thicker frame.
  A small button beside them switches to the official client's look: a circle per part in its colour and order, a
  boosted part with a thick ring, a destroyed one hollow. The choice is kept.
- **Seasonal server:** the setup wizard offers the official seasonal server (screeps.com/season) next to the MMO.
  The world map shows the current season's own map; before, a seasonal profile got the terrain of an old one.
  The room view shows the season's terminal nodes (one per room, in a wall), with hits and whether the node
  relays transfers yet; the room view's renderer is updated to the official 1.7 release for this.
- **Duels:** a duel sets two bots against each other on the benchmark server, each in a room of its own. The
  last one with a spawn wins; when the ticks run out, the higher GCL. They swap rooms every run. Results show the
  score and how each run ended, and appear in Tests → Results for both bots (also `stillsuit scenario run duel-near --opponent …`).
- **World snapshots:** Settings → Servers → **Snapshots** keeps copies of a local server's world and puts one back
  when you want (also `stillsuit server snapshot`/`restore`). Scenarios can put the world back after each run, so
  every run starts from the same world: `restore = true` in the scenario, or **World after a run** in the
  Scenarios tab.
- **Two more example scenarios:** **raid-drain** (drain a target's towers from the edge, then break the room) and
  **keeper-gap** (the keeper killer in your source keeper room dies: no creeps lost, mining goes on). For them the
  scenario format learnt three small things: `sum = "store.energy"` in a count adds up a field, `always = true` on
  a check must hold at every sample, and `$me` in a `cli` step is your player's id.

## 0.4.2 — 2026-12-12

### Added

- **My bots (Bots tab):** your own bots are their own thing now, each the folder with its built code and the command
  that builds it; several are fine. **Scenarios** and **benchmarks** pick which bot plays (one of yours or a fetched
  open-source bot), and **Settings → Profiles → Deploy** uploads one to a server's branch, after a question that
  says what gets replaced. Profiles are only server and login now; the code folder a profile had becomes one of
  your bots by itself.
- **No password needed on local servers:** a scenario on a local profile without login asks once whether STILLSUIT
  should log in on its own; it then sets a random password for your player there (or makes the player "player") and
  keeps it in the keychain. Also in Settings → Profiles → Login → Log in automatically.
- **Scenarios made and edited in the app:** New… (empty, from an example or as a copy), an editor with the test
  code in tabs, checked as you type and with the format beside it, Duplicate, Delete and Open folder.
- **Settings → Servers:** STILLSUIT can run several local servers, each with its own world and port, side by side
  (e.g. an empty one for scenarios and a test world for your bot). Start, stop, update and remove them there; a new
  one comes with a profile. **An existing server you set up before** can be taken in: either a profile keeps using
  its compose file, or its world is moved into a server of STILLSUIT's (copied; the old one is left as it is).
  The **benchmark server** is one of them now ("bench"), with Update and the rest; an existing one is taken over with
  its world.
- **Settings → Appearance:** light or dark, or Auto (the default), which follows your system's setting and switches
  along with it; the window frame follows too where the system allows. And the **highlight colour**: one of the
  presets or any colour. In light mode a darker shade of it is used where it would be hard to read, and text on it
  turns white or black as needed. It applies at once in every window and goes along with settings export/import. The
  room view stays dark, like the game.
- **Private server version:** the Server tile shows which version of the server package a private server runs and
  says when a newer one is out (checked against npm once a day). The local server STILLSUIT runs gets an **Update**
  button (Control → Local server): newest launcher image, server package and mods, with the output shown; the world,
  users and code are kept. Also `stillsuit server version` and `stillsuit server update`.
- **Shard colours** are also in Settings → Appearance (still in Profiles too), and each has ↺ to go back to the
  colour STILLSUIT picks.

### Fixed

- The room view shows the whole room again when it changes room (the fishbowl's choice or your own); the zoom of
  the last room no longer carries over.

## 0.4.1 — 2026-12-07

Tested on Linux. Windows and macOS have hardly been tried yet: reports from there are especially welcome
(Help → **Report a problem…**).

### Added

- **Report a problem…** in Help and in Settings → Diagnostics: opens the bug report form on GitHub with the version
  filled in and copies the diagnostics to paste into it after you looked them over. Beside it (and in Settings →
  About), **report it privately** for security problems: GitHub's private report, which only the maintainers see.

### Changed

- STILLSUIT runs only once: starting it again (also a development build next to an installed one) brings the running
  window to the front instead of a second STILLSUIT that would speak twice and use up the MMO's request limits twice.

## 0.4.0 — 2026-12-07

The first public release.

### Added

- **Several MMO shards.** STILLSUIT finds the shards you have rooms or CPU on. The sidebar has a shard picker and
  gives each shard a colour (change them in Settings → Profiles). The console labels and filters lines by shard and
  runs commands on the shard you pick. Empire, Market, Memory, History and the room view follow the shard. A profile's
  start shard is optional: without one, the shard with the most rooms is used.
- **Console commands** (Control tab → console → Commands): a history of what you ran (↑ ↓ in the input, run,
  insert, save or remove an entry), your own named commands with import and export, and commands STILLSUIT ships
  (they only read: CPU, creeps, spawns, a room's energy, controller, storage, hostiles, …). Placeholders such as
  `<room>`, `<creep>`, `<id>` or `<pos>` fill in the room view's room and selected tile.
- **Better voices on Linux** (Settings → Voice → Better voices): Piper and natural-sounding English and German voices,
  downloaded on request into STILLSUIT's own folder and checked; nothing is installed on the system. Listen to a voice
  before you pick it; Remove all deletes the folder.
- **Voice rules in the app** (Settings → Voice): the voice, quiet hours and every rule (event or console pattern,
  what is said, priority, merging, quiet time, urgent); try a rule aloud, test a pattern against recent console
  lines; save for one profile or all. Running voice uses them at once.
- **Memory in the room view**: for your creeps, power creeps, spawns, flags and the room, the tile panel shows its
  Memory on request and opens it in the Memory tab. Where the bot keeps it is the game's place unless set in
  Settings → Rooms → Memory paths or told by the bot (`@stillsuit {"type": "memory", …}`).
- **Export and import settings** (Settings → Export / import, or `stillsuit settings`): profiles, tabs, room view
  settings, voice rules, own links, scenarios and benchmarks in one file, to move to another computer. Logins and the
  Steam key are never in it. Importing shows what changes first and keeps a copy of replaced files.
- **New sidebar** grouped into Live, Bot data, Lab (local servers) and Reference, with the profile and shard on top.
- **Rankings tab**: the MMO's World and Power leaderboards. It opens with your bot in the middle and loads more places
  while you scroll. Your row stays pinned at the edge when it scrolls out. Beside the list: your place, the change
  since last season, the top ten and your place by season. Bars against the leader on a log or linear scale.
- **Market tab**: traded resources, prices and order books, your orders (active shown, inactive folded) and credits.
  Credits have a balance chart, tiles for earned, spent, fees and net, a table per resource, filters, and older changes
  on demand. Fee rows say what they were for. Answers are kept for 5 minutes, since the MMO allows few market
  requests. **Trade by hand**: buy or sell on an order, place your own buy or sell orders, change their price, add to
  them or cancel them; each shows the credits, energy and fee first, and what the chosen terminal holds (a sale
  gives no more than that).
- **Empire tab**: all your rooms with a sketch, level, energy, storage, threats and warnings; a click shows the room.
- **Memory tab**: view, search and edit Memory and memory segments, and create new keys (missing levels on the way
  too). Every write is confirmed, and checked against what your bot has now.
- **Stats tab**: the statistics screeps.com keeps per room (energy harvested, to controllers, on creeps and
  construction, creeps produced and lost, power) over an hour, a day or a week, as in the game's Overview; and CPU,
  memory, GCL and storage over time, per shard, recorded while STILLSUIT runs.
- **Power creeps tab**: your global power level, levels used and free, and each power creep with its powers, where it
  is, time to live and spawn cooldown.
- **World map tab**: the MMO shard with terrain, owners and reservations, levels, novice and respawn zones and signs.
  Drag and zoom, go to a room; hover a room for its details, click to keep them, double-click to open it in the room
  view; invaders in red. Read when you zoom in and kept 15 minutes, since the MMO allows few map requests. The card
  shows the kind of room, its sources and mineral, and the owner's badge and World and Power rank; a Minerals view
  colours the map by mineral.
- **Room view**:
  - your bot's RoomVisuals (toggle with V);
  - click a tile to see what is there: owner, hits, store with the game's icons, timers, the creep's body, where a
    portal leads and what a ruin was;
  - in the Control tab, the tile panel sits in the sidebar.
  - act by hand from the tile panel: place, recolour and remove flags, place and remove construction sites, kill a
    creep, destroy a structure, activate safe mode, unclaim the room, place your first spawn; each asks first. Your
    flags are drawn.
  - the room view window has a STILLSUIT button (key S) back to the main window, also from fullscreen.
- **Respawn** from Settings → Profiles (type RESPAWN to confirm).
- **Settings**: profiles, rooms (one table to pin, bookmark or exclude rooms, with how the fishbowl scores them),
  tabs (hide any tab, add web pages as tabs), diagnostics (log file, copy for bug reports) and About.
- **Help**: the keys and what each tab is for; press `?`.
- **User guide** with pictures: installing, the first start and a tour of every tab ([docs/GUIDE.md](docs/GUIDE.md)).
- **Request brake**: STILLSUIT keeps under the MMO's request limits by itself and stops asking an endpoint the
  server says is used up.

### Changed

- The Control tab shows the room view with the live console below.
- In the Control tab the room view's menu is in the sidebar on the right, so it no longer covers the room's corner.
  The sidebar's sections (room view, room data, local server, voice) fold away at their titles; Doctor is in the
  Profiles tab only. The menu has three groups: Fishbowl (an on/off switch and its mode), Navigation and View; ⧉ in
  it opens the room view window.
- Numbers in tables are written in full so their length shows their size.
- Voice in the Control tab: an on/off switch, and a speaker button that only silences it (notices are still listed);
  the version is at the top right of the Control tab.

### Removed

- Deploying code from STILLSUIT (button, tray menu and CLI command): your own tools do that better.
- The Claude Code / MCP connection.
- The bucket tile: no server sends the bucket.

### Fixed

- `stillsuit console` without an expression stopped at once.
- Memory: writing a new key under a branch that did not exist yet was lost without a message; reading such a path
  showed an error instead of "not set".
- Tile cards showed other objects' ids (a tombstone looked like it had two IDs), raw fields and absolute game times.
- Room view: creeps that harvest or fight without moving vanished; ramparts of the previous room stayed after a
  room change; beams and animations ran far too long; the map did not close.

### Security

- Links in bot output can no longer run a console command unless they use one of the official client's own idioms,
  and then they show what they run on hover. Before, a bot that logged another player's text could pass on such a
  link. See [SECURITY.md](SECURITY.md) for how to report problems.

## 0.2.0 — 2026-11-30 (not published)

- Console shows bot HTML the way the Screeps client does, sanitised; pause button.
- Bots without npm or git: add them from a folder or a web address.
- Links tab with 63 checked links in 7 groups; API tab with tables and the official examples.
- Room view with owner colours as in the client; the header explains the name and shows the version.

## 0.1.0 — 2026-11-30 (not published)

The first build: tray app with the live console, voice output for important events, a room view with a
fishbowl autopilot, test scenarios with reports, a bot catalogue with benchmarks and highscores, a setup wizard,
installers and signed auto-updates, and the `stillsuit` command line with `doctor`.
