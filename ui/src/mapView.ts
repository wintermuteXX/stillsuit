// The world map's basics: what a room is called and where it lies, how close is how close, what the app tells of it.

export type MapRoom = {
  room: string; exists: boolean; owner: string | null; level: number | null; novice: boolean; respawn: boolean;
  zone_until: number | null; sign: string | null; sign_by: string | null; power_enabled: boolean;
  mineral: string | null; density: number | null;
};
export type Facts = { sources: number; controller: boolean; keeper_lairs: number; portals: number };
export type Ranks = { season: string; world: number | null; power: number | null };
export type Info = { shard: string | null; width: number; height: number; username: string; user_id: string; own: string[] };
/** What shows besides terrain. */
export type Layer = 'owners' | 'minerals' | 'traffic';
/** User id (or a fixed key, see mapDraw.ts) → the tiles it is on. */
export type Layers = Record<string, [number, number][]>;

/** Pixels per room: the farthest and the closest view. */
export const MIN_SIZE = 4;
export const MAX_SIZE = 1200;
/** Pixels per room from which the rooms in view are shown live, and how many at most. */
export const LIVE_SIZE = 80;
export const LIVE_ROOMS = 256;
/** Pixels per room from which every object is drawn in its own shape, and how many rooms at most. */
export const DETAIL_ROOM_SIZE = 300;
export const DETAIL_ROOMS = 36;
/** Pixels per room from which the terrain is drawn tile by tile (the pictures are 150 × 150). */
export const DETAIL_SIZE = 150;

/** The NPC that holds rooms with its strongholds and cores; always red on the map. */
export const INVADER = 'Invader';
export const INVADER_RED = '#e53935';

// Room names ↔ coordinates (W0 is x = -1, E0 is x = 0; N0 is y = -1, S0 is y = 0).
export function parseRoom(name: string): { x: number; y: number } | null {
  const m = /^([WE])(\d+)([NS])(\d+)$/.exec(name.trim().toUpperCase());
  if (!m) return null;
  const x = m[1] === 'W' ? -Number(m[2]) - 1 : Number(m[2]);
  const y = m[3] === 'N' ? -Number(m[4]) - 1 : Number(m[4]);
  return { x, y };
}
export const nameOf = (x: number, y: number) => `${x < 0 ? `W${-x - 1}` : `E${x}`}${y < 0 ? `N${-y - 1}` : `S${y}`}`;
/** Highway, source keeper room or sector centre, from the name (sectors are 10 × 10 rooms). */
export function kindOf(name: string): string | null {
  const m = /^[WE](\d+)[NS](\d+)$/.exec(name);
  if (!m) return null;
  const a = Number(m[1]) % 10;
  const b = Number(m[2]) % 10;
  if (a === 0 && b === 0) return 'Crossroads (highway)';
  if (a === 0 || b === 0) return 'Highway';
  if (a === 5 && b === 5) return 'Sector centre';
  if (a >= 4 && a <= 6 && b >= 4 && b <= 6) return 'Source keeper room';
  return null;
}
