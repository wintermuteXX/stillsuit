# Testing STILLSUIT

Thanks for trying STILLSUIT. This page says what to install, what is worth trying, what STILLSUIT does with your
account, and how to tell us what you found. The [user guide](GUIDE.md) explains every tab.

## Install

Take the newest release from the [releases page](https://github.com/wintermuteXX/stillsuit/releases) and follow
[Install](GUIDE.md#install) for your system. The installers are not code-signed yet, so Windows and macOS warn the
first time; the guide says how to open it anyway.

STILLSUIT is used and tested on **Linux**. **Windows and macOS have hardly been tried**: if you are on one of them,
your report is the most useful one, even if all you can say is that it starts.

## What it does with your account

- It **reads**: the console, your rooms, memory, market, rankings, the world map. On the MMO it keeps under the
  server's request limits by itself (Settings → Diagnostics shows how many requests it made). It shares those limits
  with your other tools that use the same token.
- It **writes only when you do something by hand**. A console command runs when you run it, as in the game's
  console. Everything else is shown and confirmed first: placing or removing a flag or construction site, killing a
  creep, destroying a structure, safe mode, unclaiming (type the room name), a market trade or order, editing memory,
  respawning (type RESPAWN). It never plays on its own.
- Your **login** (token or password) stays in your system's keychain and goes only to the server of its profile.
- It sends **nothing about you** anywhere else; see "Your data" in the [README](../README.md#install).

If you want to be careful, start with a private server, or give STILLSUIT its own MMO token with limited access (on
screeps.com: Account → Auth tokens); what the token does not allow then fails with a message.

## What is worth trying

Anything you would use. If you want a list:

1. **First start:** the setup wizard with an MMO profile (token) or a private server.
2. **Room View tab:** the room view (does it draw the room? moving around, zoom, clicking a tile and what the panel
   shows), the console (your bot's output, running a command, the Commands panel with history and placeholders such
   as `<room>`), voice (switch it on, Test).
3. **Room view window:** ⧉ in the room view's menu; fullscreen; the fishbowl picking rooms by itself.
4. **Empire, Power creeps, World map, Stats, Memory, Market, Rankings:** do they show your account correctly?
5. **Settings:** profiles, tabs, voice rules, export and import of settings.
6. **Tray:** closing the window keeps STILLSUIT in the tray; the tray menu; quitting.
7. **Updates:** when a newer version comes out, STILLSUIT offers it in the Room View tab. Does installing it work?
8. **Local test server** (needs Docker and a Steam key): the wizard's local server, a scenario, a benchmark.

Especially wanted from Windows and macOS: does the room view draw (it needs WebGL), does the login stay after a
restart (keychain), does the tray work, does voice speak.

## Telling us

- **A bug:** Help (`?`) → **Report a problem…**. It opens the bug form on GitHub with your version filled in and
  copies the diagnostics; look them over (they name your profiles, servers and possibly rooms), then paste them.
  You need a GitHub account. Screenshots help a lot.
- **An idea or a wish:** a [feature request](https://github.com/wintermuteXX/stillsuit/issues/new?template=feature_request.yml).
- **A security problem:** please not in public. Use **report it privately** next to Report a problem, or see
  [SECURITY.md](../SECURITY.md).
- **"It works on my system"** is worth saying too: a comment on the pinned testing issue with your system and what
  you tried.
