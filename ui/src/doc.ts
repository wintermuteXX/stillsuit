// Turns the type definitions' description text into blocks (paragraphs, Markdown tables, code fences) and
// highlights code. highlight.js escapes its input, so its output is safe to insert as HTML.
import hljs from 'highlight.js/lib/core';
import javascript from 'highlight.js/lib/languages/javascript';
import typescript from 'highlight.js/lib/languages/typescript';

hljs.registerLanguage('javascript', javascript);
hljs.registerLanguage('typescript', typescript);

export type Block =
  | { kind: 'text'; text: string }
  | { kind: 'code'; code: string; lang: string }
  | { kind: 'table'; head: string[] | null; rows: string[][] };

const cells = (line: string) => {
  let l = line.trim().replace(/^\|/, '');
  if (l.endsWith('|')) l = l.slice(0, -1);
  return l.split('|').map((c) => c.trim());
};

/** Markdown table lines to rows. Rows with an empty first cell continue the row above (as in `Source`). */
function table(lines: string[]): Block {
  const rows: string[][] = [];
  let head: string[] | null = null;
  lines.forEach((line, i) => {
    const c = cells(line);
    // The delimiter row: every cell only dashes (one is enough in Markdown), with optional colons for alignment.
    if (c.every((x) => /^:?-+:?$/.test(x))) return;
    if (i === 0) {
      head = c.some((x) => x) ? c : null;
      return;
    }
    const prev = rows[rows.length - 1];
    if (prev && !c[0]) {
      c.forEach((x, j) => x && (prev[j] = prev[j] ? `${prev[j]}\n${x}` : x));
    } else rows.push(c);
  });
  return { kind: 'table', head, rows };
}

export function blocks(d: string): Block[] {
  const out: Block[] = [];
  const lines = d.split('\n');
  let text: string[] = [];
  const flush = () => {
    const t = text.join('\n').trim();
    if (t) out.push({ kind: 'text', text: t });
    text = [];
  };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const fence = line.trim().match(/^```(\w*)/);
    if (fence) {
      flush();
      const code: string[] = [];
      for (i++; i < lines.length && !lines[i].trim().startsWith('```'); i++) code.push(lines[i]);
      out.push({ kind: 'code', code: code.join('\n'), lang: fence[1] === 'js' || !fence[1] ? 'javascript' : fence[1] });
    } else if (line.trim().startsWith('|')) {
      flush();
      const t: string[] = [];
      for (; i < lines.length && lines[i].trim().startsWith('|'); i++) t.push(lines[i]);
      i--;
      out.push(table(t));
    } else text.push(line);
  }
  flush();
  return out;
}

export function highlight(code: string, lang = 'javascript'): string {
  return hljs.highlight(code, { language: hljs.getLanguage(lang) ? lang : 'javascript', ignoreIllegals: true }).value;
}
