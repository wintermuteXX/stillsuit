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
  can_deploy: boolean;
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

export interface DeployRecord {
  branch: string;
  at: number;
  bytes: number;
  modules: string[];
  git?: { commit: string; subject: string; dirty: boolean };
}

export type SocketEvent =
  | { kind: 'connected' }
  | { kind: 'log'; shard: string | null; lines: string[] }
  | { kind: 'result'; shard: string | null; lines: string[] }
  | { kind: 'error'; shard: string | null; message: string }
  | { kind: 'cpu'; cpu: number; memory: number }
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
  ticks_run: number;
  seconds: number;
  ended_by: string;
  ok: boolean;
  checks: CheckResult[];
  events: { tick: number; kind: string; text: string }[];
  error: string | null;
}

export interface ScenarioItem {
  name: string;
  about: string;
  path: string;
  ticks: number;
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
  code_dir?: string | null;
  build_command?: string | null;
}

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

export interface McpStatus {
  node: string | null;
  node_ok: boolean;
  claude_cli: boolean;
  registered: boolean;
  command: string;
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
  localStatus: () => invoke<LocalSetup>('local_status'),
  localSetup: (steamKey: string | null) => invoke<LocalSetup>('local_setup', { steamKey }),
  dockerChecks: () => invoke<Check[]>('docker_checks'),
  buildTest: (name: string) => invoke<BuildResult>('build_test', { name }),
  pickFolder: (title: string) => invoke<string | null>('pick_folder', { title }),
  pickFile: (title: string) => invoke<string | null>('pick_file', { title }),
  mcpStatus: (name: string) => invoke<McpStatus>('mcp_status', { name }),
  mcpConnect: (name: string) => invoke<string>('mcp_connect', { name }),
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
}
export interface FishbowlStatus {
  profile: string | null;
  current: string | null;
  locked: boolean;
  autopilot: boolean;
  preset: Preset;
  ranking: { room: string; score: number; reasons: string[] }[];
}

export const fishbowl = {
  presets: () => invoke<[Preset, Weights | null][]>('fishbowl_presets'),
  config: (profile: string) => invoke<FishbowlConfig>('fishbowl_config_get', { profile }),
  save: (profile: string, config: FishbowlConfig) => invoke<void>('fishbowl_config_save', { profile, config }),
  status: () => invoke<FishbowlStatus>('fishbowl_status'),
  autopilot: (on: boolean) => invoke<void>('fishbowl_autopilot', { on }),
};

export const api = {
  updateCheck: () => invoke<UpdateInfo | null>('update_check'),
  updateInstall: () => invoke<void>('update_install'),
  scenarioList: () => invoke<ScenarioItem[]>('scenario_list'),
  scenarioInit: () => invoke<number>('scenario_init'),
  scenarioReports: (name: string) => invoke<ScenarioReport[]>('scenario_reports', { name }),
  scenarioRunning: () => invoke<string | null>('scenario_running'),
  scenarioRun: (path: string, profile: string) => invoke<ScenarioReport>('scenario_run', { path, profile }),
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
  deploy: (name: string) => invoke<DeployRecord>('run_deploy', { name }),
  deploys: () => invoke<Record<string, DeployRecord>>('deploys'),
  consoleStart: (name: string) => invoke<string>('console_start', { name }),
  consoleStop: () => invoke<void>('console_stop'),
  consoleExec: (name: string, expression: string) => invoke<void>('console_exec', { name, expression }),
};

export function ago(unixSeconds: number): string {
  const s = Math.max(0, Math.floor(Date.now() / 1000 - unixSeconds));
  if (s < 60) return `${s} s ago`;
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return `${Math.floor(s / 86400)} days ago`;
}
