// Typed wrappers around the Tauri commands in src-tauri/src/main.rs.
import { invoke } from '@tauri-apps/api/core';

export type Kind = 'local' | 'private' | 'mmo';

export interface ProfileView {
  name: string;
  kind: Kind;
  url: string;
  shard: string | null;
  branch: string;
  login: boolean;
  local: boolean;
  /** A local server STILLSUIT runs itself (it can update it). */
  managed: boolean;
  is_default: boolean;
}

export interface UserInfo {
  id: string;
  username: string;
  cpu: number | null;
  gcl_level: number | null;
  gcl_progress: number | null;
}

export interface Status {
  reachable: boolean;
  error: string | null;
  protocol: number | null;
  users: number | null;
  /** The server package's version (private servers), e.g. "4.3.4". */
  package_version: string | null;
  mods: string[];
  tick_ms: number | null;
  user: UserInfo | null;
  login_error: string | null;
}

export type Level = 'ok' | 'warn' | 'fail' | 'skip';

export interface Check {
  id: string;
  name: string;
  level: Level;
  detail: string;
  fix?: string;
}

export type SocketEvent =
  | { kind: 'connected' }
  | { kind: 'log'; shard: string | null; lines: string[] }
  | { kind: 'result'; shard: string | null; lines: string[] }
  | { kind: 'error'; shard: string | null; message: string }
  | { kind: 'cpu'; shard?: string | null; cpu: number; memory: number }
  | { kind: 'disconnected'; reason: string };

export interface ConsoleEvent {
  profile: string;
  event: SocketEvent;
}

export interface BusEvent {
  source: 'console' | 'bot' | 'game' | 'server';
  kind: string;
  room: string | null;
  text: string;
  fields: Record<string, string>;
}

export interface Utterance {
  rule: string;
  text: string;
  priority: number;
  suppressed: string | null;
}

export type Notice = { notice: 'event'; event: BusEvent; matched: number } | { notice: 'utterance'; utterance: Utterance };

export interface VoiceEnvelope {
  profile: string;
  notice: Notice;
}

export interface VoiceView {
  profile: string | null;
  rules_from: string | null;
  backend: string | null;
  muted: boolean;
  recent: VoiceEnvelope[];
}

export interface BotEventPayload {
  profile: string;
  event: BusEvent;
}

export interface CheckResult {
  name: string;
  expect: string;
  value: unknown;
  ok: boolean;
}

export interface ScenarioReport {
  scenario: string;
  profile: string;
  started: number;
  git: { commit: string; subject: string; dirty: boolean } | null;
  /** The bot that played (name and version). */
  bot?: string | null;
  ticks_run: number;
  seconds: number;
  ended_by: string;
  ok: boolean;
  checks: CheckResult[];
  events: { tick: number; kind: string; text: string }[];
  error: string | null;
}

export interface ScenarioFile {
  path: string;
  file: string;
  text: string;
  /** In your own folder; others are read only. */
  editable: boolean;
  /** Test code files the scenario names, and whether each exists. */
  code: [string, boolean][];
}

export interface ScenarioItem {
  name: string;
  about: string;
  path: string;
  ticks: number;
  /** A bot plays (your player, or players with code "@profile"): pick one for the run. */
  needs_bot: boolean;
  /** Uploads that bot as your player's code first. */
  deploy: boolean;
  /** In your own folder (editable); others are read only. */
  editable: boolean;
  /** Shipped with STILLSUIT (read only; one of yours with its name replaces it). */
  shipped: boolean;
  error: string | null;
  last: ScenarioReport | null;
}

export interface UpdateInfo {
  current: string;
  version: string;
  notes: string | null;
  date: string | null;
}

export type Auth = 'none' | 'password' | 'token';

export interface Profile {
  kind: Kind;
  url: string;
  shard?: string | null;
  branch: string;
  auth: Auth;
  username?: string | null;
  compose_file?: string | null;
  /** One of STILLSUIT's servers (local, without its own compose file); none: "default". */
  server?: string | null;
  /** The bot suggested for deploy (one of My bots). */
  bot?: string | null;
  /** Setup wizard only: a code folder that becomes one of My bots for this profile. */
  code_dir?: string | null;
  build_command?: string | null;
}

/** One of your bots: a code folder and an optional build command. */
export interface MyBot {
  name: string;
  dir: string;
  build?: string | null;
  /** The folder exists. */
  found: boolean;
  git: { commit: string; subject: string; dirty: boolean } | null;
  /** Profiles that suggest it for deploy. */
  profiles: string[];
}

export interface DeployRecord { branch: string; at: number; bytes: number; modules: string[]; bot?: string | null }

export const mybots = {
  list: () => invoke<MyBot[]>('mybots_list'),
  save: (original: string | null, input: { name: string; dir: string; build: string | null }) => invoke<void>('mybot_save', { original, input }),
  remove: (name: string) => invoke<void>('mybot_remove', { name }),
  build: (name: string) => invoke<BuildResult>('mybot_build', { name }),
  /** Uploads a bot (`mine:<name>` or `bot:<id>`) to a profile's branch. Progress as `deploy-log` events. */
  deploy: (bot: string, profile: string) => invoke<DeployRecord>('bot_deploy', { bot, profile }),
};

export interface ProfileDetail {
  name: string;
  is_default: boolean;
  profile: Profile;
  has_login: boolean;
  managed: boolean;
  compose_in_use: string | null;
}

export interface LocalSetup {
  dir: string;
  written: string[];
  steam_key: boolean;
}

export interface BuildResult {
  modules: string[];
  bytes: number;
  git: { commit: string; subject: string; dirty: boolean } | null;
}

export const setup = {
  firstRun: () => invoke<boolean>('first_run'),
  details: () => invoke<ProfileDetail[]>('profile_details'),
  save: (original: string | null, name: string, input: Profile) => invoke<void>('profile_save', { original, name, input }),
  remove: (name: string) => invoke<void>('profile_delete', { name }),
  makeDefault: (name: string) => invoke<void>('profile_default', { name }),
  login: (name: string, secret: string) => invoke<string>('profile_login', { name, secret }),
  logout: (name: string) => invoke<void>('profile_logout', { name }),
  createAccount: (name: string, username: string, password: string) => invoke<string>('account_create', { name, username, password }),
  /** Logs in with username and password, switching the profile to password login. */
  loginAs: (name: string, username: string, password: string) => invoke<string>('profile_login_as', { name, username, password }),
  /** Local servers: the players on it, and a new password for one (then logged in with it). */
  localPlayers: (name: string) => invoke<string[]>('local_players', { name }),
  setPassword: (name: string, username: string, password: string) => invoke<string>('local_set_password', { name, username, password }),
  /** Local servers: STILLSUIT logs in on its own (a random password for the profile's player or "me", made if needed). */
  autoLogin: (name: string) => invoke<string>('local_auto_login', { name }),
  localStatus: () => invoke<LocalSetup>('local_status'),
  localSetup: (steamKey: string | null) => invoke<LocalSetup>('local_setup', { steamKey }),
  dockerChecks: () => invoke<Check[]>('docker_checks'),
  pickFolder: (title: string) => invoke<string | null>('pick_folder', { title }),
  pickFile: (title: string) => invoke<string | null>('pick_file', { title }),
};

/** Opens an https URL in the system browser. */
export function openExternal(url: string) {
  invoke('open_url', { url }).catch(() => {});
}

export type Preset = 'balanced' | 'combat' | 'empire' | 'growth' | 'tour' | 'custom';
export interface Weights { combat: number; hostiles: number; creeps: number; own: number; structures: number; events: number }
export interface BoostRule { name: string; pattern: string; boost: number }
export interface FishbowlConfig {
  preset: Preset;
  custom: Weights;
  pinned: string[];
  excluded: string[];
  bookmarks: string[];
  min_dwell: number;
  max_dwell: number;
  boost_for: number;
  boosts: Record<string, number>;
  rule: BoostRule[];
  /** Where the bot keeps objects' memory, per kind: templates like `creeps.{name}`, comma-separated, "-" for none. */
  memory_paths?: Record<string, string>;
}
export interface FishbowlStatus {
  profile: string | null;
  shard?: string | null;
  current: string | null;
  locked: boolean;
  autopilot: boolean;
  preset: Preset;
  ranking: { room: string; score: number; reasons: string[] }[];
  own_rooms?: string[];
}

export const fishbowl = {
  presets: () => invoke<[Preset, Weights | null][]>('fishbowl_presets'),
  config: (profile: string) => invoke<FishbowlConfig>('fishbowl_config_get', { profile }),
  save: (profile: string, config: FishbowlConfig) => invoke<void>('fishbowl_config_save', { profile, config }),
  /** Starts the room choice for a profile (default: the default profile) and shard; returns the room. */
  start: (name: string | null, shard: string | null = null) => invoke<string>('fishbowl_start', { name, shard }),
  /** Makes the room view follow `profile` (and `shard`, if given) unless it already does. */
  async follow(profile: string, shard: string | null = null) {
    const st = await fishbowl.status().catch(() => null);
    if (st?.profile !== profile || (shard && st?.shard !== shard)) await fishbowl.start(profile, shard);
  },
  status: () => invoke<FishbowlStatus>('fishbowl_status'),
  autopilot: (on: boolean) => invoke<void>('fishbowl_autopilot', { on }),
  pick: (room: string) => invoke<void>('fishbowl_pick', { room }),
};

export type BotSource =
  | { kind: 'npm'; package: string; version: string; modules: string }
  | { kind: 'git'; repo: string; commit: string; image?: string | null; prepare?: string | null; build?: string | null; modules: string }
  | { kind: 'archive'; url: string; sha256: string; modules: string }
  | { kind: 'local'; path: string; modules: string };
export interface BotEntry { id: string; name: string; author: string; license: string; homepage: string; about: string; source: BotSource }
export interface Installed { id: string; version: string; fetched: number; modules: number; bytes: number }
export interface BotView { entry: BotEntry; version: string; copyleft: boolean; needs_docker: boolean; user: boolean; installed: Installed | null }
export interface BenchmarkSpec { name: string; about: string; room: string; target_rcl: number; max_ticks: number; runs: number; tick_duration: number | null; sample_every: number }
export interface RunResult { ticks_to: Record<string, number>; reached: boolean; ticks_run: number; seconds: number; error: string | null }
export interface Score {
  benchmark: string;
  contender: { kind: 'bot' | 'mine' | 'profile'; id: string };
  label: string;
  version: string;
  room: string;
  target_rcl: number;
  runs: RunResult[];
  median: number | null;
  date: number;
  tick_duration: number | null;
}
export interface BenchView { spec: BenchmarkSpec; best: Score | null; results: number }
export interface BenchServer { url: string; up: boolean; running: string | null }

export interface CustomTab { name: string; url: string }
export interface UiPrefs { hidden: string[]; tabs: CustomTab[] }
export interface UiPrefsView { prefs: UiPrefs; file: string; problem: string | null }

export const ui = {
  prefs: () => invoke<UiPrefsView>('ui_prefs_get'),
  save: (prefs: UiPrefs) => invoke<void>('ui_prefs_save', { prefs }),
  openWindow: (name: string, url: string) => invoke<void>('open_web_window', { name, url }),
};

export const bench = {
  bots: () => invoke<BotView[]>('bots_list'),
  get: (id: string) => invoke<Installed>('bot_get', { id }),
  remove: (id: string) => invoke<void>('bot_remove', { id }),
  detect: (input: string) => invoke<BotEntry>('bot_detect', { input }),
  save: (entry: BotEntry) => invoke<string>('bot_save', { entry }),
  forget: (id: string) => invoke<void>('bot_delete_entry', { id }),
  list: () => invoke<BenchView[]>('bench_list'),
  scores: (name: string) => invoke<Score[]>('bench_scores', { name }),
  server: () => invoke<BenchServer>('bench_server_status'),
  serverUp: (up: boolean) => invoke<void>('bench_server', { up }),
  run: (name: string, contenders: string[]) => invoke<Score[]>('bench_run', { name, contenders }),
};

/** An MMO shard of the player (see crates/core/src/shards.rs). */
export interface ShardUse { name: string; rooms: number; reserved: number; cpu: number | null; in_use: boolean; color: string }
export interface ShardsView { start: string | null; shards: ShardUse[] }

export const api = {
  shards: (name: string) => invoke<ShardsView>('shards_get', { name }),
  shardColor: (name: string, shard: string, color: string | null) => invoke<void>('shard_color_set', { name, shard, color }),
  updateCheck: () => invoke<UpdateInfo | null>('update_check'),
  updateInstall: () => invoke<void>('update_install'),
  scenarioList: () => invoke<ScenarioItem[]>('scenario_list'),
  scenarioReports: (name: string) => invoke<ScenarioReport[]>('scenario_reports', { name }),
  scenarioRunning: () => invoke<string | null>('scenario_running'),
  scenarioRun: (path: string, profile: string, bot: string | null) => invoke<ScenarioReport>('scenario_run', { path, profile, bot }),
  scenarioRead: (path: string) => invoke<ScenarioFile>('scenario_read', { path }),
  /** null when the text is a valid scenario, else what is wrong. */
  scenarioCheck: (text: string) => invoke<string | null>('scenario_check', { text }),
  scenarioTemplates: () => invoke<{ names: string[]; reference: string }>('scenario_templates'),
  /** A new scenario of yours from a template or as a copy of `fromPath`; returns its path. */
  scenarioCreate: (name: string, template: string | null, fromPath: string | null) => invoke<string>('scenario_create', { name, template, fromPath }),
  /** Saves one of your files (bare name); for a scenario returns what the check says (null: fine). */
  scenarioSave: (file: string, text: string) => invoke<string | null>('scenario_save', { file, text }),
  scenarioDelete: (file: string) => invoke<void>('scenario_delete', { file }),
  scenarioOpenFolder: () => invoke<void>('scenario_open_folder'),
  fishbowlOpen: (name: string) => invoke<void>('fishbowl_open', { name }),
  voiceView: () => invoke<VoiceView>('voice_view'),
  voiceWatch: (name: string) => invoke<VoiceView>('voice_watch', { name }),
  voiceStop: () => invoke<void>('voice_stop'),
  voiceMute: (muted: boolean) => invoke<void>('voice_mute', { muted }),
  voiceTest: (text: string) => invoke<boolean>('voice_test', { text }),
  profiles: () => invoke<ProfileView[]>('profiles'),
  status: (name: string) => invoke<Status>('status', { name }),
  doctor: (name: string) => invoke<Check[]>('run_doctor', { name }),
  serverUp: (name: string) => invoke<string>('server_up', { name }),
  serverDown: (name: string) => invoke<string>('server_down', { name }),
  /** The newest release of the server package (npm); cached for a day unless `force`. */
  serverLatest: (force = false) => invoke<string>('server_latest', { force }),
  /** Updates the server STILLSUIT runs; its output comes as `server-update` events. */
  serverUpdate: (name: string) => invoke<string>('server_update', { name }),
  consoleStart: (name: string) => invoke<string>('console_start', { name }),
  consoleStop: () => invoke<void>('console_stop'),
  consoleExec: (name: string, expression: string, shard: string | null = null) => invoke<void>('console_exec', { name, expression, shard }),
};

/** A console command: shipped with STILLSUIT or the user's own. */
export type ConsoleCommand = { name: string; code: string; about?: string };

export const commands = {
  get: () => invoke<{ shipped: ConsoleCommand[]; own: ConsoleCommand[] }>('commands_get'),
  save: (own: ConsoleCommand[]) => invoke<void>('commands_save', { own }),
  /** The file written, or null when cancelled. */
  export: () => invoke<string | null>('commands_export'),
  /** Null when cancelled. */
  import: () => invoke<{ added: number; replaced: number; own: ConsoleCommand[] } | null>('commands_import'),
};

export function ago(unixSeconds: number): string {
  const s = Math.max(0, Math.floor(Date.now() / 1000 - unixSeconds));
  if (s < 60) return `${s} s ago`;
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  const d = Math.floor(s / 86400);
  return `${d} day${d === 1 ? '' : 's'} ago`;
}

/** Whether `latest` is newer than `installed` (x.y.z; a pre-release is older than its release), as in core's server.rs. */
export function isNewer(latest: string, installed: string): boolean {
  const parse = (v: string) => {
    const [core, pre] = v.trim().replace(/^v/, '').split('-', 2);
    const nums = core.split('.').map(Number);
    return nums.some((n) => !Number.isInteger(n)) ? null : { nums, pre: pre !== undefined };
  };
  const l = parse(latest);
  const i = parse(installed);
  if (!l || !i) return false;
  for (let k = 0; k < Math.max(l.nums.length, i.nums.length); k++) {
    const d = (l.nums[k] ?? 0) - (i.nums[k] ?? 0);
    if (d) return d > 0;
  }
  return i.pre && !l.pre;
}

/** A local server STILLSUIT runs (Settings → Servers). */
export interface LocalServer {
  name: string;
  dir: string;
  project: string;
  port: number;
  imported_from: string | null;
  /** The Docker volume with its world. */
  volume: string;
  url: string;
  /** `running` (answers), `starting` (container up, still installing or loading), other container states; null: stopped. */
  state: string | null;
  /** While starting: the last line it printed. */
  activity: string | null;
  profiles: string[];
}

/** An existing compose setup, as far as taking it in goes. */
export interface ExistingServer {
  compose_file: string;
  project: string;
  service: string;
  volume: string | null;
  config: string | null;
  port: number | null;
  running: boolean;
  /** Why it cannot be moved in (it can still be taken over). */
  problem: string | null;
}

/** A server taken over: a local profile that uses its own compose file. */
export interface TakenOverServer {
  profile: string;
  compose_file: string;
  url: string;
  state: string | null;
  activity: string | null;
  /** Whether its compose file is still there. */
  exists: boolean;
}

export const servers = {
  list: () => invoke<LocalServer[]>('servers_list'),
  takenOver: () => invoke<TakenOverServer[]>('servers_taken_over'),
  create: (name: string) => invoke<{ server: LocalServer; profile: string }>('server_create', { name }),
  start: (name: string) => invoke<string>('server_start', { name }),
  stop: (name: string) => invoke<string>('server_stop', { name }),
  /** Output as `server-update` events. */
  update: (name: string) => invoke<string>('server_update_named', { name }),
  /** With `withProfiles`, the profiles that use it are deleted too (else they block it). */
  remove: (name: string, deleteWorld: boolean, withProfiles: boolean) => invoke<string>('server_remove', { name, deleteWorld, withProfiles }),
  inspect: (file: string) => invoke<ExistingServer>('server_inspect', { file }),
  takeOver: (file: string, profile: string) => invoke<string>('server_take_over', { file, profile }),
  /** Output as `server-import` events. */
  moveIn: (file: string, name: string) => invoke<{ server: LocalServer; profile: string }>('server_move_in', { file, name }),
};
