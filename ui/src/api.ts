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

export const api = {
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
