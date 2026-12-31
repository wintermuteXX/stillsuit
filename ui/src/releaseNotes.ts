// The release notes of a version, from its section of CHANGELOG.md (also the text of the release on GitHub).

/** Text with its marks: bold, code, or plain (links show their text only). */
export type Piece = { text: string; as?: 'b' | 'code' };
export type NotesLine = { kind: 'title' | 'item' | 'sub' | 'text'; pieces: Piece[] };

function pieces(text: string): Piece[] {
  return text
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .split(/(\*\*[^*]+\*\*|`[^`]+`)/)
    .filter(Boolean)
    .map((t): Piece => (t.startsWith('**') && t.length > 4 ? { text: t.slice(2, -2), as: 'b' } : t.startsWith('`') && t.length > 2 ? { text: t.slice(1, -1), as: 'code' } : { text: t }));
}

/** Date and lines of the version's section; null when there is none. */
export function releaseNotes(changelog: string, version: string): { date: string; lines: NotesLine[] } | null {
  const all = changelog.split(/\r?\n/);
  const start = all.findIndex((l) => l === `## ${version}` || l.startsWith(`## ${version} `));
  if (!version || start < 0) return null;
  const found: { kind: NotesLine['kind']; text: string }[] = [];
  let fresh = true; // the next plain line begins a paragraph instead of going on with the line before
  for (const l of all.slice(start + 1)) {
    if (l.startsWith('## ')) break;
    const item = /^(\s*)[-*] (.*)$/.exec(l);
    if (!l.trim()) fresh = true;
    else if (l.startsWith('#')) found.push({ kind: 'title', text: l.replace(/^#+\s*/, '') });
    else if (item) found.push({ kind: item[1] ? 'sub' : 'item', text: item[2] });
    else if (fresh || !found.length || found.at(-1)!.kind === 'title') found.push({ kind: 'text', text: l.trim() });
    else found.at(-1)!.text += ` ${l.trim()}`;
    if (l.trim()) fresh = false;
  }
  return { date: all[start].slice(3 + version.length).replace(/^\s*—\s*/, '').trim(), lines: found.map((f) => ({ kind: f.kind, pieces: pieces(f.text) })) };
}
