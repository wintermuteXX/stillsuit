// What the parts of the Tests tab share: the run going on (one at a time, whichever part started it) with its log,
// and the bots picked. Kept here, so changing the part does not lose them.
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
});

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

listen<{ scenario: string; line: string }>('scenario-log', (e) => {
  testRun.log.push(e.payload.line);
  if (testRun.log.length > 12) testRun.log.splice(0, testRun.log.length - 12);
}).catch(() => {});

let ours = false;
let watching: ReturnType<typeof setInterval> | undefined;
/** Asks what runs. A run this window did not start (or started before a reload) is watched until it ends. */
export async function syncRun() {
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
export async function runTest(item: ScenarioItem, o: { profile: string; bot?: string; opponent?: string; restore?: boolean | null; speedrunMod?: string | null }) {
  ours = true;
  Object.assign(testRun, { running: item.name, log: [], error: '', errorFor: item.name });
  try {
    await api.scenarioRun(item.path, o.profile, o.bot || null, o.opponent || null, o.restore ?? null, o.speedrunMod || null);
  } catch (e) {
    testRun.error = String(e);
  } finally {
    ours = false;
    testRun.running = null;
    testRun.finished++;
  }
}

export const num = (v: number) => (Number.isInteger(v) ? v.toLocaleString() : v.toFixed(2));
export const playedBy = (r: ScenarioReport) => (r.played ? `${r.played.label} ${r.played.version}` : r.bot ?? null);
/** The result in one word: PASS/FAIL, or a duel's score from A's side. */
export const verdict = (r: ScenarioReport) => (r.duel ? `${r.duel.a}–${r.duel.b}${r.duel.draws ? ` (${r.duel.draws} drawn)` : ''}` : r.ok ? 'PASS' : 'FAIL');
export const shortMod = (m: string) => m.replace(/^screepsmod-/, '');
/** One of the speedrun setups (as in the core's mods.rs). */
export const isSpeedrunMod = (m: string) => m.includes('screepsmod-') && m.endsWith('-speedrun');
/** Placeholders like @room1 are not rooms yet. */
export const realRoom = (r: string) => !r.startsWith('@');
