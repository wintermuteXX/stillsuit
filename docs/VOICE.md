# Voice rules and bot messages

STILLSUIT can speak important events, in the app (Control tab) and with `stillsuit watch`. Voice rules say which
events are spoken and how.

## What can be spoken

- game events: `attack`, `nuke`, `rcl`, `room-lost`, `room-gained`;
- the war correspondent: `battle` while a fight in one of your rooms goes on (from the second poll, about every 30 s:
  the attackers' forces, then who fell), `battle-end` with the result when the room is clear, and `scout` for an
  unarmed visitor (once per player and room). The sentence is in `{report}`; also `{owner}`, `{phase}`, `{ours}` and
  `{theirs}` (creeps lost on each side so far, counted from tombstones);
- the server going down and coming back up;
- console errors, and regex matches on console lines;
- events your bot sends itself (below).

## Editing the rules

In the app: **Settings → Voice**. Pick the profile, change the voice, quiet hours and rules, try a rule (it is spoken
with sample values) or test its pattern against recent console lines, then save for that profile alone
(`rules/<profile>.toml`) or for all profiles (`rules.toml`). Voice that runs uses the new rules at once. The app writes
a clean file: a file you wrote by hand is kept once as `<name>.toml.bak`, as its comments are not carried over.

By hand:

```bash
stillsuit rules init
```

writes an editable copy of [rules/default.toml](../rules/default.toml) into the config folder, with every option
explained. `stillsuit rules check` checks your copy; `stillsuit voice test` speaks a test sentence with the profile's
voice settings.

## Voices

Speech runs through the system's own speech tools: speech-dispatcher or espeak-ng on Linux, `say` on macOS, the
Windows voices on Windows. On Linux, **Settings → Voice → Better voices (Piper)** downloads
[Piper](https://github.com/rhasspy/piper) (MIT, release 2023.11.14-2) and voices from
[rhasspy/piper-voices](https://huggingface.co/rhasspy/piper-voices) into `<data>/voices/piper`:

| Voice | Language | Size | Licence |
|---|---|---|---|
| Joe (medium) | English (US) | 63 MB | CC0 |
| Alba (medium) | English (UK) | 63 MB | CC BY 4.0 |
| Cori (medium, high) | English (UK) | 64 / 114 MB | CC BY 4.0 |
| Thorsten (medium, high) | German | 63 / 114 MB | CC0 |
| Kerstin (low) | German | 63 MB | CC0 |

Every file is checked against a SHA-256 recorded in STILLSUIT before it is kept. Nothing is installed on the system:
Piper runs from that folder for each sentence, and the system's player (`pw-play`, `paplay` or `aplay`) plays it.
In the rules, `backend = "piper"` and `voice = "de_DE-thorsten-medium"` pick a voice; `backend = "auto"` uses Piper
once a voice is downloaded. **Remove all** deletes the folder.

## Messages from your bot

Your bot talks to STILLSUIT with console lines that start with `@stillsuit`, followed by JSON:

```js
console.log('@stillsuit ' + JSON.stringify({ type: 'say', text: 'Claimed a new room' }));
console.log('@stillsuit ' + JSON.stringify({ type: 'focus', room: 'W7N7', weight: 250 })); // pulls the fishbowl there
console.log('@stillsuit ' + JSON.stringify({ type: 'rooms', remote: ['W1N2'], operations: ['W5N5'] })); // rooms it works in
console.log('@stillsuit ' + JSON.stringify({ type: 'cpu', rooms: { W1N1: 3.2, W2N2: 7.9 } })); // CPU per room, for the world map
```

| Type | What it does |
|---|---|
| `say` | speaks `text` (if the voice rules let bot events through) |
| `focus` | makes `room` more interesting for the fishbowl (the room view's automatic room choice), by `weight` |
| `rooms` | names the rooms the bot works in besides its own (`remote`, `operations`), so the fishbowl looks there too |
| `cpu` | CPU per room (`rooms`: room name → CPU this tick); the world map's **CPU** layer shows it, smoothed. Every few ticks is enough. |
| `memory` | says where the bot keeps objects' memory, for the room view's **Show memory**: per kind (`creep`, `powerCreep`, `spawn`, `flag`, `room`, `structure`) a path with `{name}`, `{id}`, `{room}`, `{type}`, e.g. `{ type: 'memory', creep: 'c.{name}', structure: 'structures.{id}' }`. Paths set in Settings → Rooms win. |

How the room view and the fishbowl work is in the [user guide](GUIDE.md#the-room-view).
