import { describe, expect, it } from 'vitest';
import { bio, eulogy, role } from './personality';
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
    expect(eulogy('Bob', 't1', body('attack'), 50)).toContain('Bob, a warrior.');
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
});
