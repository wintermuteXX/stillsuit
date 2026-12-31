// What the tile panel says about objects, and the names and order of resources.
import { describe, expect, it } from 'vitest';
import { cardHtml } from './cards';
import { cardsAt, describe as card, groupStore, n, resourceName } from './objectInfo';

describe('numbers and names', () => {
  it('shortens big numbers', () => {
    expect(n(950)).toBe('950');
    expect(n(10240)).toBe('10.2k');
    expect(n(2_060_000)).toBe('2.1M');
    expect(n(300_000_000)).toBe('300M');
  });
  it('names resources as the game does', () => {
    expect(resourceName('O')).toBe('Oxygen');
    expect(resourceName('GH')).toBe('Ghodium hydride');
    expect(resourceName('XGHO2')).toBe('Catalyzed ghodium alkalide');
    expect(resourceName('UH2O')).toBe('Utrium acid');
    expect(resourceName('utrium_bar')).toBe('Utrium bar');
    expect(resourceName('reductant')).toBe('Reductant (hydrogen bar)');
  });
  it('orders resources in groups as the game lists them', () => {
    const g = groupStore([{ res: 'XGHO2', amount: 1 }, { res: 'O', amount: 1 }, { res: 'energy', amount: 5 }, { res: 'H', amount: 1 }, { res: 'weird', amount: 1 }]);
    expect(g.map((x) => x.label)).toEqual(['Energy', 'Minerals', 'Catalyzed', 'Other']);
    expect(g[1].items.map((x) => x.res)).toEqual(['H', 'O']);
  });
});

describe('tile cards', () => {
  const users = { u1: { username: 'me' } };
  it('describes a creep', () => {
    const c = card({ _id: 'c', type: 'creep', x: 1, y: 1, name: 'Harvester1', user: 'u1', hits: 300, hitsMax: 300, ageTime: 1500,
      body: [{ type: 'work', hits: 100 }, { type: 'move', hits: 100, boost: 'ZO' }, { type: 'move', hits: 100 }], store: { energy: 50 }, storeCapacity: 50 }, users, 1000);
    expect(c.title).toBe('Harvester1');
    expect(c.rows).toContainEqual(['Owner', 'me']);
    expect(c.rows).toContainEqual(['Time to live', '500 ticks']);
    expect(c.rows).toContainEqual(['ID', 'c']);
    expect(c.body).toEqual([{ part: 'work', count: 1, boosted: 0 }, { part: 'move', count: 2, boosted: 1 }]);
    expect(c.parts).toEqual([{ part: 'work', boost: null, hits: 100 }, { part: 'move', boost: 'ZO', hits: 100 }, { part: 'move', boost: null, hits: 100 }]);
    expect(c.store).toEqual([{ res: 'energy', amount: 50 }]);
  });
  it('names NPC owners and lists creeps first on a tile', () => {
    const cards = cardsAt([{ _id: 'r', type: 'road', x: 5, y: 5 }, { _id: 'k', type: 'creep', x: 5, y: 5, user: '3' }, { _id: 'o', type: 'road', x: 6, y: 5 }], {}, null, 5, 5);
    expect(cards.map((c) => c.kind || c.title)).toEqual(['Creep', 'Road']);
    expect(cards[0].rows).toContainEqual(['Owner', 'Source Keeper']);
  });
  // Shapes as the MMO sends them (room-objects), with made-up ids and rooms.
  const T = 1000;
  const more = (o: Record<string, unknown>) => card({ _id: 'self', x: 1, y: 1, type: 'x', ...o } as any, users, T);
  it('shows one ID only: other objects\' ids stay out', () => {
    const tomb = more({ type: 'tombstone', user: 'u1', deathTime: 990, decayTime: 1039, creepId: 'other', creepName: 'Harvester_1', creepTicksToLive: 1, creepSaying: null, store: {} });
    expect(tomb.rows.filter((r) => r[0] === 'ID')).toEqual([['ID', 'self']]);
    expect(tomb.rows).toContainEqual(['Creep', 'Harvester_1']);
    expect(tomb.rows).toContainEqual(['Disappears in', '39 ticks']);
    expect(tomb.more).toEqual([]);
    const rampart = more({ type: 'rampart', user: '2', hits: 1, hitsMax: 2, isPublic: false, strongholdId: 'W1N1_123' });
    expect(rampart.more).toEqual([]);
  });
  it('always shows the fatigue of a creep', () => {
    expect(more({ type: 'creep', fatigue: 4 }).rows).toContainEqual(['Fatigue', '4']);
    expect(more({ type: 'creep', fatigue: 0 }).rows).toContainEqual(['Fatigue', '0']);
    expect(more({ type: 'creep' }).rows).toContainEqual(['Fatigue', '0']);
    expect(more({ type: 'powerCreep' }).rows.some((r) => r[0] === 'Fatigue')).toBe(false);
  });

  it('describes the controller without empty hits', () => {
    const c = more({ type: 'controller', level: 5, progress: 100, progressTotal: 1000, hits: 0, hitsMax: 0, safeModeCooldown: 1500, isPowerEnabled: true });
    expect(c.rows.find((r) => r[0] === 'Hits')).toBeUndefined();
    expect(c.rows).toContainEqual(['Progress', '100 / 1000']);
    // As servers send it: without the goal.
    const plain = more({ type: 'controller', level: 2, progress: 3588 });
    expect(plain.rows).toContainEqual(['Progress', '3588 / 45k']);
    // Or with 0, as seen on the benchmark server.
    expect(more({ type: 'controller', level: 2, progress: 38959, progressTotal: 0 }).rows).toContainEqual(['Progress', '39k / 45k']);
    expect(c.rows).toContainEqual(['Safe mode cooldown', '500 ticks']);
    expect(c.rows).toContainEqual(['Power', 'enabled']);
  });
  it('turns game times into ticks from now', () => {
    expect(more({ type: 'keeperLair', nextSpawnTime: 1120 }).rows).toContainEqual(['Keeper', 'spawns in 120 ticks']);
    expect(more({ type: 'keeperLair', nextSpawnTime: null }).rows).toContainEqual(['Keeper', 'out']);
    expect(more({ type: 'terminalNode', hits: 2_000_000, hitsMax: 2_000_000, active: true }).rows).toContainEqual(['Relays', 'yes']);
    const young = more({ type: 'terminalNode', hits: 400_000, hitsMax: 2_000_000, active: false });
    expect(young.rows).toContainEqual(['Relays', 'not yet: active in 4001 ticks']);
    expect(young.more).toEqual([]);
    const core = more({ type: 'invaderCore', user: '2', level: 2, templateName: 'bunker2', depositType: 'biomass', deployTime: 1428, nextExpandTime: 4928, strongholdId: 'W1N1_1', strongholdBehavior: 'bunker2', effects: [] });
    expect(core.rows).toEqual(expect.arrayContaining([['Level', '2'], ['Stronghold', 'bunker2'], ['Deposit', 'Biomass'], ['Deploys in', '428 ticks'], ['Expands in', '3928 ticks']]));
    expect(core.more).toEqual([]);
    const nuke = more({ type: 'nuke', launchRoomName: 'W2N2', landTime: 1500 });
    expect(nuke.rows).toEqual(expect.arrayContaining([['From', 'W2N2'], ['Lands in', '500 ticks']]));
    // An unknown time field still reads as ticks, under a readable name.
    expect(more({ type: 'road', someNewTime: 1010 }).more).toEqual([['Some new', 'in 10 ticks']]);
  });
  it('shows a dropped resource with its amount, whatever it is', () => {
    // As the server sends it: type `energy`, the amount under the resource's name.
    for (const [res, name] of [['energy', 'Dropped energy'], ['H', 'Dropped hydrogen'], ['XGHO2', 'Dropped catalyzed ghodium alkalide'], ['power', 'Dropped power'], ['ops', 'Dropped ops']]) {
      const c = more({ type: 'energy', resourceType: res, [res]: 300 });
      expect(c.title).toBe(name);
      expect(c.store).toEqual([{ res, amount: 300 }]);
      expect(c.more).toEqual([]);
      expect(c.rows).toEqual([['ID', 'self']]);
    }
    expect(more({ type: 'resource', resourceType: 'O', amount: 7 }).store).toEqual([{ res: 'O', amount: 7 }]);
  });
  it('shows the level of a factory and how long it is operated', () => {
    const f = (o: object) => more({ type: 'factory', user: 'u1', ...o }).rows.filter((r) => r[0] === 'Level' || r[0] === 'Operated');
    expect(f({})).toEqual([['Level', 'none']]);
    expect(f({ level: 3 })).toEqual([['Level', '3'], ['Operated', 'no']]);
    // Servers send the effects as a list or by number.
    expect(f({ level: 3, effects: [{ power: 19, level: 3, endTime: 1412 }] })).toEqual([['Level', '3'], ['Operated', '412 ticks left']]);
    expect(f({ level: 3, effects: { 0: { power: 19, level: 3, endTime: 1412 } } })).toContainEqual(['Operated', '412 ticks left']);
    expect(f({ level: 3, effects: [{ power: 19, level: 3, endTime: 900 }, { power: 2, endTime: 2000 }] })).toContainEqual(['Operated', 'no']);
  });
  it('says where portals lead, what ruins were, and what others hold', () => {
    expect(more({ type: 'portal', destination: { room: 'W10N10', shard: 'shard2' } }).rows).toContainEqual(['Leads to', 'shard2 · W10N10']);
    expect(more({ type: 'portal', destination: { room: 'W20N20', x: 5, y: 6 } }).rows).toContainEqual(['Leads to', 'W20N20 (5, 6)']);
    const ruin = more({ type: 'ruin', user: 'u1', structure: { id: 'gone', type: 'storage', hits: 0, hitsMax: 10000, user: 'u1' }, destroyTime: 900, decayTime: 1200, store: { energy: 5000 } });
    expect(ruin.rows).toContainEqual(['Was', 'Storage']);
    expect(ruin.rows).toContainEqual(['Disappears in', '200 ticks']);
    expect(ruin.more).toEqual([]);
    expect(more({ type: 'powerBank', hits: 1, hitsMax: 2, power: 3000, decayTime: 2000 }).store).toEqual([{ res: 'power', amount: 3000 }]);
    expect(more({ type: 'observer', observeRoom: 'W3N3' }).rows).toContainEqual(['Observing', 'W3N3']);
    const pc = more({ type: 'powerCreep', name: 'Op', className: 'operator', level: 3, user: 'u1', powers: {}, spawnCooldownTime: null });
    expect(pc.rows).toContainEqual(['Class', 'Operator']);
    // Only the player's own link to the Power creeps tab.
    expect(pc.powerCreep).toEqual({ name: 'Op', user: 'u1' });
    expect(cardHtml(pc, false, 'u1')).toContain('data-powers="Op"');
    expect(cardHtml(pc, false, 'u2')).not.toContain('data-powers');
    expect(cardHtml(pc, false)).not.toContain('data-powers');
    expect(cardHtml(more({ type: 'creep', name: 'c', user: 'u1' }), false, 'u1')).not.toContain('data-powers');
  });
});
