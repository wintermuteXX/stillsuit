import type { ViewContext } from './placeholders';
// What the whole app looks at: the profile picked in the sidebar and, on the MMO, the shard ('' = all shards).
// Shards in use and their colours come from the server (shards_get) and are asked for again on change.
import { api, type ProfileView, type ShardUse } from './api';

export const scope = $state({
  profiles: [] as ProfileView[],
  profile: '',
  /** '' = all shards. */
  shard: '',
  shards: [] as ShardUse[],
  /** The profile's start shard (its own, or the one with the most rooms). */
  start: null as string | null,
  error: '',
  /** A memory path to show in the Memory tab (from the room view); taken by the Memory tab. */
  jump: null as { profile: string; shard: string | null; path: string } | null,
  /** A power creep to show in the Power creeps tab (from the room view); taken by that tab. */
  powerCreep: null as string | null,
  /** What the Room View tab's room view shows and has selected (the console's placeholders). */
  view: null as ViewContext | null,
  /** Whether the picked profile's server answers (null: not known yet); kept by the Room View tab's status. */
  reachable: null as boolean | null,
  /** An object to select in the Room View tab's room view once its room shows (a console link); taken by that tab. */
  select: null as { room: string; id: string } | null,
});

const PICK = 'stillsuit.scope';

export const current = () => scope.profiles.find((p) => p.name === scope.profile);
/** The shards worth showing: in use. Empty on private servers. */
export const inUse = () => scope.shards.filter((s) => s.in_use);
/** Several shards in use: only then badges, dots and pickers appear. */
export const multi = () => inUse().length > 1;
export const colorOf = (shard: string | null | undefined) => scope.shards.find((s) => s.name === shard)?.color ?? 'var(--muted)';
/** The shard to act on (Memory, console, market): the one picked, else the start shard. Null on private servers. */
export const target = () => scope.shard || scope.start || null;

export async function loadProfiles() {
  try {
    scope.profiles = await api.profiles();
    scope.error = '';
  } catch (e) {
    scope.error = String(e);
  }
  if (!scope.profiles.some((p) => p.name === scope.profile)) {
    const saved = localStorage.getItem(PICK);
    const pick = scope.profiles.find((p) => p.name === saved) ?? scope.profiles.find((p) => p.is_default) ?? scope.profiles[0];
    await pickProfile(pick?.name ?? '');
  }
}

export async function pickProfile(name: string) {
  scope.profile = name;
  scope.shard = '';
  scope.shards = [];
  scope.start = null;
  if (name) localStorage.setItem(PICK, name);
  await loadShards();
}

/** Shows a memory path in the Memory tab: picks the profile and shard, the tab takes `scope.jump`. */
export async function jumpToMemory(j: { profile: string; shard: string | null; path: string }) {
  if (scope.profile !== j.profile) await pickProfile(j.profile);
  if (j.shard && j.shard !== target() && scope.shards.some((s) => s.name === j.shard && s.in_use)) scope.shard = j.shard;
  scope.jump = j;
}

export async function loadShards() {
  const name = scope.profile;
  const p = current();
  if (!p || p.kind !== 'mmo' || !p.login) return;
  try {
    const v = await api.shards(name);
    if (name !== scope.profile) return;
    scope.shards = v.shards;
    scope.start = v.start;
    if (scope.shard && !v.shards.some((s) => s.name === scope.shard && s.in_use)) scope.shard = '';
  } catch {
    // No login or the server is away: no shard chips; everything works on the start shard.
  }
}

/**
 * Shows a room in this window's room view (the Room View tab), for links anywhere in the main window: the console's
 * room links, Market deals, Settings → Rooms. The Shell puts its own in; a separate room view window opens only from
 * its own buttons (⧉, "Open room view").
 */
export const roomView = {
  /** `select`: the id of an object to select there (a creep is followed). */
  show: async (_profile: string, _room: string, _shard: string | null = null, _select: string | null = null): Promise<void> => {
    throw new Error('the room view is not ready yet');
  },
};
