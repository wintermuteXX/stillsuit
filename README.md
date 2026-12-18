# STILLSUIT

**S**creeps **T**elemetry, **I**nsights, **L**ogs, **L**auncher, **S**pectator, **U**nattended **I**ntegration **T**esting.

A desktop companion for [Screeps](https://screeps.com) players, for Linux, Windows and macOS. It shows your bot live,
records how it does over time, and runs a private test server for scenarios and benchmarks. It never plays on its
own: your bot does that. What you do by hand, like a trade or a flag, you see and confirm first.

It works with **the official MMO**, **the seasonal server**, **any private server**, and **a local test server** it
sets up for you.

**[⬇ Download the newest version](https://github.com/wintermuteXX/stillsuit/releases/latest)** for Linux, Windows
and macOS. Which file to take: [Install](#install). Once installed, STILLSUIT offers its updates itself.

![The world map](docs/images/world-map.png)

![The room view in the Control tab, with a factory selected](docs/images/room-view.png)

## What it does

- **Room view** with the *fishbowl*, which picks the liveliest room by itself; move around with the
  keyboard, look at any object, and act by hand: flags, construction sites, safe mode, killing a creep, destroying a
  structure, giving up a room, placing the first spawn.
- **Voice:** STILLSUIT talks to you. It says out loud when you are attacked, a nuke is coming, a room is lost or
  your code throws errors, and whatever your bot asks it to say, so you can follow your colony without looking.
  The speech runs on your own computer (the system's voices or Piper); your rules say what is spoken and when.
- **Tests:** scenarios (test situations on the local server), benchmarks (how fast a bot reaches a goal on a
  separate server), duels of two bots, and their results: each bot over its versions, and a board and history
  for every test.
- **Bots:** open-source bots to fetch for scenarios and benchmarks; they only ever run inside the local server.
- **Control:** status tiles, the live console, starting, stopping and updating the local server.
- **Empire** and **Power creeps:** all your rooms and power creeps across the shards at a glance.
- **World map:** who owns which room, minerals, player badges, sources, ranks; double-click opens the room.
- **Stats:** the official server's statistics per room, and what STILLSUIT records over time (CPU, memory, GCL,
  storage). **Memory:** your bot's Memory and segments, searchable and editable (each write is shown first).
- **Market:** prices, history and your orders; buy, sell and place or change orders, with the costs shown first.
- **Rankings:** the MMO's leaderboards, with your place by season.
- **Doctor** (Settings → Diagnostics): checks everything for a profile and says how to fix it.
- Plus a request brake that keeps it gentle with the official server, updates from GitHub (it asks first), and
  the `stillsuit` command line.

| | |
|---|---|
| ![Empire](docs/images/empire.png) | ![Market](docs/images/market.png) |
| ![Stats](docs/images/stats.png) | ![Scenarios](docs/images/scenarios.png) |

## Install

Installers for Linux, Windows and macOS are on the [releases page](https://github.com/wintermuteXX/stillsuit/releases);
the [user guide](docs/GUIDE.md#install) says which file to take and what else you may need (Docker for the local test
server, for example). To build it yourself, see [DEVELOPMENT.md](DEVELOPMENT.md#building-and-running).

STILLSUIT is used and tested on Linux. Windows and macOS have hardly been tried yet; reports from there are
especially welcome: **Report a problem…** in the app's Help opens the bug form on GitHub. What is worth trying is in
[docs/TESTING.md](docs/TESTING.md).

**Your data:** STILLSUIT sends nothing about you to its makers or anyone else; there is no tracking. It talks to the
servers of your profiles, to GitHub for updates, to npm once a day for the newest private server version (only
when a private server is shown), and to official Screeps pages for the world map's terrain pictures
and the API examples. Piper voices, open-source bots and Docker are downloaded only when you ask for them. Logins stay
in your system's keychain; what STILLSUIT records stays on your computer. ("Telemetry" in the name is about your bot,
shown to you.)

On the first start a setup wizard asks what to connect: the local test server, another private server, or the MMO.

## Documentation

| For | Read |
|---|---|
| Using the app: install, first start, every tab, the room view | [docs/GUIDE.md](docs/GUIDE.md) |
| Testing it: what to try, what it does with your account, how to report | [docs/TESTING.md](docs/TESTING.md) |
| The command line and profiles | [docs/CLI.md](docs/CLI.md) |
| Voice rules and messages from your bot (`@stillsuit`) | [docs/VOICE.md](docs/VOICE.md) |
| Writing and running test scenarios | [docs/SCENARIOS.md](docs/SCENARIOS.md) |
| What changed in each version | [CHANGELOG.md](CHANGELOG.md) |
| Reporting bugs, ideas, pull requests | [CONTRIBUTING.md](CONTRIBUTING.md) |
| Building from source, tests, releases | [DEVELOPMENT.md](DEVELOPMENT.md) |
| Why things are the way they are | [DESIGN.md](DESIGN.md) |
| What was done when | [JOURNAL.md](JOURNAL.md) |
| Security problems | [SECURITY.md](SECURITY.md) |
| The first room view prototype | [prototype/README.md](prototype/README.md) |

## Licence

STILLSUIT is under the [MIT licence](LICENSE). It ships libraries of other people, each under its own licence; their
texts are in [ui/public/THIRD_PARTY_LICENSES.txt](ui/public/THIRD_PARTY_LICENSES.txt) and in the app under
Settings → About. Open-source bots, resource icons, API examples and Piper voices are not shipped: STILLSUIT fetches
them from their sources when you ask.

STILLSUIT is not an official Screeps product and is not affiliated with or endorsed by the makers of Screeps.
Screeps is a trademark of its owners.
