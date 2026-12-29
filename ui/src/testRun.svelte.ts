// What Speedrun, Scenario and Duel share: the run going on (one at a time, whichever started it) with its log, the
// bots that wait for their turn, and the bots picked. Kept here, so changing the tab does not lose them.
import { listen } from '@tauri-apps/api/event';
import { api, bench, mybots, type ScenarioItem, type ScenarioReport } from './api';

export const testRun = $state({
  /** Name of the test that runs. */
  running: null as string | null,
  log: [] as string[],
  error: '',
  /** The test the error belongs to. */
  errorFor: null as string | null,
  /** Counts finished runs: lists and reports load again when it changes. */
  finished: 0,
  /** Counts room levels reached: they are in the highscores at once. */
  levels: 0,
  /** Stop was pressed; the run ends at its next look. */
  stopping: false,
});

/** A bot in a series of speedruns. */
export type Turn = { key: string; label: string; state: 'waiting' | 'running' | 'done' | 'failed' | 'stopped'; text: string };
/** Several bots, one after another. */
export const series = $state({ test: '', active: false, turns: [] as Turn[] });
/** The test that keeps the benchmark server or the world busy, if any. */
export const busy = () => testRun.running ?? (series.active ? series.test : null);

/** What a bot is picked from: yours (`mine:<name>`) and fetched ones from the catalogue (`bot:<id>`). */
export const picks = $state({
  choices: [] as { key: string; label: string }[],
  /** The bot under test (A in a duel). */
  bot: localStorage.getItem('stillsuit.scenarioBot') ?? '',
  /** A duel's second bot (B). */
  opponent: localStorage.getItem('stillsuit.scenarioOpponent') ?? '',
});
export const botLabel = (key: string) => picks.choices.find((c) => c.key === key)?.label ?? key.replace(/^(mine|bot):/, '');

function keep() {
  if (picks.bot) localStorage.setItem('stillsuit.scenarioBot', picks.bot);
  if (picks.opponent) localStorage.setItem('stillsuit.scenarioOpponent', picks.opponent);
}
/** Picks bot A; when it was B, the two change places. */
export function pickBot(key: string) {
  if (key === picks.opponent) picks.opponent = picks.bot;
  picks.bot = key;
  keep();
}
/** Picks bot B; when it was A, the two change places. */
export function pickOpponent(key: string) {
  if (key === picks.bot) picks.bot = picks.opponent;
  picks.opponent = key;
  keep();
}

/** Loads the bots; one that is gone gives way to `suggested` (a name of yours) or the first. */
export async function loadBots(suggested?: string | null) {
  const [mine, catalogue] = await Promise.all([mybots.list().catch(() => []), bench.bots().catch(() => [])]);
  picks.choices = [
    ...mine.map((b) => ({ key: `mine:${b.name}`, label: b.name })),
    ...catalogue.filter((b) => b.installed).map((b) => ({ key: `bot:${b.entry.id}`, label: `${b.entry.name} (catalogue)` })),
  ];
  const has = (k: string) => picks.choices.some((c) => c.key === k);
  if (!has(picks.bot)) picks.bot = has(`mine:${suggested}`) ? `mine:${suggested}` : picks.choices[0]?.key ?? '';
  if (!has(picks.opponent) || picks.opponent === picks.bot) picks.opponent = picks.choices.find((c) => c.key !== picks.bot)?.key ?? '';
  keep();
}

let hearing: Promise<unknown> | undefined;
const hear = () => listen<{ scenario: string; line: string }>('scenario-log', (e) => {
  testRun.log.push(e.payload.line);
  if (testRun.log.length > 12) testRun.log.splice(0, testRun.log.length - 12);
  if (/^RCL \d at tick/.test(e.payload.line)) testRun.levels++;
}).catch(() => {});

let ours = false;
let watching: ReturnType<typeof setInterval> | undefined;
/** Asks what runs. A run this window did not start (or started before a reload) is watched until it ends. */
export async function syncRun() {
  hearing ??= hear();
  if (ours) return;
  const now = await api.scenarioRunning().catch(() => null);
  if (ours) return;
  if (testRun.running && !now) testRun.finished++;
  testRun.running = now;
  if (now) watching ??= setInterval(syncRun, 5000);
  else {
    clearInterval(watching);
    watching = undefined;
  }
}

/** Runs a test; what goes wrong ends up in `testRun.error`. */
export async function runTest(item: ScenarioItem, o: { profile: string; bot?: string; opponent?: string; restore?: boolean | null; answers?: Record<string, string> } & BenchOptions): Promise<ScenarioReport | null> {
  ours = true;
  Object.assign(testRun, { running: item.name, log: [], error: '', errorFor: item.name, stopping: false });
  try {
    return await api.scenarioRun(item.path, o.profile, o.bot || null, o.opponent || null, o.restore ?? null, o.speedrunMod || null, o.goal ?? null, o.answers ?? null);
  } catch (e) {
    testRun.error = String(e);
    return null;
  } finally {
    ours = false;
    testRun.running = null;
    testRun.stopping = false;
    testRun.finished++;
  }
}

/** What a speedrun does differently than its file says. */
export type BenchOptions = { speedrunMod?: string | null; goal?: number | null };

/** Runs a test with each of these bots, one after another. One that fails does not stop the others. */
export async function runSeries(item: ScenarioItem, keys: string[], o: { profile: string } & BenchOptions) {
  if (series.active) return;
  Object.assign(series, { test: item.name, active: true, turns: keys.map((key) => ({ key, label: botLabel(key), state: 'waiting', text: '' })) });
  try {
    for (const turn of series.turns) {
      if (turn.state !== 'waiting') continue;
      turn.state = 'running';
      const r = await runTest(item, { ...o, bot: turn.key });
      const top = r && splitsOf(r).at(-1);
      turn.text = !r ? testRun.error : top ? `RCL ${top.rcl} at ${num(top.tick)}${r.ok ? '' : `, ${r.ended_by}`}` : r.error ?? r.ended_by;
      turn.state = !r ? 'failed' : r.ok ? 'done' : r.ended_by.startsWith('stopped') ? 'stopped' : 'failed';
    }
  } finally {
    series.active = false;
  }
}

/** Ends the run going on; what it reached is kept. With `all`, the bots still waiting do not play either. */
export async function stopRun(all: boolean) {
  if (all) for (const t of series.turns) if (t.state === 'waiting') Object.assign(t, { state: 'stopped', text: 'not run' });
  testRun.stopping = true;
  await api.scenarioStop().catch((e) => (testRun.error = String(e)));
}

/** The ticks a run reached each room level at (several runs: the one that gave the value). */
export const splitsOf = (r: ScenarioReport) => r.runs.find((x) => x.value === r.value)?.splits ?? r.runs.at(-1)?.splits ?? [];

export const num = (v: number) => (Number.isInteger(v) ? v.toLocaleString() : v.toFixed(2));
export const playedBy = (r: ScenarioReport) => (r.played ? `${r.played.label} ${r.played.version}` : r.bot ?? null);
/** The result in one word: PASS/FAIL, or a duel's score from A's side. */
export const verdict = (r: ScenarioReport) => (r.duel ? `${r.duel.a}–${r.duel.b}${r.duel.draws ? ` (${r.duel.draws} drawn)` : ''}` : r.ok ? 'PASS' : 'FAIL');
export const shortMod = (m: string) => m.replace(/^screepsmod-/, '');
/** One of the speedrun setups (as in the core's mods.rs). */
export const isSpeedrunMod = (m: string) => m.includes('screepsmod-') && m.endsWith('-speedrun');
/** Placeholders like @room1 and $my_room are not rooms yet. */
export const realRoom = (r: string) => !/^[@$]/.test(r);
/** Rooms found when a scenario runs, in words (the names are those of the core's placeholders.rs). */
export const FOUND_ROOMS: Record<string, string> = {
  my_room: 'your best room',
  free_room_near_me: 'the nearest free room',
  my_keeper_room: 'the source keeper room you work',
};
