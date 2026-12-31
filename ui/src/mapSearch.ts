// The world map's search: what a typed text may mean.
import { nameOf, parseRoom } from './mapView';

export type Known = { name: string; owned: string[]; reserved: string[] };
export type Hit =
  | { kind: 'room'; room: string }
  | { kind: 'player'; name: string; rooms: number; reserved: number }
  /** Nobody of exactly this name on the part of the map read so far: the server can tell. */
  | { kind: 'ask'; name: string };

/** The room of that name, then the known players whose name begins with or has the text, then the server. */
export function hits(text: string, known: Known[], most = 8): Hit[] {
  const q = text.trim().toLowerCase();
  if (!q) return [];
  const out: Hit[] = [];
  const room = parseRoom(q);
  if (room) out.push({ kind: 'room', room: nameOf(room.x, room.y) });
  const place = (k: Known) => (k.name.toLowerCase() === q ? 0 : k.name.toLowerCase().startsWith(q) ? 1 : 2);
  const found = known
    .filter((k) => k.name.toLowerCase().includes(q))
    .sort((a, b) => place(a) - place(b) || b.owned.length + b.reserved.length - (a.owned.length + a.reserved.length) || a.name.localeCompare(b.name));
  for (const k of found.slice(0, most)) out.push({ kind: 'player', name: k.name, rooms: k.owned.length, reserved: k.reserved.length });
  if (!found.some((k) => place(k) === 0)) out.push({ kind: 'ask', name: text.trim() });
  return out;
}

/** Centre and pixels per room to have all these rooms in view, no closer than `closest`. */
export function frame(rooms: string[], w: number, h: number, closest: number, farthest: number): { cx: number; cy: number; size: number } | null {
  const at = rooms.map(parseRoom).filter((p) => p != null);
  if (!at.length) return null;
  const xs = at.map((p) => p.x);
  const ys = at.map((p) => p.y);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs) + 1, Math.min(...ys), Math.max(...ys) + 1];
  // A room of space on each side.
  const fit = Math.min(w / (x1 - x0 + 2), h / (y1 - y0 + 2));
  return { cx: (x0 + x1) / 2, cy: (y0 + y1) / 2, size: Math.max(farthest, Math.min(closest, fit)) };
}
