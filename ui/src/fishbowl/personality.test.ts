import { describe, expect, it } from 'vitest';
import { bio, eulogy, fill, merge, role, DEFAULTS } from './personality';
import { describe as card } from './objectInfo';

const body = (...t: string[]) => t.map((type) => ({ type }));

describe('personality', () => {
  it('reads the role from the body', () => {
    expect(role(body('work', 'work', 'carry', 'move'))).toBe('miner');
    expect(role(body('work', 'carry', 'carry', 'move'))).toBe('worker');
    expect(role(body('carry', 'carry', 'move'))).toBe('hauler');
    expect(role(body('attack', 'heal', 'move'))).toBe('fighter');
    expect(role(body('heal', 'heal', 'move'))).toBe('healer');
    expect(role(body('claim', 'move'))).toBe('claimer');
    expect(role(body('move'))).toBe('scout');
  });

  it('gives the same creep the same character, and others others', () => {
    const b = body('work', 'carry', 'carry', 'move');
    expect(bio('abc123', b)).toEqual(bio('abc123', b));
    const lines = new Set(Array.from({ length: 40 }, (_, i) => bio(`id${i}`, b).line));
    expect(lines.size).toBeGreaterThan(15);
    expect(bio('abc123', b).line).toMatch(/^An? .+ worker who .+\.$/);
  });

  it('writes a eulogy for a tombstone', () => {
    expect(eulogy('Harvester7', 't1', body('work', 'move'), 0)).toMatch(/^Here lies Harvester7, a miner\. /);
    expect(eulogy('Bob', 't1', body('attack'), 50)).toContain('Bob, a fighter.');
    expect(eulogy('Bob', 't1', body('attack'), 50)).toContain('still carried 50');
  });

  it('shows up on the cards', () => {
    const creep = card({ _id: 'c1', type: 'creep', x: 1, y: 1, name: 'Hauler3', body: [{ type: 'carry', hits: 100 }, { type: 'move', hits: 100 }] }, {}, 10);
    expect(creep.bio?.line).toContain('hauler');
    expect(creep.bio?.says).toBeTruthy();
    const tomb = card({ _id: 't9', type: 'tombstone', x: 1, y: 1, creepName: 'Hauler3', creepBody: ['carry', 'move'], store: { energy: 20 } }, {}, 10);
    expect(tomb.bio?.line).toMatch(/^Here lies Hauler3, a hauler\. It still carried 20/);
    expect(card({ _id: 's', type: 'spawn', x: 1, y: 1 }, {}, 10).bio).toBeUndefined();
  });

  it('fills templates with a or an by the next word', () => {
    expect(fill('{A} {temper} {job}.', { temper: 'odd', job: 'miner' })).toBe('An odd miner.');
    expect(fill('{A} {temper} {job}.', { temper: 'calm', job: 'miner' })).toBe('A calm miner.');
    expect(fill('Here lies {name}, {a} {job}.', { name: 'X', job: 'explorer' })).toBe('Here lies X, an explorer.');
    expect(fill('{unknown} stays', {})).toBe('{unknown} stays');
  });

  it("adds a bot's texts, or uses only them", () => {
    const added = merge({ temper: { miner: ['spice-drunk'] }, eulogy: ['Shai-Hulud took it.'] });
    expect(added.temper.miner).toContain('spice-drunk');
    expect(added.temper.miner).toContain('tireless');
    expect(added.eulogy).toHaveLength(DEFAULTS.eulogy.length + 1);
    const only = merge({ replace: true, temper: { any: ['stoic'] }, passion: { any: ['dreams of water'] }, says: { any: ['"Water is life."'] },
      jobs: { miner: 'spice harvester' }, eulogy: ['Its water returns to the tribe.'], bio: '{A} {temper} {job} that {passion}.', epitaph: '{name} the {job} is gone.' });
    const b = bio('c1', body('work', 'move'), { replace: true, temper: { any: ['stoic'] }, passion: { any: ['dreams of water'] }, says: { any: ['"Water is life."'] }, jobs: { miner: 'spice harvester' }, bio: '{A} {temper} {job} that {passion}.' });
    expect(b).toEqual({ line: 'A stoic spice harvester that dreams of water.', says: '"Water is life."' });
    expect(only.eulogy).toEqual(['Its water returns to the tribe.']);
    expect(eulogy('Paul', 't', body('work', 'move'), 0, { replace: true, jobs: { miner: 'spice harvester' }, eulogy: ['Its water returns to the tribe.'], epitaph: '{name} the {job} is gone.' }))
      .toBe('Paul the spice harvester is gone. Its water returns to the tribe.');
    // Replace without an "any" list keeps the defaults' general texts, so every role has something.
    expect(merge({ replace: true, temper: { miner: ['x'] } }).temper.any).toEqual(DEFAULTS.temper.any);
    // Junk is ignored.
    expect(merge({ temper: { any: [3 as unknown as string, ''] }, bio: '' } as never).bio).toBe(DEFAULTS.bio);
  });

  it('can be switched off', () => {
    const c = { _id: 'c1', type: 'creep', x: 1, y: 1, name: 'H', body: [{ type: 'carry', hits: 100 }] };
    expect(card(c, {}, 10, null).bio).toBeUndefined();
    expect(card(c, {}, 10, { texts: { replace: true, jobs: { hauler: 'water seller' } } }).bio?.line).toContain('water seller');
  });
});
