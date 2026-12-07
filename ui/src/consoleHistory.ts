// The console's history: what was run, newest first, without repeats, kept in the UI's storage (so it is part of the
// settings export's view choices).

const KEY = 'stillsuit.console.history';
export const HISTORY_MAX = 200;

export function readHistory(): string[] {
  try {
    const h = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(h) ? h.filter((x) => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

export const writeHistory = (h: string[]) => localStorage.setItem(KEY, JSON.stringify(h));

/** The history with `expr` on top (moved there if it was in it already). */
export const withEntry = (h: string[], expr: string) => [expr, ...h.filter((x) => x !== expr)].slice(0, HISTORY_MAX);

/** One step of ↑ (+1) or ↓ (-1) through the history; -1 is what was being typed. */
export const step = (pos: number, dir: 1 | -1, length: number) => (dir === 1 ? Math.min(length - 1, pos + 1) : Math.max(-1, pos - 1));
