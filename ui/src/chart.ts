// The arithmetic of the line charts (LineChart.svelte), apart from the drawing: round steps on both axes, soft
// curves, and what the Stats tab marks in them.

export type Point = [number, number];
export type Range = { from: number; to: number };
export type Marker = { t: number; kind: string; text: string };

/** Colours for lines told apart by colour only, in a fixed order; readable on dark and light panels. */
export const LINE_COLORS = ['#00a3bd', '#c98500', '#d55181', '#3f9b3f', '#9085e9', '#d95926', '#3987e5', '#e66767'];

/** Round values from about `lo` to `hi`, `count` or so of them, all within the range. */
export function niceTicks(lo: number, hi: number, count = 4): number[] {
  if (!(hi > lo)) return [lo];
  const raw = (hi - lo) / count;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].find((s) => s * mag >= raw * 0.999)! * mag;
  const out: number[] = [];
  for (let i = Math.ceil(lo / step - 1e-9); i * step <= hi + step * 1e-9; i++) out.push(+(i * step).toPrecision(12));
  return out;
}

/** The value axis for these values: a little air around them, or from 0. */
export function valueRange(values: number[], zero = false): { lo: number; hi: number } {
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of values) {
    if (v < lo) lo = v;
    if (v > hi) hi = v;
  }
  if (!(hi >= lo)) return { lo: 0, hi: 1 };
  if (zero) lo = Math.min(0, lo);
  if (hi === lo) return { lo: zero || lo === 0 ? lo : lo - Math.abs(lo) * 0.05, hi: hi + (Math.abs(hi) * 0.05 || 1) };
  const air = (hi - lo) * 0.06;
  // Air never makes values that are never negative look as if they could be.
  return { lo: zero || (lo >= 0 && lo < air) ? Math.min(lo, 0) : lo - air, hi: hi + air };
}

const STEPS = [60, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200, 86400, 2 * 86400, 3 * 86400, 7 * 86400];

/** Round times (local clock) for the time axis, at most `most`. */
export function timeTicks(from: number, to: number, most = 6): number[] {
  const step = STEPS.find((s) => (to - from) / s <= most) ?? Math.ceil((to - from) / most / 86400) * 86400;
  const out: number[] = [];
  const d = new Date(from * 1000);
  d.setHours(0, 0, 0, 0);
  if (step >= 86400) {
    // By calendar days, so a clock change does not move them off midnight.
    for (; d.getTime() / 1000 <= to; d.setDate(d.getDate() + step / 86400)) if (d.getTime() / 1000 >= from) out.push(d.getTime() / 1000);
    return out;
  }
  const midnight = d.getTime() / 1000;
  for (let t = midnight + Math.ceil((from - midnight) / step) * step; t <= to; t += step) out.push(t);
  return out;
}

/**
 * The lines' pieces: split where the time between two points is longer than `gap` (nothing was recorded), and at
 * `breaks`.
 */
export function pieces(points: Point[], gap: number, breaks: number[] = []): Point[][] {
  const out: Point[][] = [];
  points.forEach((p, i) => {
    if (i === 0 || p[0] - points[i - 1][0] > gap || breaks.some((b) => b > points[i - 1][0] && b < p[0])) out.push([]);
    out[out.length - 1].push(p);
  });
  return out;
}

/** A soft curve through points in pixels that never swings past their values (monotone cubic). */
export function curve(p: Point[]): string {
  const f = (v: number) => v.toFixed(1);
  if (!p.length) return '';
  let d = `M${f(p[0][0])},${f(p[0][1])}`;
  if (p.length === 1) return d + 'h0.01';
  const slope = p.slice(1).map((b, i) => (b[1] - p[i][1]) / (b[0] - p[i][0] || 1));
  const tangent = p.map((_, i) => {
    if (i === 0) return slope[0];
    if (i === p.length - 1) return slope[i - 1];
    const [a, b] = [slope[i - 1], slope[i]];
    return a * b <= 0 ? 0 : (2 * a * b) / (a + b);
  });
  for (let i = 1; i < p.length; i++) {
    const h = (p[i][0] - p[i - 1][0]) / 3;
    d += `C${f(p[i - 1][0] + h)},${f(p[i - 1][1] + tangent[i - 1] * h)} ${f(p[i][0] - h)},${f(p[i][1] - tangent[i] * h)} ${f(p[i][0])},${f(p[i][1])}`;
  }
  return d;
}

/** The average of the hour before each point, for values that are all or nothing at each look (a spawn is busy or
 *  not). After a break it begins once half an hour is there: a few looks are no average. */
export function hourAverage(points: Point[]): Point[] {
  const out: Point[] = [];
  let start = 0;
  let sum = 0;
  let begin = 0;
  points.forEach(([t, v], i) => {
    const before = i ? t - points[i - 1][0] : Infinity;
    if (before > 2 * 3600) begin = t;
    sum += v;
    while (points[start][0] < t - 3600) sum -= points[start++][1];
    // Older points are hourly averages already.
    if (t - begin >= 1800 || (i + 1 < points.length && points[i + 1][0] - t >= 3000)) out.push([t, sum / (i - start + 1)]);
  });
  return out;
}

/** The point nearest in time; points are in order of time. */
export function nearest(points: Point[], t: number): Point | undefined {
  let lo = 0;
  let hi = points.length - 1;
  if (hi < 0) return undefined;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (points[mid][0] < t) lo = mid;
    else hi = mid;
  }
  return Math.abs(points[lo][0] - t) <= Math.abs(points[hi][0] - t) ? points[lo] : points[hi];
}

/** The part of a line in view, with its neighbours outside, so it runs to the edges. */
export function inView(points: Point[], v: Range): Point[] {
  let a = points.findIndex((p) => p[0] >= v.from);
  if (a < 0) a = points.length;
  let b = points.length;
  while (b > a && points[b - 1][0] > v.to) b--;
  return points.slice(Math.max(0, a - 1), b + 1);
}

/** Each kind of event with a sign and a word, so it never depends on colour alone. The most serious first. */
export const MARKS: Record<string, { sign: string; label: string; color: string }> = {
  nuke: { sign: '☢', label: 'nuke', color: 'var(--fail)' },
  attack: { sign: '⚔', label: 'attack', color: 'var(--fail)' },
  'room-lost': { sign: '✖', label: 'room lost', color: 'var(--fail)' },
  'room-gained': { sign: '⚑', label: 'new room', color: 'var(--ok)' },
  rcl: { sign: '▲', label: 'room level', color: 'var(--ok)' },
};

/** Level-ups, told from the recorded levels of a room. */
export function levelUps(room: string, levels: Point[]): Marker[] {
  const out: Marker[] = [];
  for (let i = 1; i < levels.length; i++) {
    // Hourly averages of an hour with a level-up lie between the levels: the level counts once it is reached.
    const [was, now] = [Math.floor(levels[i - 1][1] + 1e-6), Math.floor(levels[i][1] + 1e-6)];
    if (now > was) out.push({ t: levels[i][0], kind: 'rcl', text: `${room} reached level ${now}` });
  }
  return out;
}

/** Markers closer than `px` share one sign, the most serious one's. */
export function groupMarkers(markers: Marker[], x: (t: number) => number, px = 14): { x: number; kind: string; list: Marker[] }[] {
  const order = Object.keys(MARKS);
  const out: { x: number; kind: string; list: Marker[] }[] = [];
  for (const m of [...markers].sort((a, b) => a.t - b.t)) {
    const last = out[out.length - 1];
    if (last && x(m.t) - last.x < px) {
      last.list.push(m);
      if (order.indexOf(m.kind) < order.indexOf(last.kind)) last.kind = m.kind;
    } else out.push({ x: x(m.t), kind: m.kind, list: [m] });
  }
  return out;
}

/** What is kept per room: `W1N1/creeps@shard3` → room, shard and values by name. */
export type RoomValues = { key: string; room: string; shard: string | null; values: Record<string, Point[]> };
export function byRoom(kept: Record<string, Point[]>): RoomValues[] {
  const out = new Map<string, RoomValues>();
  for (const [name, points] of Object.entries(kept)) {
    const m = /^([^/]+)\/([^@]+)(?:@(.+))?$/.exec(name);
    if (!m) continue;
    const key = m[3] ? `${m[1]}@${m[3]}` : m[1];
    if (!out.has(key)) out.set(key, { key, room: m[1], shard: m[3] ?? null, values: {} });
    out.get(key)!.values[m[2]] = points;
  }
  return [...out.values()];
}
