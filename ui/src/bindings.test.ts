import { describe, expect, it } from 'vitest';
import bindings from './bindings.ts?raw';
import mock from './mock.ts?raw';

// bindings.ts is generated from the Rust commands (cargo test checks it is up to date); the demo (?mock) answers by
// command name, so a renamed or removed command shows up here instead of as a silent "unknown command" in the demo.
describe('bindings', () => {
  it('the demo answers only commands the app has', () => {
    const commands = new Set([...bindings.matchAll(/__TAURI_INVOKE<.*?>\("(\w+)"/g)].map((m) => m[1]));
    expect(commands.size).toBeGreaterThan(100);
    const unknown = [...mock.matchAll(/case '(\w+)':/g)].map((m) => m[1]).filter((c) => !commands.has(c));
    expect(unknown).toEqual([]);
  });
});
