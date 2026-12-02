// What the tile panel says about objects, and the names and order of resources.
import { describe, expect, it } from 'vitest';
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
    expect(c.store).toEqual([{ res: 'energy', amount: 50 }]);
  });
  it('names NPC owners and lists creeps first on a tile', () => {
    const cards = cardsAt([{ _id: 'r', type: 'road', x: 5, y: 5 }, { _id: 'k', type: 'creep', x: 5, y: 5, user: '3' }, { _id: 'o', type: 'road', x: 6, y: 5 }], {}, null, 5, 5);
    expect(cards.map((c) => c.kind || c.title)).toEqual(['Creep', 'Road']);
    expect(cards[0].rows).toContainEqual(['Owner', 'Source Keeper']);
  });
});
