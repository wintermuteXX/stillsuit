// The API tab's descriptions: Markdown tables (with continued rows) and code fences.
import { describe, expect, it } from 'vitest';
import { blocks, highlight } from './doc';

describe('API descriptions', () => {
  it('merges continued table rows (as in Source)', () => {
    const d = 'An energy source.\n\n|   |   |\n| - | - |\n| Energy amount | 4000 in center rooms\n|  | 3000 in an owned room\n| Regeneration | Every 300 ticks';
    const b = blocks(d);
    expect(b[0]).toEqual({ kind: 'text', text: 'An energy source.' });
    expect(b[1]).toEqual({ kind: 'table', head: null, rows: [['Energy amount', '4000 in center rooms\n3000 in an owned room'], ['Regeneration', 'Every 300 ticks']] });
  });
  it('finds code fences and highlights them safely', () => {
    const b = blocks('Example:\n```js\nconst a = "<b>";\n```');
    expect(b[1]).toEqual({ kind: 'code', code: 'const a = "<b>";', lang: 'javascript' });
    const html = highlight('const a = "<b>";');
    expect(html).toContain('hljs-keyword');
    expect(html).not.toContain('<b>');
  });
});
