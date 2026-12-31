// Placeholders in console commands, filled in when a command runs: the room view's room, the shard, the player, and
// what is on the tile selected in the room view.

/** What the room view shows and has selected (set by the room view in the Room View tab). */
export type ViewContext = {
  room: string;
  shard: string | null;
  /** The player's name. */
  player: string | null;
  tile: { x: number; y: number } | null;
  /** The objects on the selected tile. */
  objects: { type: string; _id?: string; name?: string }[];
};

export const PLACEHOLDERS: { name: string; what: string }[] = [
  { name: 'room', what: 'the room shown in the room view' },
  { name: 'shard', what: 'the shard the command runs on' },
  { name: 'player', what: 'your player name' },
  { name: 'x', what: 'x of the selected tile' },
  { name: 'y', what: 'y of the selected tile' },
  { name: 'pos', what: 'the selected tile as a RoomPosition' },
  { name: 'id', what: 'the id of what is on the selected tile (a creep first, then a structure)' },
  { name: 'creep', what: 'the name of the creep on the selected tile' },
  { name: 'spawn', what: 'the name of the spawn on the selected tile' },
  { name: 'flag', what: 'the name of the flag on the selected tile' },
];
const NAMES = PLACEHOLDERS.map((p) => p.name);
const PATTERN = new RegExp(`<(${NAMES.join('|')})>`, 'g');

const RANK = (t: string) => (t === 'creep' || t === 'powerCreep' ? 0 : t === 'road' || t === 'rampart' || t === 'flag' ? 2 : 1);

function value(name: string, ctx: ViewContext | null, shard: string | null): string | null {
  const tile = ctx?.tile ?? null;
  const on = (type: string) => ctx?.objects.find((o) => o.type === type)?.name ?? null;
  switch (name) {
    case 'room': return ctx?.room || null;
    case 'shard': return shard ?? ctx?.shard ?? null;
    case 'player': return ctx?.player ?? null;
    case 'x': return tile ? String(tile.x) : null;
    case 'y': return tile ? String(tile.y) : null;
    case 'pos': return tile && ctx?.room ? `new RoomPosition(${tile.x}, ${tile.y}, '${ctx.room}')` : null;
    case 'id': {
      const withId = (ctx?.objects ?? []).filter((o) => o._id && !o._id.startsWith('flag:'));
      return [...withId].sort((a, b) => RANK(a.type) - RANK(b.type))[0]?._id ?? null;
    }
    case 'creep': return on('creep') ?? on('powerCreep');
    case 'spawn': return on('spawn');
    case 'flag': return on('flag');
  }
  return null;
}

/** What to select or open for a placeholder that has no value. */
export function hint(name: string): string {
  if (name === 'room') return 'open a room in the room view';
  if (name === 'player') return 'the room view does not know your player yet';
  if (name === 'shard') return 'pick a shard';
  return `select ${name === 'creep' || name === 'spawn' || name === 'flag' ? `a ${name}` : 'a tile'} in the room view`;
}

/** The command with its placeholders filled in, and the placeholders that have no value (then it should not run). */
export function fill(code: string, ctx: ViewContext | null, shard: string | null): { code: string; used: string[]; missing: string[] } {
  const used = new Set<string>();
  const missing = new Set<string>();
  const out = code.replace(PATTERN, (m, name: string) => {
    used.add(name);
    const v = value(name, ctx, shard);
    if (v == null) {
      missing.add(name);
      return m;
    }
    return v;
  });
  return { code: out, used: [...used], missing: [...missing] };
}
