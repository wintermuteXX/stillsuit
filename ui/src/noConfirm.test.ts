import { describe, expect, it } from 'vitest';

// In the app the dialog plugin makes window.confirm async (it returns a promise, which is always "yes"), so a
// question asked with confirm() never stops anything. Questions go through ask() (ask.ts).
const sources = import.meta.glob(['./**/*.svelte', './**/*.ts', '!./**/mock.ts', '!./**/ask.ts', '!./**/bindings.ts', '!./**/*.test.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

describe('questions', () => {
  it('never use window.confirm', () => {
    expect(Object.keys(sources).length).toBeGreaterThan(20);
    const bad = Object.entries(sources)
      .filter(([, text]) => /(^|[^.\w]|window\.)confirm\(/m.test(text))
      .map(([file]) => file);
    expect(bad).toEqual([]);
  });
});
