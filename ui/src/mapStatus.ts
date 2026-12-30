// The yellow messages over the world map while its cache fills (WorldMap.svelte).

/** Pictures being loaded: counts from the first one wanted until all of them are there, then starts afresh. */
export class Batch {
  total = 0;
  done = 0;
  add() {
    if (this.done >= this.total) this.total = this.done = 0;
    this.total++;
  }
  finish() {
    this.done++;
  }
  clear() {
    this.total = this.done = 0;
  }
  get left() {
    return Math.max(0, this.total - this.done);
  }
}

export type Step = { text: string; done: number; total: number };
export type Loading = {
  /** The world's size and the player's rooms are still being asked for. */
  opening: boolean;
  blocks: { done: number; total: number };
  terrain: { done: number; total: number };
  badges: { done: number; total: number };
  /** An official server: its limits slow the badges down, and all of it is kept on disk. */
  official: boolean;
};

/** What is still being loaded, in the order it matters to the player. */
export function steps(l: Loading): Step[] {
  if (l.opening) return [{ text: "Asking for the world's size and your rooms", done: 0, total: 0 }];
  const out: Step[] = [];
  const open = (b: { done: number; total: number }) => b.done < b.total;
  if (open(l.blocks)) out.push({ text: 'Reading who owns the rooms', ...l.blocks });
  if (open(l.terrain)) out.push({ text: l.official ? 'Loading terrain pictures' : 'Drawing the terrain', ...l.terrain });
  if (open(l.badges)) out.push({ text: l.official ? "Loading player badges, slowly because of the server's limit" : 'Loading player badges', ...l.badges });
  return out;
}

/** The time in "…the server's limit is used up; allowed again at 14:05:09" (ratelimit.rs), without the seconds. */
export function limitUntil(error: string): string | null {
  return /limit is used up; allowed again at (\d{1,2}:\d{2})/.exec(error)?.[1] ?? null;
}

/** A limit goes by itself; any other error is a real one. */
export const isLimit = (error: string) => limitUntil(error) != null || /too many requests|requests a minute/.test(error);

export function limitText(error: string): string {
  const t = limitUntil(error);
  return t ? `The server's limit for map requests is used up. The map goes on by itself at ${t}.` : 'Too many requests at the moment. The map goes on by itself in a minute.';
}

/** "just now", "12 min ago", "3 h ago", "2 days ago" */
export function ago(ms: number): string {
  const min = Math.floor(ms / 60_000);
  if (min < 1) return 'just now';
  if (min < 60) return `${min} min ago`;
  if (min < 48 * 60) return `${Math.floor(min / 60)} h ago`;
  return `${Math.floor(min / 1440)} days ago`;
}
