import { describe, expect, it } from 'vitest';
import { fill, type ViewContext } from './placeholders';

const ctx: ViewContext = {
  room: 'W7N7',
  shard: 'shard3',
  player: 'me',
  tile: { x: 24, y: 25 },
  objects: [
    { type: 'rampart', _id: 'r1' },
    { type: 'spawn', _id: 's1', name: 'Spawn1' },
    { type: 'creep', _id: 'c1', name: 'harvester-1' },
    { type: 'flag', _id: 'flag:F1', name: 'F1' },
  ],
};

describe('console placeholders', () => {
  it('fills in the room view and the selected tile', () => {
    const r = fill("Game.rooms['<room>'] <shard> <player> <x>,<y> <pos> <id> <creep> <spawn> <flag>", ctx, null);
    expect(r.missing).toEqual([]);
    expect(r.code).toBe("Game.rooms['W7N7'] shard3 me 24,25 new RoomPosition(24, 25, 'W7N7') c1 harvester-1 Spawn1 F1");
  });

  it('takes the shard the command runs on', () => {
    expect(fill('<shard>', ctx, 'shard1').code).toBe('shard1');
  });

  it('says what is missing and leaves other text alone', () => {
    const r = fill('a < b && <creep> > 0 && <roomy>', { ...ctx, tile: null, objects: [] }, null);
    expect(r.missing).toEqual(['creep']);
    expect(r.code).toBe('a < b && <creep> > 0 && <roomy>');
    expect(fill('Game.time', null, null)).toEqual({ code: 'Game.time', used: [], missing: [] });
  });

  it('prefers a structure id to a rampart under it', () => {
    expect(fill('<id>', { ...ctx, objects: [{ type: 'rampart', _id: 'r1' }, { type: 'tower', _id: 't1' }] }, null).code).toBe('t1');
  });
});
