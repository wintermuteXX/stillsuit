// The credit history in the order it happened. The server sends the newest change first, but those of one tick in any
// order; each change's balance tells where it belongs: it starts from the balance the one before left.
type Change = { _id?: string; date: string; tick?: number; shard?: string; change: number; balance: number };

const near = (a: number, b: number) => Math.abs(a - b) < 0.01;
const second = (m: Change) => Math.floor(Date.parse(m.date) / 1000);
const together = (a: Change, b: Change) =>
  second(a) === second(b) || (a.tick !== undefined && a.tick === b.tick && a.shard === b.shard);

/** One tick's changes, oldest first, or null when their balances do not form one chain. */
function chain<T extends Change>(group: T[], start: number | undefined): T[] | null {
  const left = [...group];
  const before = (m: T) => m.balance - m.change;
  let at = start === undefined ? -1 : left.findIndex((m) => near(before(m), start));
  // No older change that fits: the first is the one that starts from no other's balance.
  if (at < 0) at = left.findIndex((m) => !left.some((o) => o !== m && near(o.balance, before(m))));
  const out: T[] = [];
  while (at >= 0) {
    const m = left.splice(at, 1)[0];
    out.push(m);
    at = left.findIndex((o) => near(before(o), m.balance));
  }
  return left.length ? null : out;
}

/** Newest first, as given, with the changes of each tick put in order. */
export function inOrder<T extends Change>(list: T[]): T[] {
  const groups: T[][] = [];
  for (const m of list) {
    const g = groups[groups.length - 1];
    if (g && together(g[g.length - 1], m)) g.push(m);
    else groups.push([m]);
  }
  for (let i = groups.length - 1; i >= 0; i--) {
    if (groups[i].length > 1) groups[i] = chain(groups[i], groups[i + 1]?.[0].balance)?.reverse() ?? groups[i];
  }
  return groups.flat();
}

/** As `key` in core's credits.rs. */
export const changeKey = (m: Change) => m._id ?? `${m.date}|${m.balance}`;

/** The list cut after each change in `gaps` (some are missing there), each part in order. */
export function parts<T extends Change>(list: T[], gaps: string[]): T[][] {
  const out: T[][] = [[]];
  for (const m of list) {
    out[out.length - 1].push(m);
    if (gaps.includes(changeKey(m))) out.push([]);
  }
  return out.filter((p) => p.length).map(inOrder);
}

/** The parts' balances one after another, and the times between them that the line must not cross. */
export function balanceLine(list: Change[][], now: number): { points: [number, number][]; breaks: number[] } {
  const points: [number, number][] = [];
  const breaks: number[] = [];
  for (let i = list.length - 1; i >= 0; i--) {
    const steps = balanceSteps(list[i], i === 0 ? now : 0);
    if (points.length && steps.length) breaks.push((points[points.length - 1][0] + steps[0][0]) / 2);
    points.push(...steps);
  }
  return { points, breaks };
}

/** The balance over time for a chart, from changes in order (newest first): level between changes, up to `now`. */
export function balanceSteps(list: Change[], now: number): [number, number][] {
  const out: [number, number][] = [];
  for (let i = list.length - 1; i >= 0; i--) {
    const t = second(list[i]);
    // Several in one second are one step: from before the first to after the last.
    if (i === list.length - 1 || second(list[i + 1]) !== t) out.push([t - 0.5, list[i].balance - list[i].change]);
    if (i === 0 || second(list[i - 1]) !== t) out.push([t, list[i].balance]);
  }
  if (out.length && now > out[out.length - 1][0]) out.push([now, out[out.length - 1][1]]);
  return out;
}
