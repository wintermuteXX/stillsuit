# Voice rules and bot messages

STILLSUIT can speak important events, in the app (Control tab) and with `stillsuit watch`. Voice rules say which
events are spoken and how.

## What can be spoken

- game events: `attack`, `nuke`, `rcl`, `room-lost`, `room-gained`;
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

## Messages from your bot

Your bot talks to STILLSUIT with console lines that start with `@stillsuit`, followed by JSON:

```js
console.log('@stillsuit ' + JSON.stringify({ type: 'say', text: 'Claimed a new room' }));
console.log('@stillsuit ' + JSON.stringify({ type: 'focus', room: 'W7N7', weight: 250 })); // pulls the autopilot there
console.log('@stillsuit ' + JSON.stringify({ type: 'rooms', remote: ['W1N2'], operations: ['W5N5'] })); // rooms it works in
```

| Type | What it does |
|---|---|
| `say` | speaks `text` (if the voice rules let bot events through) |
| `focus` | makes `room` more interesting for the room view's autopilot (the fishbowl), by `weight` |
| `rooms` | names the rooms the bot works in besides its own (`remote`, `operations`), so the autopilot looks there too |
| `memory` | says where the bot keeps objects' memory, for the room view's **Show memory**: per kind (`creep`, `powerCreep`, `spawn`, `flag`, `room`, `structure`) a path with `{name}`, `{id}`, `{room}`, `{type}`, e.g. `{ type: 'memory', creep: 'c.{name}', structure: 'structures.{id}' }`. Paths set in Settings → Rooms win. |

How the room view and its autopilot work is in the [user guide](GUIDE.md#the-room-view).
