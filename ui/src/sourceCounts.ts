// How many sources each room has, for the world map. The map statistics do not tell, but the live map channel does
// (its key `s`), and sources never change: each room is followed once for a moment, then its count is kept, on the
// official servers on disk (worldmap.rs). That channel does not count as a map request.
import { kindOf, nameOf } from './mapView';

/** How long a batch of rooms may take to answer. */
export const PATIENCE = 12_000;

/** What the name tells on the official servers: highways have none, source keeper rooms and sector centres three. */
export function byName(room: string): number | null {
  const kind = kindOf(room);
  if (!kind) return null;
  return kind.includes('ighway') ? 0 : 3;
}

export class SourceCounts {
  #known = new Map<string, number>();
  #unsaved: Record<string, number> = {};
  /** Did not answer in time: not asked again until the map starts over. */
  #silent = new Set<string>();
  #official: boolean;
  #save: (counts: Record<string, number>) => void;

  constructor(official: boolean, save: (counts: Record<string, number>) => void) {
    this.#official = official;
    this.#save = save;
  }

  /** What was kept from before; what was learnt meanwhile stays. */
  kept(counts: Record<string, number>) {
    for (const [room, n] of Object.entries(counts)) if (!this.#known.has(room)) this.#known.set(room, n);
  }

  of(room: string): number | undefined {
    return this.#known.get(room) ?? (this.#official ? byName(room) ?? undefined : undefined);
  }

  learn(room: string, n: number) {
    if (this.#known.get(room) === n) return;
    this.#known.set(room, n);
    // A room without any is odd enough to look again next time.
    if (n > 0) this.#unsaved[room] = n;
  }

  /** The next rooms to ask for: of `rooms`, in their order, those not known. */
  next(rooms: string[], most: number): string[] {
    return rooms.filter((r) => this.of(r) == null && !this.#silent.has(r)).slice(0, most);
  }

  giveUp(rooms: string[]) {
    for (const r of rooms) if (this.of(r) == null) this.#silent.add(r);
  }

  flush() {
    if (!Object.keys(this.#unsaved).length) return;
    this.#save(this.#unsaved);
    this.#unsaved = {};
  }
}

/** The rooms of a view, the ones in its middle first. */
export function fromTheMiddle(v: { x0: number; y0: number; x1: number; y1: number }): string[] {
  const cx = (v.x0 + v.x1 - 1) / 2;
  const cy = (v.y0 + v.y1 - 1) / 2;
  const out: { room: string; d: number }[] = [];
  for (let y = v.y0; y < v.y1; y++) for (let x = v.x0; x < v.x1; x++) out.push({ room: nameOf(x, y), d: Math.max(Math.abs(x - cx), Math.abs(y - cy)) });
  return out.sort((a, b) => a.d - b.d).map((o) => o.room);
}
