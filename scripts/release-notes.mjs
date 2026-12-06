// Prints the CHANGELOG.md section of a version: the text of its release and of the app's update notice.
//   node scripts/release-notes.mjs [version] [--release]
// Without a version: the one in src-tauri/tauri.conf.json. Fails when CHANGELOG.md has no section for it; with
// --release (the release workflow) also when the section is still marked "unreleased".
import { readFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const args = process.argv.slice(2);
const release = args.includes('--release');
const version = (args.find((a) => !a.startsWith('--')) ?? JSON.parse(readFileSync(`${root}/src-tauri/tauri.conf.json`, 'utf8')).version).replace(/^v/, '');

const lines = readFileSync(`${root}/CHANGELOG.md`, 'utf8').split('\n');
const start = lines.findIndex((l) => l.startsWith(`## ${version} `) || l === `## ${version}`);
if (start < 0) {
  console.error(`CHANGELOG.md has no section "## ${version}"`);
  process.exit(1);
}
if (release && /unreleased/i.test(lines[start])) {
  console.error(`CHANGELOG.md: ${version} is still marked unreleased; put the date in its heading before tagging`);
  process.exit(1);
}
let end = lines.findIndex((l, i) => i > start && l.startsWith('## '));
if (end < 0) end = lines.length;
// The body only: the release has its own title. Links to files in the repository become absolute, since the text
// is also shown outside GitHub (the update notice).
const repo = 'https://github.com/wintermuteXX/stillsuit/blob/main/';
// GitHub shows each line break of a release text, so wrapped lines are joined back into paragraphs and list items.
const out = [];
for (const l of lines.slice(start + 1, end)) {
  const prev = out.length ? out[out.length - 1] : '';
  const continues = l.trim() !== '' && prev.trim() !== '' && !/^\s*(?:[-*]|\d+\.)\s|^#/.test(l) && !prev.startsWith('#');
  if (continues) out[out.length - 1] = `${prev} ${l.trim()}`;
  else out.push(l);
}
const body = out.join('\n').trim().replace(/\]\((?!https?:|#)([^)]+)\)/g, `](${repo}$1)`);
console.log(body);
