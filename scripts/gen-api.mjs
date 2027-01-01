// Builds the offline API reference for the API tab from the MIT-licensed type definitions (@types/screeps).
// Output: ui/src/generated/api-ref.json (not committed; made before `vite` runs).
//
// Each entry: { n: "Creep.moveTo", k: "method" | "property" | "interface" | "constant" | "function" | "type",
//   p: parent, s: [signatures], d: doc text, dep: deprecated, a: anchor in the official docs or null }.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const ts = require('typescript');
const root = dirname(dirname(fileURLToPath(import.meta.url)));
const typesPath = `${root}/node_modules/@types/screeps/index.d.ts`;
const typesPkg = JSON.parse(readFileSync(`${root}/node_modules/@types/screeps/package.json`, 'utf8'));
const anchors = new Set(JSON.parse(readFileSync(`${root}/scripts/api-anchors.json`, 'utf8')).anchors);
const text = readFileSync(typesPath, 'utf8');
const file = ts.createSourceFile('index.d.ts', text, ts.ScriptTarget.Latest, true);

// A JSDoc comment is a string or a list of text and {@link X} parts; links keep their target's name.
const commentText = (c) =>
  typeof c === 'string'
    ? c
    : (c ?? []).map((x) => (ts.isJSDocLink(x) || ts.isJSDocLinkCode(x) || ts.isJSDocLinkPlain(x) ? (x.text || x.name?.getText(file) || '') : x.text ?? '')).join('');

const docText = (node) => {
  const parts = [];
  let deprecated = false;
  for (const d of node.jsDoc ?? []) {
    const c = commentText(d.comment);
    if (c) parts.push(c);
    for (const t of d.tags ?? []) {
      if (t.tagName.text === 'deprecated') deprecated = true;
      if (['param', 'returns', 'return'].includes(t.tagName.text)) {
        const tc = commentText(t.comment);
        const name = t.name?.getText?.() ?? '';
        parts.push(`${t.tagName.text === 'param' ? `• ${name}` : 'Returns'}: ${tc}`.trim());
      }
    }
  }
  return { doc: parts.join('\n').replace(/\{@link ([^}]+)\}/g, '$1').trim(), deprecated };
};

// The signature without its doc comment, on one line where it is short.
const sig = (node) => node.getText(file).replace(/\s+/g, ' ').trim();

const entries = new Map();
const add = (e) => {
  const prev = entries.get(e.n);
  if (prev) {
    prev.s.push(...e.s);
    if (!prev.d && e.d) prev.d = e.d;
    return;
  }
  entries.set(e.n, e);
};
// Classes the types name differently from the docs: [the class's section, what its members start with].
const DOCS_NAMES = {
  CPU: ['Game.cpu', 'Game.cpu'],
  CostMatrix: ['PathFinder-CostMatrix', 'PathFinder.CostMatrix'],
  GameMap: ['Game-map', 'Game.map'],
  GlobalControlLevel: ['Game.gcl', 'Game.gcl'],
  GlobalPowerLevel: ['Game.gpl', 'Game.gpl'],
  MapVisual: ['Game-map-visual', 'Game.map-visual'],
  Market: ['Game-market', 'Game.market'],
  RoomTerrain: ['Room-Terrain', 'Room.Terrain'],
  Shard: ['Game-shard', 'Game.shard'],
  Spawning: ['StructureSpawn-Spawning', 'StructureSpawn.Spawning'],
  StoreBase: ['Store', 'Store'],
};
for (const [name, [section]] of Object.entries(DOCS_NAMES)) {
  if (!anchors.has(section)) throw new Error(`api-anchors.json has no "${section}" (for ${name})`);
}
const anchor = (name) => {
  if (anchors.has(name)) return name;
  const [parent, member] = name.split('.');
  const docs = Object.hasOwn(DOCS_NAMES, parent) ? DOCS_NAMES[parent] : null;
  const there = docs && (member ? `${docs[1]}.${member}` : docs[0]);
  return there && anchors.has(there) ? there : null;
};

for (const st of file.statements) {
  if (ts.isInterfaceDeclaration(st)) {
    const name = st.name.text;
    // Skip the "…Constructor" helper interfaces (they hold `new()` and `prototype`).
    if (name.endsWith('Constructor')) continue;
    const { doc, deprecated } = docText(st);
    add({ n: name, k: 'interface', p: null, s: [`interface ${name}${st.heritageClauses ? ' ' + st.heritageClauses.map((h) => h.getText(file)).join(' ') : ''}`], d: doc, dep: deprecated, a: anchor(name) });
    for (const m of st.members) {
      const mname = m.name?.getText?.(file);
      if (!mname || mname === 'prototype') continue;
      const kind = ts.isMethodSignature(m) ? 'method' : ts.isPropertySignature(m) ? 'property' : null;
      if (!kind) continue;
      const md = docText(m);
      const full = `${name}.${mname}`;
      add({ n: full, k: kind, p: name, s: [sig(m).replace(/^\/\*\*[\s\S]*?\*\/\s*/, '')], d: md.doc, dep: md.deprecated, a: anchor(full) });
    }
  } else if (ts.isVariableStatement(st)) {
    for (const d of st.declarationList.declarations) {
      const name = d.name.getText(file);
      const { doc, deprecated } = docText(st);
      const isConst = /^[A-Z0-9_]+$/.test(name);
      add({ n: name, k: isConst ? 'constant' : 'global', p: null, s: [sig(d)], d: doc, dep: deprecated, a: anchor(name) ?? (isConst ? 'Constants' : null) });
    }
  } else if (ts.isFunctionDeclaration(st) && st.name) {
    const { doc, deprecated } = docText(st);
    add({ n: st.name.text, k: 'function', p: null, s: [sig(st).replace(/^\/\*\*[\s\S]*?\*\/\s*/, '')], d: doc, dep: deprecated, a: anchor(st.name.text) });
  } else if (ts.isTypeAliasDeclaration(st)) {
    const { doc, deprecated } = docText(st);
    const s = sig(st).replace(/^\/\*\*[\s\S]*?\*\/\s*/, '');
    add({ n: st.name.text, k: 'type', p: null, s: [s.length > 400 ? s.slice(0, 400) + ' …' : s], d: doc, dep: deprecated, a: null });
  }
}

const out = {
  source: `@types/screeps ${typesPkg.version} (MIT, typed-screeps contributors)`,
  docs: 'https://docs.screeps.com/api/',
  entries: [...entries.values()].sort((a, b) => a.n.localeCompare(b.n)),
};
mkdirSync(`${root}/ui/src/generated`, { recursive: true });
writeFileSync(`${root}/ui/src/generated/api-ref.json`, JSON.stringify(out));
const kinds = out.entries.reduce((m, e) => ((m[e.k] = (m[e.k] ?? 0) + 1), m), {});
console.log(`api-ref: ${out.entries.length} entries ${JSON.stringify(kinds)}, ${out.entries.filter((e) => e.a).length} linked to the docs`);
