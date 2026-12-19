// The empire's diary, told per day: from what the monitor noted (diary.rs) and the History tab's values, a few
// sentences per day, newest day first. Plain words, the numbers that matter, and a little colour.

export type Entry = {
  at: number;
  kind: string;
  room: string | null;
  text: string;
  owner: string | null;
  level: number | null;
  theirs: number | null;
  ours: number | null;
};
export type Values = Record<string, [number, number][]>;
export type Day = { key: string; title: string; lines: string[]; quiet: boolean };

/** The local calendar day of unix seconds, as "2026-12-19". */
export function dayKey(at: number): string {
  const d = new Date(at * 1000);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

const list = (xs: string[]) => (xs.length <= 1 ? xs.join('') : `${xs.slice(0, -1).join(', ')} and ${xs[xs.length - 1]}`);
const times = (n: number) => (n === 1 ? 'once' : n === 2 ? 'twice' : `${n} times`);
const k = (n: number) => (Math.abs(n) >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : Math.abs(n) >= 1e3 ? `${Math.round(n / 1e3)}k` : String(Math.round(n)));
/** One of a few phrasings, picked by the day, so the same kind of day does not always read the same. */
const pick = (key: string, options: string[]) => options[[...key].reduce((n, c) => n + c.charCodeAt(0), 0) % options.length];

/** First and last value of a series within [from, to). */
function span(series: [number, number][] | undefined, from: number, to: number): [number, number] | null {
  const inDay = (series ?? []).filter(([t]) => t >= from && t < to);
  return inDay.length ? [inDay[0][1], inDay[inDay.length - 1][1]] : null;
}
function mean(series: [number, number][] | undefined, from: number, to: number): number | null {
  const inDay = (series ?? []).filter(([t]) => t >= from && t < to);
  return inDay.length ? inDay.reduce((a, [, v]) => a + v, 0) / inDay.length : null;
}

/** The days from `since` to `now` with anything to tell, newest first. */
export function tell(entries: Entry[], values: Values, now: number, days: number, locale?: string): Day[] {
  const out: Day[] = [];
  const cpuKey = Object.keys(values).find((m) => m === 'cpu' && values[m].length) ?? Object.keys(values).find((m) => m.startsWith('cpu@') && values[m].length);
  for (let i = 0; i < days; i++) {
    // Local midnight of the day i days ago.
    const d = new Date(now * 1000);
    d.setHours(0, 0, 0, 0);
    d.setDate(d.getDate() - i);
    const from = Math.floor(d.getTime() / 1000);
    d.setDate(d.getDate() + 1); // the next local midnight: a day with a clock change is 23 or 25 hours long
    const to = Math.floor(d.getTime() / 1000);
    const key = dayKey(from);
    const es = entries.filter((e) => dayKey(e.at) === key);
    const lines: string[] = [];

    for (const e of es.filter((e) => e.kind === 'room-gained')) lines.push(pick(key + e.room, [`We took ${e.room}.`, `${e.room} is ours now.`, `A new room: ${e.room}.`]));
    for (const e of es.filter((e) => e.kind === 'room-lost')) lines.push(pick(key + e.room, [`${e.room} fell.`, `We lost ${e.room}.`]));
    const levels = es.filter((e) => e.kind === 'rcl' && e.level != null);
    for (const e of levels) lines.push(`${e.room} reached level ${e.level}.`);
    for (const e of es.filter((e) => e.kind === 'nuke')) lines.push(`A nuke was launched at ${e.room}!`);

    // Attacks by attacker, then how the fights ended.
    const by = new Map<string, Set<string>>();
    const count = new Map<string, number>();
    for (const e of es.filter((e) => e.kind === 'attack')) {
      const who = e.owner || 'someone';
      if (!by.has(who)) by.set(who, new Set());
      if (e.room) by.get(who)!.add(e.room);
      count.set(who, (count.get(who) ?? 0) + 1);
    }
    for (const [who, rooms] of by) {
      const n = count.get(who)!;
      lines.push(who === 'Invader' ? `Invaders came ${times(n)} (${list([...rooms])}).` : `${who} attacked ${times(n)}, in ${list([...rooms])}.`);
    }
    for (const e of es.filter((e) => e.kind === 'battle-end')) {
      const theirs = e.theirs ?? 0;
      const ours = e.ours ?? 0;
      const who = e.owner || 'the enemy';
      lines.push(
        theirs > ours
          ? `We won the fight for ${e.room} against ${who}: ${theirs} of theirs down, ${ours} of ours.`
          : ours > theirs
            ? `A hard fight for ${e.room}: ${who} took ${ours} of ours, we took ${theirs}.`
            : `The fight for ${e.room} with ${who} ended even (${theirs}:${ours}).`,
      );
    }
    const downs = es.filter((e) => e.kind === 'server-down').length;
    if (downs) lines.push(downs === 1 ? 'The server went away for a while.' : `The server went away ${times(downs)}.`);

    // The numbers of the day.
    const gcl = span(values.gcl, from, to);
    const storage = span(values.storage_energy, from, to);
    const creeps = mean(values.creeps, from, to);
    const cpu = cpuKey ? mean(values[cpuKey], from, to) : null;
    const nums: string[] = [];
    if (gcl && gcl[1] - gcl[0] > 0.0001) {
      const gained = Math.floor(gcl[1]) - Math.floor(gcl[0]);
      nums.push(gained > 0 ? `GCL ${Math.floor(gcl[1])} reached` : `GCL ${Math.floor(gcl[1])}, ${((gcl[1] % 1) * 100).toFixed(0)} % to the next`);
    }
    if (storage && Math.abs(storage[1] - storage[0]) >= 1000) nums.push(`${storage[1] > storage[0] ? '+' : '−'}${k(Math.abs(storage[1] - storage[0]))} energy in storage`);
    if (creeps != null) nums.push(`about ${Math.round(creeps)} creeps`);
    if (cpu != null) nums.push(`${cpu.toFixed(1)} CPU a tick`);
    if (nums.length) lines.push(nums.join(' · ') + '.');

    const happened = es.length > 0;
    if (!happened && !nums.length) continue;
    if (!happened)
      lines.unshift(
        pick(key, [
          'A quiet day. The creeps did their work.',
          'Nothing to report. Harvest, haul, build, repeat.',
          'Peace in the empire.',
          'A day without news is a good day.',
        ]),
      );
    const title = new Date(from * 1000).toLocaleDateString(locale, { weekday: 'long', day: 'numeric', month: 'long' });
    out.push({ key, title: i === 0 ? `Today, ${title}` : i === 1 ? `Yesterday, ${title}` : title, lines, quiet: !happened });
  }
  return out;
}
