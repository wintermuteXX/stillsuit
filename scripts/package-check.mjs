#!/usr/bin/env node
// Starts a finished, installed STILLSUIT once and lets it check itself (ui/src/packageCheck.ts): every page, a picture
// through its own address scheme, a room of the world map, the demo room in the room view. Uses an empty config and data
// folder of its own, no server and no login; a STILLSUIT that is running is left alone. Works on Linux, Windows, macOS.
//   node scripts/package-check.mjs <path to the installed program> [--out <folder for the report and picture>]
// --webgl-optional: for a machine without graphics (GitHub's Intel Macs). Only if the app found no WebGL at all there,
// the room view counts as not checked instead of failed.
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const LIMIT = 240_000; // for a hang; the check itself takes under a minute
const args = process.argv.slice(2);
const at = args.indexOf('--out');
const outArg = at >= 0 ? args.splice(at, 2)[1] : null;
const optionalAt = args.indexOf('--webgl-optional');
const webglOptional = optionalAt >= 0 && args.splice(optionalAt, 1).length > 0;
const [program] = args;
if (!program || !existsSync(program)) {
  console.error(program ? `not found: ${program}` : 'usage: node scripts/package-check.mjs <program> [--out <folder>]');
  process.exit(2);
}

const tmp = mkdtempSync(join(tmpdir(), 'stillsuit-check-'));
const out = resolve(outArg ?? join(tmp, 'out'));
mkdirSync(out, { recursive: true });
const report = join(out, 'report.json');
rmSync(report, { force: true });
const env = { ...process.env, STILLSUIT_PACKAGE_CHECK: out, STILLSUIT_CONFIG_DIR: join(tmp, 'config'), STILLSUIT_DATA_DIR: join(tmp, 'data') };

let output = '';
const app = spawn(resolve(program), [], { env, stdio: ['ignore', 'pipe', 'pipe'] });
app.stdout.on('data', (d) => (output += d));
app.stderr.on('data', (d) => (output += d));
let hung = false;
const timer = setTimeout(() => {
  hung = true;
  app.kill('SIGKILL');
}, LIMIT);
const code = await new Promise((done) => {
  app.on('error', (e) => done(String(e)));
  app.on('exit', (c, signal) => done(c ?? signal));
});
clearTimeout(timer);

const problems = [];
const r = existsSync(report) ? JSON.parse(readFileSync(report, 'utf8')) : null;
const failed = r ? r.steps.filter((s) => !s.ok).map((s) => s.step) : [];
const unchecked = webglOptional && failed.includes('graphics') && failed.every((s) => s === 'graphics' || s === 'room view');
if (hung) problems.push(`no answer within ${LIMIT / 1000} seconds`);
else if (code !== 0 && !(unchecked && code === 1)) problems.push(`the app ended with ${code}`);
if (r) {
  console.log(`STILLSUIT ${r.version} on ${r.os} (${r.arch})`);
  for (const s of r.steps) console.log(`${s.ok ? 'ok    ' : 'FAILED'} ${s.step} (${s.ms} ms) ${s.ok ? JSON.stringify(s.result ?? '') : s.error}`);
  const wanted = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')).version;
  if (r.version !== wanted) problems.push(`this is version ${r.version}, not ${wanted}`);
  if (!r.ok && !unchecked) problems.push('a step failed');
} else if (!problems.length) problems.push('the app wrote no report');

if (problems.length) {
  console.error(`package check failed: ${problems.join('; ')}`);
  const log = join(tmp, 'data', 'logs', 'stillsuit.log');
  if (existsSync(log)) console.error(`--- the app's log ---\n${readFileSync(log, 'utf8').split('\n').slice(-40).join('\n')}`);
  if (output.trim()) console.error(`--- the app's output ---\n${output.split('\n').slice(-40).join('\n')}`);
} else console.log(unchecked ? 'package check passed, but the ROOM VIEW WAS NOT CHECKED: no WebGL on this machine' : 'package check passed');
try {
  rmSync(tmp, { recursive: true, force: true });
} catch {
  // Windows may still hold a file of the web view; the folder is a temporary one.
}
process.exit(problems.length ? 1 : 0);
