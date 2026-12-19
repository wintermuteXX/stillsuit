// Ambient mode of the world map: a slow camera tour for a second screen. It flies from stop to stop (your rooms,
// the busiest rooms of the session, and at once to a room where something happens), zooms out on the way when the
// stops are far apart, and drifts slowly while it rests. Pure functions here; the map drives them.

export type View = { cx: number; cy: number; size: number };

/** Smooth start and stop. */
export const ease = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);

/**
 * The camera at `t` (0..1) on the way from `a` to `b`: the centre moves with the eased time, the zoom in log space
 * and, between far stops, out to `mid` (pixels per room) halfway, so the way between is seen.
 */
export function between(a: View, b: View, t: number, mid: number): View {
  const e = ease(Math.min(1, Math.max(0, t)));
  const la = Math.log(a.size);
  const lb = Math.log(b.size);
  const dip = Math.max(0, Math.min(la, lb) - Math.log(mid));
  const ls = la + (lb - la) * e - dip * Math.sin(Math.PI * e);
  return { cx: a.cx + (b.cx - a.cx) * e, cy: a.cy + (b.cy - a.cy) * e, size: Math.exp(ls) };
}

/** How far to zoom out between two stops `dist` rooms apart, for a screen `screen` pixels across. */
export function midSize(dist: number, screen: number, close: number, min: number): number {
  return Math.max(min, Math.min(close, screen / (dist + 2)));
}

/** The flight takes longer for far stops: 2.5 s next door, up to 7 s across the map. */
export const flightMs = (dist: number) => Math.round(2500 + Math.min(4500, Math.log2(1 + dist) * 900));

/**
 * The stops of one round: your rooms, then the busiest other rooms (by traffic), at most `max`, without repeats.
 * Your rooms in a fixed order, so a round is easy to follow; a room just shown goes to the end.
 */
export function stops(own: string[], busy: [string, number][], max: number, last?: string): string[] {
  const out: string[] = [];
  for (const r of own) if (!out.includes(r)) out.push(r);
  for (const [r] of [...busy].sort((a, b) => b[1] - a[1]).slice(0, 4)) if (!out.includes(r)) out.push(r);
  const list = out.slice(0, max);
  if (last && list.length > 1 && list[0] === last) list.push(list.shift()!);
  return list;
}
