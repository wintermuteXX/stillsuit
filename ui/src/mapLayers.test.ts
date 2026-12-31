import { expect, test } from 'vitest';
import { DEFAULT_SHOWS, GROUPS, isDefault, partOf, readShows } from './mapLayers';

test('the menu has every part once', () => {
  expect(GROUPS.flatMap((g) => g.parts.map((p) => p.part)).sort()).toEqual(Object.keys(DEFAULT_SHOWS).sort());
});

test('what was kept', () => {
  expect(readShows(null, null)).toEqual(DEFAULT_SHOWS);
  expect(isDefault(readShows('{broken', 'owners'))).toBe(true);
  // From the versions with one layer at a time.
  expect(readShows(null, 'minerals')).toEqual({ ...DEFAULT_SHOWS, mineralColors: true });
  expect(readShows(null, 'traffic')).toEqual({ ...DEFAULT_SHOWS, traffic: true });
  // What is kept wins; parts it does not know yet are as usual, strange values are left out.
  expect(readShows('{"badges":false,"sources":"no","other":true}', 'traffic')).toEqual({ ...DEFAULT_SHOWS, badges: false });
});

test('the part an object belongs to', () => {
  expect(['source', 'constructedWall', 'controller', 'mineral', 'creep', 'rampart'].map(partOf)).toEqual(['sources', 'roads', 'places', 'minerals', 'units', 'units']);
});
