// The numbers behind the Room View tab's status tiles (StatusTiles.svelte).

/** Shorter bars would jump too much on fast local servers. */
const MIN_BAR = 1000;

/** How many ticks one bar of the request graph stands for, and how long that is (ms). */
export function barOf(tickMs: number | null | undefined): { ticks: number | null; ms: number } {
  if (!tickMs || tickMs <= 0) return { ticks: null, ms: 3000 };
  const ticks = Math.max(1, Math.ceil(MIN_BAR / tickMs));
  return { ticks, ms: ticks * tickMs };
}

/** Requests per bar, the running one last. Bars sit on a fixed grid of time, so they move on without changing. */
export function bars(ages: number[], barMs: number, n: number, now: number): number[] {
  const out = new Array<number>(n).fill(0);
  const last = Math.floor(now / barMs);
  for (const a of ages) {
    const i = n - 1 - (last - Math.floor((now - a) / barMs));
    if (i >= 0 && i < n) out[i]++;
  }
  return out;
}

export const lastMinute = (ages: number[]) => ages.filter((a) => a < 60_000).length;

/** 723 ms, 4.2 s */
export const fmtTick = (ms: number | null | undefined) => (ms == null ? '—' : ms >= 1000 ? `${(ms / 1000).toFixed(1)} s` : `${Math.round(ms)} ms`);

export const fmtKb = (bytes: number) => `${(bytes / 1024).toFixed(1)} KB`;

/** 950, 12.3K, 4.56M */
export function fmtBig(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(2)}G`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(2)}M`;
  if (n >= 1e4) return `${(n / 1e3).toFixed(1)}K`;
  return Math.round(n).toLocaleString('en');
}

/** `/api/game/map-stats` → `map-stats`. */
export const shortEndpoint = (e: string) => e.replace(/^(\/season|\/ptr)?\/api\//, '').replace(/^game\//, '');

/** Time to the next level at the speed measured so far; null while there is too little to go by. */
export function eta(first: { at: number; points: number } | null, now: number, points: number | null | undefined, missing: number | null | undefined): number | null {
  if (!first || points == null || missing == null) return null;
  const took = now - first.at;
  const gained = points - first.points;
  if (took < 10 * 60_000 || gained <= 0) return null;
  return (missing / gained) * took;
}

export function fmtSpan(ms: number): string {
  const h = ms / 3_600_000;
  if (h < 1) return `${Math.max(1, Math.round(h * 60))} min`;
  if (h < 48) return `${Math.round(h)} h`;
  return `${Math.round(h / 24)} days`;
}
