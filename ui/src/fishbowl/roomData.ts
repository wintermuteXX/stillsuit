// What the server sends, made ready for the renderer.
import type { Users } from './types';

/** The terrain as the objects the renderer draws. */
export function terrainObjects(room: string, encoded: string) {
  const out: { type: string; room: string; x: number; y: number }[] = [];
  for (let i = 0; i < 2500; i++) {
    const v = encoded.charCodeAt(i) - 48;
    const x = i % 50;
    const y = (i / 50) | 0;
    if (v & 1) out.push({ type: 'wall', room, x, y });
    else if (v & 2) out.push({ type: 'swamp', room, x, y });
  }
  return out;
}

// The server sends no player colours; the renderer needs one per user for ramparts.
export function colourUsers(users: Users): Users {
  for (const u of Object.values(users)) {
    if (u.color || !u.username) continue;
    let h = 0;
    for (const c of u.username) h = (h * 31 + c.charCodeAt(0)) >>> 0;
    u.color = hsl(h % 360, 0.7, 0.55);
  }
  return users;
}
function hsl(h: number, s: number, l: number) {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const c = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(c * 255).toString(16).padStart(2, '0');
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}
