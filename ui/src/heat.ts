// Traffic on the world map: where creeps go, summed up while rooms are live.
//
// The map channel tells per tick which tiles each player's creeps and structures stand on. A tile counts when a
// player's object arrives on it (it stood elsewhere, or nowhere, the tick before), so standing structures count
// once and moving creeps every step: the sum is traffic. Kept per room for the session.

export class Heat {
  private rooms = new Map<string, { cells: Uint32Array; total: number; max: number }>();
  private last = new Map<string, Set<number>>();

  /** One tick of a room: every player's tiles, as y * 50 + x. The first tick of a room only sets what stood. */
  add(room: string, tiles: Iterable<number>) {
    const now = new Set(tiles);
    const before = this.last.get(room);
    this.last.set(room, now);
    if (!before) return;
    let r = this.rooms.get(room);
    for (const i of now) {
      if (before.has(i) || i < 0 || i >= 2500) continue;
      if (!r) this.rooms.set(room, (r = { cells: new Uint32Array(2500), total: 0, max: 0 }));
      r.cells[i]++;
      r.total++;
      if (r.cells[i] > r.max) r.max = r.cells[i];
    }
  }

  /** A room left the live map: its next tick starts afresh (no arrivals from a stale picture). */
  forget(room: string) {
    this.last.delete(room);
  }

  room(room: string) {
    return this.rooms.get(room);
  }

  /** Every room with its total. */
  totals(): [string, number][] {
    return [...this.rooms].map(([room, r]) => [room, r.total]);
  }

  /** The busiest room's total, to compare rooms by. */
  maxTotal(): number {
    let m = 0;
    for (const r of this.rooms.values()) if (r.total > m) m = r.total;
    return m;
  }

  clear() {
    this.rooms.clear();
    this.last.clear();
  }
}

/** 0 … 1 on a log scale: a busy road should not drown out a path walked now and then. */
export const level = (n: number, max: number) => (n > 0 && max > 0 ? Math.log1p(n) / Math.log1p(max) : 0);

/** Cool to hot: deep blue, through yellow, to red-white. */
export function heatColor(f: number): string {
  const hue = 220 - 220 * Math.min(1, f * 1.15);
  const light = 45 + 20 * f;
  return `hsl(${hue.toFixed(0)} 95% ${light.toFixed(0)}%)`;
}
