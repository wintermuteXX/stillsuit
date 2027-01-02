# STILLSUIT user guide

STILLSUIT is a desktop companion for [Screeps](https://screeps.com). It shows your bot live (room view, console, your
rooms, memory, market, rankings), records how it does over time, and runs a private test server for scenarios and
benchmarks. It never plays on its own: your bot does that. What you do by hand, like a trade, you see and confirm
first.

The pictures in this guide use the app's demo data; the names in them are made up.

- [Install](#install)
- [First start](#first-start)
- [The window](#the-window)
- [A tour of the tabs](#a-tour-of-the-tabs)
- [The room view](#the-room-view)
- [Voice](#voice)
- [Updates](#updates)
- [When something does not work](#when-something-does-not-work)

## Install

Download the installer for your system from the
[releases page](https://github.com/wintermuteXX/stillsuit/releases).

**Linux**

1. Download the `.deb` (Debian, Ubuntu, Mint), the `.rpm` (Fedora, openSUSE) or the `.AppImage` (any distribution).
   On Ubuntu and Debian take the `.deb`.
2. Install it: double-click the `.deb` or `.rpm`, or run `sudo apt install ./STILLSUIT_*.deb`. The `.AppImage` needs
   no installing: make it executable (`chmod +x STILLSUIT_*.AppImage`) and start it. It needs `libfuse2`, which newer
   systems (Ubuntu 24.04 and later, for example) no longer bring: install it (`sudo apt install libfuse2t64` on
   Ubuntu) or start the AppImage with `--appimage-extract-and-run`.
3. Start STILLSUIT from the application menu.
4. Logins are kept in the system keychain (Secret Service: GNOME Keyring or KWallet; GNOME, KDE and most desktops
   have one). On a desktop without one, STILLSUIT cannot keep a login and says so.

STILLSUIT is used and tested on Linux. The Windows and macOS builds are made the same way but have hardly been
tried yet: if something does not work there, please report it (Help → **Report a problem…**).

**Windows**

1. Download the `.msi` or the `-setup.exe`.
2. Start it. The installer is not code-signed yet, so Windows SmartScreen warns: click "More info", then "Run anyway".
3. Start STILLSUIT from the Start menu.

**macOS**

1. Download the `.dmg`: `aarch64` for Apple silicon (M1 and newer), `x64` for Intel Macs.
2. Open it and drag STILLSUIT to Applications.
3. The app is not signed yet, so macOS refuses it the first time. Open it once, close the message, then go to
   **System Settings → Privacy & Security**, scroll down to the note about STILLSUIT and click **Open Anyway** (on
   macOS 14 and older, right-clicking the app and choosing **Open** also works). If macOS says the app "is damaged",
   it is the download mark on an unsigned app; remove it in the Terminal and open it again:
   `xattr -dr com.apple.quarantine /Applications/STILLSUIT.app`.

What else you may need:

- **For the MMO and other servers:** nothing more.
- **For a local test server** (scenarios, benchmarks): [Docker](https://docs.docker.com/get-docker/) and a Steam
  key for the Screeps server (from [steamcommunity.com/dev/apikey](https://steamcommunity.com/dev/apikey)).
- **For voice output on Linux:** `speech-dispatcher` (most desktops have it), or Piper voices that STILLSUIT
  downloads on request into its own folder (Settings → Voice; nothing is installed on the system).

## First start

![The setup wizard](images/wizard.png)

A setup wizard asks what to connect:

1. **What:** a local test server (on this computer, in Docker), another private server (e.g. a community server),
   the official MMO, or the official seasonal server (screeps.com/season, shard `shardSeason`: an MMO profile
   with that address; your screeps.com account and an API token).
2. **Server:** the address, for private servers.
3. **Login:** for the MMO an API token: create one on screeps.com under Account → Auth tokens (full access) and
   paste it; the wizard has a button that opens the page. For private servers your username and password.
   STILLSUIT checks the login with the server and keeps it in the system keychain, never in a file.
4. **Your code** (optional): the folder with your built code and a build command. It becomes one of your bots
   (Bots → My bots), for scenarios, benchmarks and deploy.

Everything can be changed later in Settings → Profiles. You can have several profiles, e.g. the MMO and a local
server, and switch between them in the sidebar. Run the wizard again with the button at the bottom of the sidebar.

Closing the window keeps STILLSUIT running in the tray (it keeps recording history and can speak events). Quit it
from the tray menu. STILLSUIT runs only once: starting it again brings the running one's window to the front.

## The window

- **Sidebar, top:** the profile you look at, as a card: a dot for whether its server answers (green yes, red no),
  its name and its server. A click (or ↓) lists your profiles to switch to, and "Add profile". On the MMO its shards
  follow: STILLSUIT finds the shards you have rooms or CPU on and gives each a colour. Pick one to see only that
  shard, or "All shards".
- **Choices** in the app are small rounded chips with a ▾; a click opens their list (↑ ↓, Enter, Esc, or type a
  letter to jump).
- **Sidebar, tabs:** grouped into *World*, *My empire*, *Lab · local servers* (only with a local profile) and
  *Reference*. Hide tabs you do not need, or add web pages as own tabs, in Settings → Tabs.
- **Bottom left:** Settings, Help (`?`, it lists all keys) and the setup wizard.

## A tour of the tabs

### Room View

The start page: STILLSUIT's version at the top right (point at it for what is new in it; an update shows below it); the server's state and tick time, the requests
to it, GCL and CPU on top (point at one for more); the room view with the live console below it; on
the right the code branch, the room view's menu, the room data of a clicked tile, the local server's start and stop and voice output
(each section folds away at its title). Type JavaScript into the console to run it on your account, as in the game's
console. A room link in your bot's console output (and a room in Market or Settings → Rooms) shows that room in the
room view right here, not in a window of its own (⧉ opens that); a link to a creep or structure, as bots write it
for the official client, also selects it (a creep is followed). A click on a tile in the room view shows what is
there in the sidebar. More in [The room view](#the-room-view).

**Widgets:** the row on top is yours to arrange. **Widgets…** at the top right opens the choice: ← → change the order, ✕
removes one, **Add** brings more, **Reset** goes back to the usual ones; everything shows and is saved at once (in
`ui.toml`, part of the settings export). There are Server, Requests, GCL, GPL, Credits, Pixels & keys (pixels, CPU
unlocks and access keys; official server only), CPU and Memory. CPU and Memory show the last tick (**now**), the
**average** or a **graph** of as many ticks as you say (2 to 1000), and can be there several times, e.g. the CPU now and
a graph beside it. They count from when the profile (or shard) was picked, so a long average or graph takes a while to fill. In
the CPU graph a dashed line marks your limit once you come near it.

**Requests:** the tile counts what STILLSUIT asks the server; one bar is one tick (or several, if they are shorter than
a second). At its right is the server's limit that is closest to its end, e.g. `map-stats 9/60 left`: the official
server allows 60 of these map requests an hour. Point at the tile for what was asked, every limit and when it starts
afresh. It also says when requests under a limit came from another program with the same login. Counting costs no
request of its own.

**Code branch:** the branch of your code the world runs, among those your account has on this server. Pick another and
press **Switch…**: after you confirm, your rooms run its code from the next tick on; on the official server that goes for
all shards. This is the same switch as in the official client. Deploy (Bots tab) always uploads to the branch set in the profile
(Settings → Profiles); when that is not the active one, a line here says so.

**Private server version:** pointing at the Server tile shows which version of the server package (`screeps`) a private server
runs (the server says it, or, for a local server, STILLSUIT reads it in the container: screepsmod-admin-utils leaves it
out of the server's answer), and STILLSUIT compares it once a day with the newest release on npm (where the developers
publish it). When a newer one is out, the tile says so. For the local server STILLSUIT runs itself, **Local server →
Update** brings it up to date: after you confirm, it stops the server, fetches the newest launcher image, upgrades the server package and mods with the launcher's own Yarn (what
`screeps-launcher upgrade` is meant to do; its current release has a bug there), and starts it again, showing the output as
it goes. The world, users and code are kept. A restart alone does not update: the launcher keeps the installed
versions. With your own compose file, update it there.
The game engine (`@screeps/engine`) has version numbers of its own and is sometimes published before any server
release includes it (the MMO gets new features first). A server release fixes one engine version, so an update
brings only that one. When a newer engine is out, Local server says so (e.g. "engine 4.4.3 is published, but no
server release has it yet"); `stillsuit server version` says it too.

**Console commands.** `↑` and `↓` in the console's input bring back what you ran before. **Commands** next to Run
shows instead of the lines:

- **History:** the last 200 commands, newest first; ▶ runs one, ↵ puts it into the input, ★ saves it as your own,
  × removes it.
- **Yours:** commands you saved with a name (**Save the input…**, or ★ in the history; the same name again changes
  it). **Export…** writes them into a file, **Import…** adds the ones of a file (same name: replaced). They are in
  `commands.toml` in the config folder and part of the settings export.
- **From STILLSUIT:** commands that only read, e.g. CPU and bucket, creeps per role, creeps dying soon, spawns, and
  for the room in the room view its energy, controller, storage and terminal, hostiles and weakest walls.

**Placeholders** are filled in when a command runs: `<room>` (the room in the room view), `<shard>`, `<player>`,
and from the tile selected in the room view `<x>`, `<y>`, `<pos>` (a `RoomPosition`), `<id>` (a creep first, then a
structure), `<creep>`, `<spawn>` and `<flag>`. Under the input you see what will run; a command whose placeholder has
no value (no creep selected, say) does not run. For example `Memory.creeps['<creep>']` with a creep selected.

### World map

![World map](images/world-map.png)

The shard or server of the chosen profile as a map (the MMO, the seasonal server with its season's own map, or a
private or local server you are logged in to):
the terrain, who owns or reserves each room (your rooms in the shard's colour with a white
frame, every other player in a colour of their own, invaders in red, reserved rooms dashed), controller levels, novice and respawn
zones. Drag to move, zoom with the wheel or the buttons, or jump back with "Your
rooms". Hover a room to see its owner, level, zone and sign; a click keeps the card open with a button that shows the
room in the room view (× lets go). A double click opens the room in the room view at once.

**Find a player or room** at the top: a room name goes there; a player's name shows all their rooms. While you type,
players on the part of the map read so far are suggested; any other name is asked from the server, so it finds everybody
(the whole name then, upper or lower case). The map moves to have all the player's rooms on this shard in view, frames
them and darkens the rest, and a card lists them, with the rooms on other shards and a way there if you play on that
shard. A click on the owner in a room's card does the same.

**Layers** switches every part of the map on and off:
- **Players:** owners, player badges, room levels, novice and respawn zones.
- **Rooms:** connections (a small stroke between two rooms you can walk between; close in, one at every exit),
  sources (how many, on a yellow icon in the bottom left corner), minerals (an icon with the letter in the bottom right
  corner), room names.
- **Live, when zoomed in:** creeps and structures, roads and walls, controllers with portals
  and keepers, traffic.
- **Background:** terrain, room borders.

The choice is kept; **Reset** goes back to the usual one.

The numbers of sources come in by and by the first time you look at a part of the map: they are read over the live
connection, not with map requests, and kept on disk (other servers: until the map starts over).

The card also tells what the map does not: the kind of room (highway, source keeper room, sector centre), how many
sources it has and its mineral with the density, and the owner's badge and place on this season's World and Power
boards. Sources and ranks are asked for the room in the card only, once. Zoomed in, the rooms show the owner's
badge; the room level then moves from the middle to the top right corner.

Owners are read once, not live: the MMO allows only 60 map requests an hour, so they are read for the part you look
at when you are zoomed in, in blocks of 20 × 20 rooms, and kept on disk for 12 hours (other servers: 15 minutes, in
memory). The top row says how old they are; Refresh asks again.

While the map is built for the first time, a yellow message says what is still missing: owners, terrain pictures,
badges. The badges come slowly, to stay within the server's limit, and are kept for a week. If the limit for map
requests is used up, the message says when it starts afresh; the map then goes on by itself. **Cache Reset** forgets
all that is kept for this map and builds it again, as on the first start.

Zoomed in, the map goes live, step by step (a "Live" badge says how many rooms):
- **Closer:** up to 256 rooms in view show what stands and moves in them, every tick: walls, roads, sources,
  minerals, controllers, and every player's creeps and structures as dots in their colour. This uses the map feed
  of the game's own map, not the map requests.
- **Closer still:** the terrain is drawn tile by tile, sharp, with rounded walls and swamps.
- **A room about a third of the screen:** every object in its own shape, as in the game: spawns, extensions,
  towers, storage, labs, controllers with their level, ramparts, construction sites, creeps with their body parts.
  On the MMO the server sends full rooms only now and then when many are followed; creeps still move every tick,
  their body ring may lag behind.

**Traffic** (under Layers) colours the tiles creeps walked on, from rarely (blue) to often (red),
counted while the rooms are live since the map was opened: leave the map on your rooms for a while to see the
paths. The terrain pictures
come from screeps.com and are kept on disk; on other servers STILLSUIT draws them from the server's own terrain
(kept until you quit).

**Ambient** turns the map into something to leave running on a second screen: the window goes fullscreen, the
controls disappear, and the camera tours on its own: your rooms, then the busiest rooms of the session, about 20
seconds each, close enough to see every creep, flying out and back in between far rooms. When voice watches the
profile and reports a fight, a nuke, a new level or a gained or lost room, the camera goes there next. A clock sits
in the corner. Esc ends it.

### Empire

![Empire](images/empire.png)

All your rooms at a glance, per shard: a small sketch, level, energy, storage, creeps, towers and how long until
the controller downgrades. Rooms with warnings (hostile creeps, a near downgrade, no CPU on a shard) come first. A
click on a room shows it in the room view.

Below the rooms:

- **Diary:** the last 14 days told in a few sentences each: rooms gained and lost, new levels, nukes, who attacked
  and how the fights ended, the server going away, and the day's GCL, storage, creeps and CPU from the History tab.
- **Rival radar:** everyone whose creeps turned up in your rooms: for how long, in how many rooms, the most at once,
  and the fights with their losses and yours. The one seen most is your *nemesis*.

Both are filled by the monitor that runs while voice watches the profile (Room View → Voice), from its room checks
every 30 s; they are kept per profile in the data folder (`diary/`, `rivals/`; the diary keeps 60 days).

### Power creeps

![Power creeps](images/power-creeps.png)

Your global power level (GPL) with its progress, how many levels your power creeps use and how many are free, and each
power creep: class, level, its powers with their levels, where it is (shard and room, a click shows the room) and how
long it lives, or that it is not spawned and when it can spawn again, and a pending delete. It is for looking:
creating, upgrading, renaming and deleting stay with the game. **Show powers** on a power creep clicked in the room view
comes here.

### Stats

![Stats](images/stats.png)

Three parts, switched at the top:

- **Overview:** all rooms together. Tiles show the values now and how they changed; below are charts of CPU, harvested
  energy, storage, controller upgrades, GCL, GPL, credits, creeps, rooms, memory and the length of a tick, per shard on
  the MMO.
- **Rooms:** every room on its own. The table can be sorted by a click on a column; a click on a room shows it in the
  charts below (up to 8 rooms).
- **Screeps.com:** the statistics the official server keeps per room, as in the game's Overview: energy harvested,
  energy to controllers, on creeps and on construction, creeps produced and lost, power processed. Over 1 hour, 24
  hours or 7 days. The tiles show the totals; click one to see it per room as a chart and a table. These numbers exist
  also for the time STILLSUIT was not running. MMO only; kept 5 minutes, Refresh asks again.

Overview and Rooms are recorded by STILLSUIT, for any bot: it needs nothing from your code. It records while it runs with
the Room View tab's console connected to the profile: 48 hours in detail, 30 days in all. Nothing is recorded while
STILLSUIT is closed (the charts show a gap), except harvested energy, of which the server still has the last hour. That
one comes from the official servers only.

The **CPU bucket** is in no server's data. Turn on **Record the CPU bucket** at the bottom of Overview, and STILLSUIT asks
the game's console for `Game.cpu.bucket` every 5 minutes, on the MMO on each shard where you have rooms. It only reads
and costs your bot next to no CPU. The answers are hidden in STILLSUIT's console; other clients show them. It is off
until you turn it on, for each profile. With all shards shown, the tile names the shard whose bucket is lowest.

Drag over a part of a chart to zoom in, in all charts at once; double-click to go back. **Events** marks attacks (⚔),
nukes (☢), gained (⚑) and lost (✖) rooms and new room levels (▲). Levels are always noted, the others while voice
watches the profile.

### Memory

![Memory](images/memory.png)

Your bot's `Memory` as a tree you can search, and its memory segments. You can edit values: every write is shown to
you first and checked against what your bot has at that moment, so you do not overwrite a newer value by accident.

### Market

![Market](images/market.png)

Prices and order books of every traded resource, your orders (active ones shown, inactive ones folded), your
**Credits** (what you earned, spent and paid in fees, a balance chart and a table per resource) and below them the
**History**: every credit change, with filters. What was read once is kept on disk (30 days, at least the newest 1,000
changes). STILLSUIT reads back by itself as far as the server has it; on the MMO that is about 1,000 changes an hour, and it goes
on when the limit is over while the market is open. Where changes are still missing, History and the chart show a gap.
**Load more** and **Load missing changes** read a page at once.
The MMO allows few market requests, so answers are kept for 5 minutes; Refresh asks again.

To trade, click **Buy** on a sell order or **Sell** on a buy order, or **New buy order** / **New sell order** above the
order books; your own orders have **Price**, **Add** and **Cancel**. A panel shows what the trade does before it is
sent: the credits you pay or get, the energy your terminal spends to send (for a deal, from your room nearest to the
order) and the fee for orders (5 %). It also reads what the chosen terminal holds: a sale can give no more than
that (**All** takes as much as the order wants and the terminal has), and a deal needs the energy to send. The trade runs in the game's console, as the official client does it, and the
game's answer (OK or why not) shows in the panel and in the console.

### Rankings

![Rankings](images/rankings.png)

The MMO's leaderboards: *World* (control points this season) and *Power* (power processed). The list opens with
your bot in the middle and loads more places as you scroll; your row stays pinned at the edge when it scrolls out.
On the right: your place and how far it moved since last season, your place by season, and the top ten. The bars
compare each player with the leader, on a log scale (default) or a linear one. Seasons are months.

### Speedrun, Scenario and Duel

Three ways to test a bot, each a tab of its own under Lab. Each has two parts at the top: the test itself, and its
**Highscores**, always with the bot and version that played. One test runs at a time; its log stays when you change the
tab. **Stop** ends a run; what it reached is kept.

#### Speedrun

![Speedrun](images/speedrun.png)

How many ticks a bot needs from a fresh respawn to a room level, by the rules of the community's speedrun. Pick a
**bot** (one of yours or a fetched open-source one), the **Goal** (RCL 2 to 8) and press **Run**. RCL 5 is the goal the
worldwide ranking on speedrun.com counts. A higher goal may take more ticks and much longer: the benchmark server makes
a few ticks a second.

Pick **several bots** and they play one after another, in the order you picked them. One that fails does not stop the
others; **Skip to the next bot** ends only the run going on, **Stop all** the whole series.

**Mod** is the speedrun mod that sets the server up (no invaders, strongholds or NPC bots); another one than the usual is
installed first, which takes minutes. **Duplicate** makes a speedrun of your own, e.g. in another room; with more than
one, a **Test** field appears. The rules, and how to be listed: [SCENARIOS.md](SCENARIOS.md#the-speedrun).

![Speedrun highscores](images/speedrun-highscores.png)

**Highscores:** the **Local ranking** has a row for each bot in each version, with the tick it reached every room level at, the best of all its
runs. Every level counts the moment it is reached, also when the run is stopped or breaks off later. A click on a level
ranks by it; the best time of each level is green. A click on a bot shows how it played, for each level: the
**extensions** standing when it was reached, and since the level before the **spawn use** (share of the time a spawn was
at work), the **CPU per tick** and the **code errors**. They belong to the run with the best tick. CPU depends on the
computer, so compare it only between runs on the same one. Below, the **World ranking** with the place your best run to RCL 5
would take, and, if you made benchmarks of your own that are no speedrun, their results.

Speedruns and duels run on a separate benchmark server (the server "bench" in Settings → Servers, made when the first
one needs it), on fresh rooms each run, and need no local profile. To watch one, click its room: the profile "bench" is
logged in as the bot that plays.

#### Scenario

![Scenario](images/scenarios.png)

Repeatable tests in a local server's world: a scenario sets up a situation, uploads the bot you pick above the list,
runs a number of ticks, watches checks (e.g. "no code errors", "the tower kills the attacker") and keeps a report.
Change your code, run it again and compare the two runs. Results belong to the bot picked above the list: a scenario
shows that bot's last result and version ("PASS · mybot c09a182", or "not run with … yet"), and the comparison shows its
last two versions. Above the list: the **Bot**, **in the world of** which local server they run, and **World after a
run**, whether the world is put back afterwards (a snapshot before the run, restored after it, so every run starts the
same; STILLSUIT's servers only): as the scenario says, put back, or keep. Each scenario shows its rooms (a click opens
one in the room view), or what a run looks for, such as the nearest free room. **Run…** (with dots) asks something
first, e.g. how your bot is told to raid; it remembers the answers. **New…** makes one (empty with hints, from an example, or as a copy), **Edit** opens it with its
test code, checked as you type and with the format beside it; **Duplicate**, **Delete** and **Open folder** are there
too. All options are in [SCENARIOS.md](SCENARIOS.md).

#### Duel

Two bots against each other on the benchmark server: pick **Bot A** and **Bot B** and press **Run**. The last with a
spawn wins, else the higher GCL, and the bots swap rooms every other run. **Duplicate** makes one of yours, e.g. with more
runs. Speedruns, scenarios and duels are the same kind of file; which tab shows one follows from what is in it
([SCENARIOS.md](SCENARIOS.md#benchmarks-and-duels)).

#### Highscores of scenarios and duels

Duel → Highscores begins with the **Ranking** of all bots over all duels (Elo): every run won gives points, more
against a stronger bot; hover the text for the numbers.

*By scenario* (*By duel*): pick one; its board ranks the bots and versions (pass rate first, then the value: by default
the ticks until a `stop` check held, the median when a test runs several times; lower is better unless the scenario says
otherwise; in a duel, "passed" is "won the duel"), and its history lists every result, newest first. *By bot*: pick a
bot; each test it ran is a row, its newest versions are the columns (of yours the one in its `package.json`
and the git commit, `0.2.0 (abc1234)`; without one, the commit; of a catalogue bot its version), a cell says PASS or FAIL (or passed/runs) and ticks where a value counts. So a change to your bot shows at a
glance. A click on a test or a bot switches between the two. Runs from before results kept the bot show with the name
they kept, but not under *By bot*.

### Bots

![Bots](images/bots.png)

Two groups, each a heading block with one card per bot under it. **My bots** at the top: your own bots, each the folder with its built code and the command that builds it (several
are fine, e.g. two versions to compare); **Test build** builds and counts the modules. Scenarios and benchmarks pick
from them. **Deploy to…** on a bot uploads it to a profile's branch: pick the profile (it starts with one that
suggests this bot, else the sidebar's), then **Deploy…** asks first and says what is replaced; never on its own, also
not on the MMO. Below stands what went up to that profile before: when, which bot and commit, to which branch.
**Back to this one…** uploads that code again, exactly as it went up, whatever your bot's folder has now; the code of the
ten newest uploads is kept.

Below, open-source bots to fetch for scenarios and benchmarks, with where they come from. **Add…** in their heading adds one from a folder, an
npm page, a GitHub repository or a `.tar.gz` address. Fetched bots are checked against their recorded version and
only ever run inside the local server.

### Links and API

*Links* has checked links around Screeps: official pages, wikis, bots, tools, servers and over 40 mods for private
servers. *API* is the game's API
reference, offline, with search (`/`) and the official examples.

### Settings

![Settings](images/settings.png)

- **Profiles:** servers and logins (on a local server, **Log in automatically** needs no password: STILLSUIT sets a random one for the
  profile's player, or makes the player "player"; **Forgot the password? Set a new one** sets one you choose, both through the server's own CLI), the start shard on the MMO and the shard
  colours. **Start over** respawns (everything of yours goes; type RESPAWN to confirm); then place a new first spawn
  from the room view.
- **Servers:** the local servers STILLSUIT runs. Each has its own world and port (the first on 21025, more on
  21045, 21055, …; "bench", the benchmark server, on 21035), so several can run at once, e.g. an empty one for scenarios beside a test world where your bot
  keeps living. Start, stop, **Update** and remove (profiles that use it go with it, after a question; the world is deleted only if you say so). **New server** makes an
  empty one with a profile of the same name; a local profile picks its server in Profiles → Local server. The mods of
  each server stand under its name; for a new one, **Server mods** offers the active ones from the Links tab, older
  ones, and any other by its npm name (they are other people's code, installed at the first start).
  **Snapshots** keeps copies of a server's world (rooms, players, their code and memory; a few hundred KB to some
  MB, the installed server is not in it) next to the server: **Snapshot now** works while it runs (it waits up to 13 seconds for the server to write its world), **Put back**
  stops and starts it. Scenarios use them to put the world back after a run.
  **Import server** reads a screeps-launcher server you set up before (its docker-compose.yml):
  *Take over* makes a profile that keeps using that file as it is (listed under **Taken over** with its path and
  state, start and stop there, **Move in…** to move it in later, and **Remove**, which deletes only the profile); *Move in* copies its world and launcher config
  (without the Steam key) into a new server of STILLSUIT's, with Update and the rest. The old setup is only read and
  stays as a backup; stop it before moving in. Its players come along: **Log in to …** opens the new profile, where
  you log in with the player you had there. Servers with a separate database (MongoDB, Redis) can only be taken
  over.
- **Voice:** the voice rules (see [Voice](#voice)).
- **Rooms:** one table to pin, bookmark or exclude rooms, what the fishbowl looks for, and where the room view
  finds your objects' memory.
- **Tabs:** hide tabs, add web pages as tabs.
- **Appearance:** light or dark, or **Auto** (the default: follows your system's setting and switches along with
  it), and the highlight colour (presets or any colour; in light mode a darker shade is used where it would be hard
  to read). Takes effect at once in every window; the room view stays dark. Also the **shard colours** of your MMO
  profiles (as in Profiles), with ↺ to go back to the colour STILLSUIT picks. **Room data: Tools and Memory**: grey
  like the other cards (the default), colourful (Tools brown, Memory green) or your own two colours; they then get a
  frame and a light tint in the Room data panel and in the room view window, so they are easier to find. **Shipped
  scenarios** (the tag on those that come with STILLSUIT): the same three choices, colourful being violet. **Bots: my bots and open-source bots**: the same again for the two groups in the Bots
  tab (colourful: my bots blue, open-source bots violet); each group's heading block is tinted and each of its bots
  gets an edge in that colour.
- **Export / import:** your settings in one file, to move STILLSUIT to another computer or keep a copy: profiles,
  tabs, room view settings, voice rules, own links, own console commands, scenarios, benchmarks and view choices (appearance among them). Logins (tokens,
  passwords) and the Steam key are not in it: on a new computer, log in to each profile once. Importing shows first
  which settings are new or would be replaced, lets you pick, and keeps a copy of every file it replaces.
- **Diagnostics:** the **Doctor** (checks one profile: Docker, the server, the login, the tick rate and more, each with
  how to fix it), the log file, a summary to copy into a bug report (without logins), and **Report a problem**.
- **About:** the version, the licence and the third-party licences.

## The room view

The room view shows a room live, drawn as in the game's client, with your bot's RoomVisuals on top. It sits in the
Room View tab and also opens as a window of its own (⧉ in its menu, the tray menu, or `F` in the Room View tab), for a
second screen. Its menu (in the Room View tab in the sidebar) has the room with ➜ to jump to another one and ☆ to
bookmark it, then three groups: **Fishbowl** (on/off and what it looks for: balanced, combat, empire, growth, tour or
your own weights), **Navigation** (Jump to, Map, Lock) and **View** (zoom, Visuals, fps).

- **Fishbowl:** picks the room where most is going on (fights, new rooms, events your bot reports)
  and moves on by itself. Choose what it looks for in Settings → Rooms, or switch it off with `A`.
- **Moving around:** the arrow keys or the edge buttons go to the neighbour room; `G` (or ➜) jumps to a room you type; "Jump to"
  lists your rooms, bookmarks and the liveliest rooms; `M` shows a map of the rooms around; `L` stays in this room;
  `B` bookmarks it.
- **Zoom:** `+`, `-` and `0` (whole room), or the mouse wheel; drag to move while zoomed.
- **Tiles:** click a tile to see what is there: owner, hits, store, timers, a creep's body, where a portal leads. The body
  shows as boxes with counts ("work 3", boosted ones with a thicker frame and ★), or, with the small button beside
  it, as the official client draws it: a circle per part in its order, a boosted part with a thick ring, a
  destroyed one hollow.
  A factory shows its level and how long Operate factory still works on it (it makes goods of its level only meanwhile).
  One of your power creeps has **Show powers**, which shows it in the Power creeps tab, marked.
  A clicked creep is followed while it moves. `Esc` closes the panel.
- **Creep personalities:** every creep has a character on its card, made up from its id and body (the same creep
  always the same one): "A curious worker who writes poems about the controller", and what it would say. A
  tombstone gets a short eulogy. **Bios** (or `P`) turns them off and on. Your bot can bring its own texts in a file
  `stillsuit.personalities.json`, for a theme of its own: see [PERSONALITIES.md](PERSONALITIES.md).
- **Acting by hand** (with a login): below what is on a clicked tile, the panel offers what you can do there, as the
  game's client does: place a flag (and change its colours or remove it), place a construction site, remove one, kill
  one of your creeps, destroy one of your structures, activate safe mode, unclaim the room, and, when you have no
  spawn, place your first spawn. Each asks first; destroying and unclaiming need the room name typed. Intents act in
  the next tick. Your flags show in the room view too.
- **Memory:** for your creeps, power creeps, spawns, flags and the room, the panel has **Show memory**: it reads that
  object's Memory (`Memory.creeps[name]` and so on, as the game keeps it) and shows it; **Open in the Memory tab**
  goes there to edit it. Memory is read only on a click, since the MMO allows few memory reads a day. If your bot keeps
  it elsewhere, set the paths in Settings → Rooms → Memory paths (e.g. `c.{name}`, or `structures.{id}` for towers and
  other structures), or let your bot say it ([VOICE.md](VOICE.md#messages-from-your-bot)).
- **The window:** `F` fullscreen; the STILLSUIT button (or `S`) leaves fullscreen and brings the main window back.
- `V` switches your RoomVisuals, `P` the creep personalities, `D` shows the frame rate.
- **Run tick:** while a speedrun, scenario or duel started in the app plays on the server shown, the menu shows the run's
  own tick (as in its log and the highscores) beside the server's game tick, which goes on from run to run.

In the Room View tab, click into the room view first so it gets the keys. Every key also has a button in the view's
menu: in the Room View tab in the sidebar on the right ("Room view"), in the room view window at the top left.

Your bot can steer the fishbowl and speak through STILLSUIT with console lines like
`console.log('@stillsuit ' + JSON.stringify({ type: 'focus', room: 'W7N7', weight: 250 }))`; see the
[VOICE.md](VOICE.md).

## Voice

STILLSUIT can speak important events: attacks, nukes, a new room level, a lost room, console errors, the server
going down, and what your bot asks it to say. During a fight in one of your rooms a *war correspondent* reports
every half minute or so: the attackers' forces, who fell, and the result when it is over. Switch it on or off, test or mute it in the Room View tab's Voice
section: **Off** ends watching (no more notices), the speaker button (🔊/🔇, also *Mute voice* in the tray menu) only silences it, so the
notices still come and are listed, marked *muted*. Which events are spoken is set in voice rules, edited in **Settings → Voice**: the voice and its speed, quiet hours (only urgent rules
speak then), and the rules themselves. Each rule says on which event (and/or which console line, as a pattern) it
speaks, what it says (with placeholders such as `{room}`), its priority, how long repeats are merged and how long it
stays quiet afterwards. **Try it** speaks a rule with sample values; **Test the pattern** shows which recent console
lines it matches (they are kept while voice runs for the profile) or a line you paste. Rules are saved for one
profile or for all; voice that runs uses them at once. More in [VOICE.md](VOICE.md).

**Better voices (Linux):** the system's voices often sound robotic. **Settings → Voice → Better voices (Piper)**
downloads Piper (26 MB) and the voices you pick (English and German, 63 to 114 MB each) into STILLSUIT's own data
folder; nothing is installed on the system, and **Remove all** deletes the folder again. **Listen** plays a sample.
Choose `piper` as speech and one of the downloaded voices; with speech on `auto`, Piper is used once a voice is
downloaded. Each voice shows its licence.

## Updates

STILLSUIT looks for new versions on its releases page. When there is one, the Room View tab says so and shows what is
new; "Install and restart" installs it, "Later" puts it off. Updates are signed: the app installs only
updates signed with the project's key.

## When something does not work

1. **Doctor** (Settings → Diagnostics, pick the profile, "Run checks") checks Docker, the server, the login, the tick rate and more, and says
   how to fix each problem.
2. **Help** (`?`) lists every key and what each tab is for.
3. **Settings → Diagnostics** shows the log file and copies a summary for a bug report. It leaves out your logins.
4. **Status "up", but the console stays at "connecting" and the room view shows nothing new:** the server's HTTP API
   answers, its live connection (websocket) does not. That is the server's side (it happened on the seasonal server
   in December 2026). After 15 s the room view asks the server every few seconds instead (slower, but it moves) and
   says so; the console says so and tries again every 30 s.
5. Report bugs and ideas as [issues](https://github.com/wintermuteXX/stillsuit/issues). **Report a problem…** (in Help
   and in Settings → Diagnostics) opens the bug report form in your browser with the version filled in and copies the
   diagnostics: look them over, then paste them into the form. You need a GitHub account. Security problems please
   privately: **report it privately** beside that button (also in Settings → About) opens GitHub's private report,
   which only the maintainers see; see [SECURITY.md](../SECURITY.md).
