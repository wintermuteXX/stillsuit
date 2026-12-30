import { commands as ipc } from './bindings';
import { INVADER, kindOf, type Facts, type Ranks } from './mapView';

/** What the server tells of a single room or player, asked on demand and once each: a room's sources, an owner's rank. */
export class RoomFacts {
  #rooms = $state<Record<string, Facts | 'failed'>>({});
  #ranks = $state<Record<string, Ranks | 'failed'>>({});
  /** Goes up with `clear`: answers from before are dropped. */
  #run = 0;

  #key = (shard: string | null, room: string) => `${shard ?? ''}|${room}`;
  room = (shard: string | null, room: string) => this.#rooms[this.#key(shard, room)];
  rank = (player: string) => this.#ranks[player];

  clear() {
    this.#run++;
    this.#rooms = {};
    this.#ranks = {};
  }

  async ask(profile: string, shard: string | null, room: string, owner: string | null) {
    const mine = this.#run;
    const k = this.#key(shard, room);
    if (!kindOf(room)?.includes('ighway') && !(k in this.#rooms)) {
      const got = await ipc.worldRoom(profile, shard, room).catch(() => 'failed' as const);
      if (mine !== this.#run) return;
      this.#rooms = { ...this.#rooms, [k]: got };
    }
    if (owner && owner !== INVADER && !(owner in this.#ranks)) {
      const got = await ipc.worldRanks(profile, owner).catch(() => 'failed' as const);
      if (mine !== this.#run) return;
      this.#ranks = { ...this.#ranks, [owner]: got };
    }
  }
}
