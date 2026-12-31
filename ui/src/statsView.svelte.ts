// What the Stats tab's Overview and Rooms share: the time range (kept), the part zoomed into, and the events to mark.
import type { Marker, Range } from './chart';

export const RANGES = [
  { id: '6h', label: '6 h', secs: 6 * 3600 },
  { id: '24h', label: '24 h', secs: 86400 },
  { id: '7d', label: '7 days', secs: 7 * 86400 },
  { id: '30d', label: '30 days', secs: 30 * 86400 },
];
const RKEY = 'stillsuit.stats.range';
const EKEY = 'stillsuit.stats.events';

export const view = $state({
  range: RANGES.find((r) => r.id === localStorage.getItem(RKEY)) ?? RANGES[1],
  zoom: null as Range | null,
  events: localStorage.getItem(EKEY) !== 'off',
  markers: [] as Marker[],
});

export function pickRange(r: (typeof RANGES)[number]) {
  view.range = r;
  view.zoom = null;
  localStorage.setItem(RKEY, r.id);
}
export function showEvents(on: boolean) {
  view.events = on;
  localStorage.setItem(EKEY, on ? 'on' : 'off');
}

export const compact = (v: number) =>
  Math.abs(v) >= 1e9 ? `${(v / 1e9).toFixed(2)}G` : Math.abs(v) >= 1e6 ? `${(v / 1e6).toFixed(2)}M` : Math.abs(v) >= 1e4 ? `${(v / 1e3).toFixed(0)}k` : Math.abs(v) >= 1e3 ? `${(v / 1e3).toFixed(1)}k` : v.toFixed(0);
