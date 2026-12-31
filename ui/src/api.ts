import type * as B from './bindings';
import { commands as ipc } from './bindings';
// Typed wrappers around the Tauri commands in src-tauri/src/main.rs.

export type Kind = B.Kind;

export type ProfileView = B.ProfileView_Serialize;

export type UserInfo = B.UserInfo_Serialize;

export type Player = B.Player_Serialize;
export type Status = B.Status_Serialize;
export type RequestUsage = B.Usage_Serialize;

export type Level = B.Level;

export type Check = B.Check_Serialize;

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

export type Utterance = B.Utterance_Serialize;

export type Notice = B.Notice_Serialize;

export interface VoiceEnvelope {
  profile: string;
  notice: Notice;
}

export type VoiceView = B.VoiceView_Serialize;

export interface BotEventPayload {
  profile: string;
  event: BusEvent;
}

export type CheckResult = B.CheckResult;

export type ScenarioReport = B.Report_Serialize;

export type ScenarioFile = B.ScenarioFile;

export type ScenarioItem = B.ScenarioItem_Serialize;
export type BoardRun = B.BoardRun;

export type UpdateInfo = B.UpdateInfo_Serialize;

export type Auth = B.Auth;

export type Profile = B.Profile_Serialize;

/** One of your bots: a code folder and an optional build command. */
export type MyBot = B.MyBotView_Serialize;

export type DeployRecord = B.DeployRecord_Serialize;

export const mybots = {
  list: () => ipc.mybotsList(),
  save: (original: string | null, input: { name: string; dir: string; build: string | null }) => ipc.mybotSave(original, input),
  remove: (name: string) => ipc.mybotRemove(name),
  build: (name: string) => ipc.mybotBuild(name),
  /** Uploads a bot (`mine:<name>` or `bot:<id>`) to a profile's branch. Progress as `deploy-log` events. */
  deploy: (bot: string, profile: string) => ipc.botDeploy(bot, profile),
  /** What went up to a profile, newest first; `kept`: its code can go up again. */
  history: (profile: string) => ipc.deployHistory(profile),
  /** Uploads an earlier deploy (its `at`) to the profile's branch again. */
  back: (profile: string, at: number) => ipc.deployBack(profile, at),
};

export type CodeBranch = B.CodeBranch;

export const branches = {
  /** The player's code branches; `active`: the world runs it. */
  list: (profile: string) => ipc.branchesList(profile),
  /** Lets the world run this branch, on all shards; ask first. */
  activate: (profile: string, branch: string) => ipc.branchActivate(profile, branch),
};

export type ProfileDetail = B.ProfileDetail_Serialize;

export type LocalSetup = B.LocalSetup;

export type BuildResult = B.BuildResult_Serialize;

export const setup = {
  firstRun: () => ipc.firstRun(),
  details: () => ipc.profileDetails(),
  save: (original: string | null, name: string, input: B.ProfileInput_Deserialize) => ipc.profileSave(original, name, input),
  remove: (name: string) => ipc.profileDelete(name),
  makeDefault: (name: string) => ipc.profileDefault(name),
  login: (name: string, secret: string) => ipc.profileLogin(name, secret),
  logout: (name: string) => ipc.profileLogout(name),
  createAccount: (name: string, username: string, password: string) => ipc.accountCreate(name, username, password),
  /** Logs in with username and password, switching the profile to password login. */
  loginAs: (name: string, username: string, password: string) => ipc.profileLoginAs(name, username, password),
  /** Local servers: the players on it, and a new password for one (then logged in with it). */
  localPlayers: (name: string) => ipc.localPlayers(name),
  setPassword: (name: string, username: string, password: string) => ipc.localSetPassword(name, username, password),
  /** Local servers: STILLSUIT logs in on its own (a random password for the profile's player or "me", made if needed). */
  autoLogin: (name: string) => ipc.localAutoLogin(name),
  localStatus: () => ipc.localStatus(),
  localSetup: (steamKey: string | null) => ipc.localSetup(steamKey),
  dockerChecks: () => ipc.dockerChecks(),
  pickFolder: (title: string) => ipc.pickFolder(title),
  pickFile: (title: string) => ipc.pickFile(title),
};

/** Opens an https URL in the system browser. */
export function openExternal(url: string) {
  ipc.openUrl(url).catch(() => {});
}

export type Preset = B.Preset;
export type Weights = B.Weights_Serialize;
export type BoostRule = B.BoostRule_Serialize;
export type FishbowlConfig = B.FishbowlConfig_Serialize;
export type FishbowlStatus = B.FishbowlStatus_Serialize;

export const fishbowl = {
  presets: () => ipc.fishbowlPresets(),
  config: (profile: string) => ipc.fishbowlConfigGet(profile),
  save: (profile: string, config: B.FishbowlConfig_Deserialize) => ipc.fishbowlConfigSave(profile, config),
  /** Starts the room choice for a profile (default: the default profile) and shard; returns the room. */
  start: (name: string | null, shard: string | null = null) => ipc.fishbowlStart(name, shard),
  /** Makes the room view follow `profile` (and `shard`, if given) unless it already does. */
  async follow(profile: string, shard: string | null = null) {
    const st = await fishbowl.status().catch(() => null);
    if (st?.profile !== profile || (shard && st?.shard !== shard)) await fishbowl.start(profile, shard);
  },
  status: () => ipc.fishbowlStatus(),
  autopilot: (on: boolean) => ipc.fishbowlAutopilot(on),
  pick: (room: string) => ipc.fishbowlPick(room),
};

export type BotSource = B.BotSource_Serialize;
export type BotEntry = B.BotEntry_Serialize;
export type Installed = B.Installed;
export type BotView = B.BotView_Serialize;
export type BenchServer = B.BenchServerView;

export type CustomTab = B.CustomTab;
export type UiPrefs = B.UiPrefs_Serialize;
export type Widget = B.Widget_Serialize;
export type UiPrefsView = B.UiPrefsView_Serialize;

export const ui = {
  prefs: () => ipc.uiPrefsGet(),
  save: (prefs: B.UiPrefs_Deserialize) => ipc.uiPrefsSave(prefs),
  openWindow: (name: string, url: string) => ipc.openWebWindow(name, url),
};

export const bench = {
  bots: () => ipc.botsList(),
  get: (id: string) => ipc.botGet(id),
  remove: (id: string) => ipc.botRemove(id),
  detect: (input: string) => ipc.botDetect(input),
  save: (entry: B.BotEntry_Deserialize) => ipc.botSave(entry),
  forget: (id: string) => ipc.botDeleteEntry(id),
  server: () => ipc.benchServerStatus(),
  serverUp: (up: boolean) => ipc.benchServer(up),
};

/** An MMO shard of the player (see crates/core/src/shards.rs). */
export type ShardUse = B.ShardUse_Serialize;
export type ShardsView = B.ShardsView_Serialize;

export const api = {
  shards: (name: string) => ipc.shardsGet(name),
  shardColor: (name: string, shard: string, color: string | null) => ipc.shardColorSet(name, shard, color),
  updateCheck: () => ipc.updateCheck(),
  updateInstall: () => ipc.updateInstall(),
  /** With `bot` (`mine:<name>` / `bot:<id>`): `last` is that bot's last run where a bot plays. */
  scenarioList: (bot: string | null = null) => ipc.scenarioList(bot),
  /** The last ten runs; with `bot`, only that bot's. */
  scenarioReports: (name: string, bot: string | null = null) => ipc.scenarioReports(name, bot),
  scenarioRunning: () => ipc.scenarioRunning(),
  scenarioRun: (path: string, profile: string, bot: string | null, opponent: string | null = null, restore: boolean | null = null, speedrunMod: string | null = null, goal: number | null = null, answers: Record<string, string> | null = null) =>
    ipc.scenarioRun(path, profile, bot, opponent, restore, speedrunMod, goal, answers),
  /** Ends the run going on at its next look; its report is kept. */
  scenarioStop: () => ipc.scenarioStop(),
  scenarioRead: (path: string) => ipc.scenarioRead(path),
  /** null when the text is a valid scenario, else what is wrong. */
  scenarioCheck: (text: string) => ipc.scenarioCheck(text),
  scenarioTemplates: () => ipc.scenarioTemplates(),
  /** A new scenario of yours from a template or as a copy of `fromPath`; returns its path. */
  scenarioCreate: (name: string, template: string | null, fromPath: string | null) => ipc.scenarioCreate(name, template, fromPath),
  /** Saves one of your files (bare name); for a scenario returns what the check says (null: fine). */
  scenarioSave: (file: string, text: string) => ipc.scenarioSave(file, text),
  scenarioDelete: (file: string) => ipc.scenarioDelete(file),
  scenarioOpenFolder: () => ipc.scenarioOpenFolder(),
  /** The worldwide ranking on speedrun.com. */
  speedrunBoard: () => ipc.speedrunBoard(),
  fishbowlOpen: (name: string) => ipc.fishbowlOpen(name),
  voiceView: () => ipc.voiceView(),
  voiceWatch: (name: string) => ipc.voiceWatch(name),
  voiceStop: () => ipc.voiceStop(),
  voiceMute: (muted: boolean) => ipc.voiceMute(muted),
  voiceTest: (text: string) => ipc.voiceTest(text),
  profiles: () => ipc.profiles(),
  status: (name: string) => ipc.status(name),
  requestUsage: (name: string) => ipc.requestUsage(name),
  doctor: (name: string) => ipc.runDoctor(name),
  serverUp: (name: string) => ipc.serverUp(name),
  serverDown: (name: string) => ipc.serverDown(name),
  /** The newest release of the server package (npm); cached for a day unless `force`. */
  serverLatest: (force = false) => ipc.serverLatest(force),
  /** Updates the server STILLSUIT runs; its output comes as `server-update` events. */
  serverUpdate: (name: string) => ipc.serverUpdate(name),
  consoleStart: (name: string) => ipc.consoleStart(name),
  consoleStop: () => ipc.consoleStop(),
  consoleExec: (name: string, expression: string, shard: string | null = null) => ipc.consoleExec(name, expression, shard),
};

/** A console command: shipped with STILLSUIT or the user's own. */
export type ConsoleCommand = B.Command_Serialize;

export const commands = {
  get: () => ipc.commandsGet(),
  save: (own: B.Command_Deserialize[]) => ipc.commandsSave(own),
  /** The file written, or null when cancelled. */
  export: () => ipc.commandsExport(),
  /** Null when cancelled. */
  import: () => ipc.commandsImport(),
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
export type LocalServer = B.ServerView_Serialize;

/** An existing compose setup, as far as taking it in goes. */
export type ExistingServer = B.Existing_Serialize;

/** A server taken over: a local profile that uses its own compose file. */
export type ModChoice = B.ModChoice;
export type TakenOverServer = B.TakenOver_Serialize;

export const servers = {
  list: () => ipc.serversList(),
  takenOver: () => ipc.serversTakenOver(),
  /** The mods to choose from: base ones first, then active, then older ones. */
  modChoices: () => ipc.serverModChoices(),
  create: (name: string, mods: string[]) => ipc.serverCreate(name, mods),
  start: (name: string) => ipc.serverStart(name),
  stop: (name: string) => ipc.serverStop(name),
  /** Output as `server-update` events. */
  update: (name: string) => ipc.serverUpdateNamed(name),
  /** With `withProfiles`, the profiles that use it are deleted too (else they block it). */
  remove: (name: string, deleteWorld: boolean, withProfiles: boolean) => ipc.serverRemove(name, deleteWorld, withProfiles),
  inspect: (file: string) => ipc.serverInspect(file),
  takeOver: (file: string, profile: string) => ipc.serverTakeOver(file, profile),
  /** Output as `server-import` events. */
  moveIn: (file: string, name: string) => ipc.serverMoveIn(file, name),
  snapshots: (name: string) => ipc.serverSnapshots(name),
  /** Without a name: the time now. The server may run. */
  snapshot: (name: string, snapshot: string | null) => ipc.serverSnapshot(name, snapshot),
  /** A running server is stopped and started again; output as `server-update` events. */
  restore: (name: string, snapshot: string) => ipc.serverSnapshotRestore(name, snapshot),
  deleteSnapshot: (name: string, snapshot: string) => ipc.serverSnapshotDelete(name, snapshot),
};
