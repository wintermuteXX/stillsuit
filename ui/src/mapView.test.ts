import { expect, test } from 'vitest';
import { kindOf, nameOf, parseRoom } from './mapView';

test('room names and coordinates', () => {
  expect(parseRoom('E0S0')).toEqual({ x: 0, y: 0 });
  expect(parseRoom(' w0n0 ')).toEqual({ x: -1, y: -1 });
  expect(parseRoom('W7N3')).toEqual({ x: -8, y: -4 });
  expect(parseRoom('nowhere')).toBeNull();
  for (const name of ['W0N0', 'E0S0', 'W12S34', 'E100N9']) {
    const p = parseRoom(name)!;
    expect(nameOf(p.x, p.y)).toBe(name);
  }
});

test('what kind of room the name tells', () => {
  expect(kindOf('W10N20')).toBe('Crossroads (highway)');
  expect(kindOf('W10N3')).toBe('Highway');
  expect(kindOf('E15S25')).toBe('Sector centre');
  expect(kindOf('E14S26')).toBe('Source keeper room');
  expect(kindOf('E7S7')).toBeNull();
});
