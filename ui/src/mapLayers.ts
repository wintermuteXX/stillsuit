// What the world map shows besides the rooms themselves; each part can be switched off (MapLayers.svelte).

export type Part =
  | 'owners' | 'badges' | 'levels' | 'zones'
  | 'minerals' | 'mineralColors' | 'sources' | 'exits' | 'names'
  | 'units' | 'roads' | 'places' | 'traffic'
  | 'terrain' | 'grid';
export type Shows = Record<Part, boolean>;

export const GROUPS: { title: string; parts: { part: Part; label: string; hint: string }[] }[] = [
  { title: 'Players', parts: [
    { part: 'owners', label: 'Owners', hint: 'Rooms in the colour of who owns or reserves them' },
    { part: 'badges', label: 'Player badges', hint: 'In the corner of the room, when zoomed in' },
    { part: 'levels', label: 'Room levels', hint: 'The controller level in the middle of the room' },
    { part: 'zones', label: 'Novice and respawn zones', hint: 'Green and blue rooms without an owner' },
  ] },
  { title: 'Rooms', parts: [
    { part: 'exits', label: 'Connections', hint: 'A stroke between two rooms you can walk between' },
    { part: 'minerals', label: 'Minerals', hint: 'The letter in the corner, when zoomed in; the mineral itself in live rooms' },
    { part: 'mineralColors', label: 'Colour by mineral', hint: 'Whole rooms in the colour of their mineral, stronger when denser; owners are only frames' },
    { part: 'names', label: 'Room names', hint: 'When zoomed in' },
  ] },
  { title: 'Live, when zoomed in', parts: [
    { part: 'sources', label: 'Sources', hint: 'The yellow dots' },
    { part: 'units', label: 'Creeps and structures', hint: "Dots in their player's colour, close in every one in its shape" },
    { part: 'roads', label: 'Roads and walls', hint: 'Built walls, not the terrain' },
    { part: 'places', label: 'Controllers, portals, keepers', hint: 'Also power banks, deposits and invader cores' },
    { part: 'traffic', label: 'Traffic', hint: 'Where creeps went while the rooms were live, from blue (rarely) to red (often)' },
  ] },
  { title: 'Background', parts: [
    { part: 'terrain', label: 'Terrain', hint: 'Walls and swamps' },
    { part: 'grid', label: 'Room borders', hint: 'Thin lines between the rooms' },
  ] },
];

export const DEFAULT_SHOWS: Shows = {
  owners: true, badges: true, levels: true, zones: true,
  exits: true, minerals: true, mineralColors: false, names: false,
  sources: true, units: true, roads: true, places: true, traffic: false,
  terrain: true, grid: true,
};

/** What was kept: `saved` from this version, else `old`, the one layer earlier versions had. */
export function readShows(saved: string | null, old: string | null): Shows {
  const out = { ...DEFAULT_SHOWS };
  try {
    const kept: unknown = JSON.parse(saved ?? 'null');
    if (kept && typeof kept === 'object') {
      for (const k of Object.keys(out) as Part[]) {
        const v = (kept as Record<string, unknown>)[k];
        if (typeof v === 'boolean') out[k] = v;
      }
      return out;
    }
  } catch {
    // Not readable: the usual ones.
  }
  if (old === 'minerals') out.mineralColors = true;
  if (old === 'traffic') out.traffic = true;
  return out;
}

export const isDefault = (s: Shows) => (Object.keys(DEFAULT_SHOWS) as Part[]).every((k) => s[k] === DEFAULT_SHOWS[k]);

/** The part an object of a live room belongs to. */
export function partOf(type: string): Part {
  switch (type) {
    case 'source': return 'sources';
    case 'mineral': return 'minerals';
    case 'road': case 'constructedWall': return 'roads';
    case 'controller': case 'keeperLair': case 'portal': case 'powerBank': case 'deposit': case 'invaderCore': return 'places';
    default: return 'units';
  }
}
