import { describe, expect, it } from 'vitest';
import { ago, Batch, isLimit, limitText, limitUntil, steps, type Loading } from './mapStatus';

const none = { done: 0, total: 0 };
const idle: Loading = { opening: false, blocks: none, terrain: none, badges: none, official: true };

describe('map status', () => {
  it('counts a batch and starts afresh after it', () => {
    const b = new Batch();
    b.add();
    b.add();
    b.finish();
    expect([b.total, b.done, b.left]).toEqual([2, 1, 1]);
    b.add();
    b.finish();
    b.finish();
    expect(b.left).toBe(0);
    b.add();
    expect([b.total, b.done]).toEqual([1, 0]);
  });
  it('says what is still missing', () => {
    expect(steps(idle)).toEqual([]);
    expect(steps({ ...idle, opening: true, blocks: { done: 0, total: 4 } })).toHaveLength(1);
    const s = steps({ ...idle, blocks: { done: 1, total: 4 }, terrain: { done: 5, total: 5 }, badges: { done: 2, total: 30 } });
    expect(s.map((x) => [x.done, x.total])).toEqual([[1, 4], [2, 30]]);
    expect(steps({ ...idle, official: false, terrain: { done: 0, total: 9 } })[0].text).toContain('Drawing');
  });
  it('tells a limit from other errors', () => {
    const e = "/api/game/map-stats: the server's limit is used up; allowed again at 14:05:09";
    expect(limitUntil(e)).toBe('14:05');
    expect(limitText(e)).toContain('at 14:05');
    expect(isLimit(`${e}`)).toBe(true);
    expect(isLimit('/api/game/map-stats: too many requests; the server asks to wait')).toBe(true);
    expect(isLimit('more than 100 requests a minute to screeps.com; try again in a minute')).toBe(true);
    expect(isLimit('connection refused')).toBe(false);
  });
  it('writes ages', () => {
    expect([ago(5_000), ago(12 * 60_000), ago(3.5 * 3_600_000), ago(50 * 3_600_000)]).toEqual(['just now', '12 min ago', '3 h ago', '2 days ago']);
  });
});
