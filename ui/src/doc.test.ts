// The API tab's descriptions: Markdown tables (with continued rows) and code fences.
import { describe, expect, it } from 'vitest';
import ref from './generated/api-ref.json';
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

describe('links to the official docs', () => {
  const anchor = (name: string) => ref.entries.find((e) => e.n === name)?.a;
  it('follow the docs where the types use another name', () => {
    expect(anchor('Creep.moveTo')).toBe('Creep.moveTo');
    expect(anchor('GameMap')).toBe('Game-map');
    expect(anchor('GameMap.getRoomStatus')).toBe('Game.map.getRoomStatus');
    expect(anchor('Market.deal')).toBe('Game.market.deal');
    expect(anchor('CPU.getUsed')).toBe('Game.cpu.getUsed');
    expect(anchor('CostMatrix.set')).toBe('PathFinder.CostMatrix.set');
  });
});
