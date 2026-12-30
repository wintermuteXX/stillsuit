/** An object of the room as the server sends it. */
export type Obj = { _id: string; type: string; x: number; y: number; room: string; [k: string]: unknown };
export type Users = Record<string, { _id?: string; username?: string; color?: string; [k: string]: unknown }>;
export type RoomUpdate = { room: string; objects: Obj[]; users: Users; game_time: number | null; run_start?: number | null; visual?: string };

/** What the tile panel's parts (tools, memory) read of the room view. */
export type Tile = {
  selected: () => { x: number; y: number } | null;
  /** The room at the last tick. */
  state: () => RoomUpdate | null;
  /** Whose room it is acted on; none without a player. */
  actor: () => { profile: string; shard: string | null; player: string; room: string } | null;
  toast: (text: string) => void;
  /** Listens until the room view goes. */
  on: (t: EventTarget, type: string, fn: (e: any) => void) => void;
};

export type RoomChange = { profile: string; room: string; reason: string };

/** A room of the small map. */
export type MapCell = {
  room: string; exists: boolean | null; owner: string | null; level: number | null; own: boolean;
  current: boolean; pinned: boolean; excluded: boolean; bookmarked: boolean; score: number;
};
