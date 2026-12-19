# Creep personalities from your bot

The room view gives every creep a made-up character on its card ("A curious worker who writes poems about the
controller") and a tombstone a short eulogy. The texts are picked from the creep's id, so a creep keeps its character
for life, and from its body, which decides its role. **Bios** in the room view's View group (or `P`) turns them on or off.

Your bot can bring its own texts: put a file **`stillsuit.personalities.json`** in your bot's code folder (the one
in Bots → My bots) or anywhere above it up to the root of its git repository. The repository root is the usual
place, so the file is not uploaded with the code. Without the file, STILLSUIT's own texts are used.

Which bot plays on a profile: the bot the profile names for deploys; else the bot STILLSUIT last uploaded to that
profile (if that was a bot from the catalogue, such as TooAngel, the built-in texts are used); else, if you have only
one bot, that one. The file is read when the room view switches to a profile; after changing it, switch profiles
or restart the room view.

## Format

```json
{
  "replace": true,
  "jobs": { "miner": "spice harvester", "hauler": "water carrier" },
  "temper": { "any": ["stoic", "sand-weathered"], "miner": ["spice-drunk"] },
  "passion": { "any": ["never wastes a drop of water"], "hauler": ["carries energy like sacred water"] },
  "says": { "any": ["\"Walk without rhythm.\""] },
  "eulogy": ["Its water returns to the tribe."],
  "bio": "{A} {temper} {job} who {passion}.",
  "epitaph": "Here the sand keeps {name}, {a} {job}.",
  "carried": "Its last {amount} energy was given back to the tribe."
}
```

Every key is optional.

| Key | What it is |
|---|---|
| `replace` | `true`: only your texts are used where you have them. `false` or missing: yours are added to STILLSUIT's. Without an `any` list, STILLSUIT's general texts stay, so every role has something. |
| `jobs` | The word for each role. Roles: `miner` (WORK, at most one CARRY), `worker` (WORK and CARRY), `hauler` (CARRY), `fighter` (ATTACK or RANGED_ATTACK), `healer` (more HEAL than attack parts), `claimer` (CLAIM), `scout` (one or two MOVE parts), `creep` (anything else). |
| `temper`, `passion`, `says` | Lists of texts per role, plus `any` for all roles. A creep picks from its role's list and `any` together. |
| `eulogy` | Last lines for tombstones. |
| `bio` | The sentence on a creep's card. |
| `epitaph` | The first sentence on a tombstone's card. |
| `carried` | Added to the tombstone's sentence when the creep still carried something. |

The templates (`bio`, `epitaph`, `carried`) can use these placeholders:

- `{temper}`, `{passion}` and `{job}` in `bio`.
- `{name}` (the dead creep's name), `{job}` and `{amount}` (what it carried) in `epitaph` and `carried`.
- `{A}` and `{a}`: "A" or "An" (or "a" or "an"), whichever fits the next word.

A broken file shows an error in the room view, and the built-in texts are used. The file may be at most 256 KB.
