import { describe, expect, it } from 'vitest';
import { byRoom, curve, groupMarkers, hourAverage, inView, levelUps, nearest, niceTicks, pieces, timeTicks, valueRange, type Point } from './chart';

describe('axes', () => {
  it('has round steps within the range', () => {
    expect(niceTicks(0, 10)).toEqual([0, 2.5, 5, 7.5, 10]);
    expect(niceTicks(11.2, 11.9)).toEqual([11.2, 11.4, 11.6, 11.8]);
    expect(niceTicks(98_000, 702_000)).toEqual([200_000, 400_000, 600_000]);
    expect(niceTicks(5, 5)).toEqual([5]);
  });
  it('gives values air, but not below 0', () => {
    expect(valueRange([])).toEqual({ lo: 0, hi: 1 });
    expect(valueRange([1, 100]).lo).toBe(0);
    expect(valueRange([50, 100]).lo).toBeCloseTo(47);
    expect(valueRange([50, 100], true).lo).toBe(0);
    expect(valueRange([0, 0])).toEqual({ lo: 0, hi: 1 });
    expect(valueRange([-5, 5]).lo).toBeLessThan(-5);
  });
  it('has round local times', () => {
    const from = new Date(2026, 11, 30, 10, 7).getTime() / 1000;
    const hours = timeTicks(from, from + 86400);
    expect(hours.length).toBeLessThanOrEqual(6);
    expect(hours.every((t) => new Date(t * 1000).getMinutes() === 0 && new Date(t * 1000).getHours() % 6 === 0)).toBe(true);
    const days = timeTicks(from, from + 30 * 86400);
    expect(days.length).toBeGreaterThan(2);
    expect(days.every((t) => new Date(t * 1000).getHours() === 0)).toBe(true);
  });
});

describe('lines', () => {
  const pts: Point[] = [[0, 1], [10, 2], [100, 3], [110, 4]];
  it('are open where nothing was recorded', () => {
    expect(pieces(pts, 20).map((p) => p.length)).toEqual([2, 2]);
    expect(pieces([], 20)).toEqual([]);
  });
  it('never swing past their values', () => {
    const ys = [...curve([[0, 0], [10, 100], [20, 100], [30, 0]]).matchAll(/,(-?[\d.]+)/g)].map((m) => +m[1]);
    expect(Math.min(...ys)).toBeGreaterThanOrEqual(0);
    expect(Math.max(...ys)).toBeLessThanOrEqual(100);
    expect(curve([[5, 5], [5, 7]])).not.toContain('NaN');
  });
  it('are cut to the view with their neighbours', () => {
    expect(inView(pts, { from: 50, to: 105 })).toEqual([[10, 2], [100, 3], [110, 4]]);
    expect(inView(pts, { from: 200, to: 300 })).toEqual([[110, 4]]);
    expect(nearest(pts, 60)).toEqual([100, 3]);
    expect(nearest(pts, 54)).toEqual([10, 2]);
    expect(nearest([], 1)).toBeUndefined();
  });
});

it('averages over the hour, once there is half of one', () => {
  const looks = Array.from({ length: 20 }, (_, i): Point => [i * 300, i % 2 ? 100 : 0]);
  const a = hourAverage(looks);
  expect(a[0][0]).toBe(1800);
  expect(a.every(([, v]) => v > 40 && v < 60)).toBe(true);
  const hourly: Point[] = [[0, 10], [3600, 20], [7200, 30]];
  expect(hourAverage(hourly).map((p) => p[0])).toEqual([0, 3600, 7200]);
});

describe('events', () => {
  it('finds level-ups, also in hourly averages', () => {
    expect(levelUps('W1N1', [[0, 5], [1, 5.4], [2, 6], [3, 6]])).toEqual([{ t: 2, kind: 'rcl', text: 'W1N1 reached level 6' }]);
  });
  it('shares a sign when close, the most serious', () => {
    const g = groupMarkers([{ t: 5, kind: 'rcl', text: '' }, { t: 0, kind: 'attack', text: '' }, { t: 90, kind: 'rcl', text: '' }], (t) => t);
    expect(g.map((x) => [x.kind, x.list.length])).toEqual([['attack', 2], ['rcl', 1]]);
  });
});

it('tells rooms and shards apart', () => {
  const r = byRoom({ 'W1N1/creeps@shard3': [[1, 2]], 'W1N1/level@shard3': [[1, 5]], 'W1N1/creeps': [[1, 3]], cpu: [[1, 1]] });
  expect(r.map((x) => [x.key, x.shard, Object.keys(x.values)])).toEqual([['W1N1@shard3', 'shard3', ['creeps', 'level']], ['W1N1', null, ['creeps']]]);
});
