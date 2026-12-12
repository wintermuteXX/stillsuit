import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

// In the app the dialog plugin makes window.confirm async (it returns a promise, which is always "yes"), so a
// question asked with confirm() never stops anything. Questions go through ask() (ask.ts).
function files(dir: string): string[] {
  return readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? files(p) : /\.(svelte|ts)$/.test(f) ? [p] : [];
  });
}

describe('questions', () => {
  it('never use window.confirm', () => {
    const dir = join(__dirname);
    const bad = files(dir)
      .filter((f) => !/(mock|ask|noConfirm\.test)\.ts$/.test(f))
      .filter((f) => /(^|[^.\w]|window\.)confirm\(/m.test(readFileSync(f, 'utf8')));
    expect(bad).toEqual([]);
  });
});
