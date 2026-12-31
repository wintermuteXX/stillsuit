import { describe, expect, it } from 'vitest';
import changelog from '../../CHANGELOG.md?raw';
import tauri from '../../src-tauri/tauri.conf.json';
import { releaseNotes } from './releaseNotes';

const text = `# Changelog

## unreleased

- Not yet

## 0.2.0 — 2026-12-02

A word
before.

### Added

- **Map** with \`zoom\`, see
  the [guide](docs/GUIDE.md).
  - by wheel

## 0.2.0-rc — x

- Other
`;

describe('release notes', () => {
  it('reads the section of one version', () => {
    const n = releaseNotes(text, '0.2.0')!;
    expect(n.date).toBe('2026-12-02');
    expect(n.lines.map((l) => [l.kind, l.pieces.map((p) => p.text).join('')])).toEqual([
      ['text', 'A word before.'], ['title', 'Added'], ['item', 'Map with zoom, see the guide.'], ['sub', 'by wheel'],
    ]);
    expect(n.lines[2].pieces.slice(0, 3)).toEqual([{ text: 'Map', as: 'b' }, { text: ' with ' }, { text: 'zoom', as: 'code' }]);
    expect([releaseNotes(text, '0.2'), releaseNotes(text, ''), releaseNotes(text, 'dev')]).toEqual([null, null, null]);
  });
  it('has notes for the version being built', () => {
    expect(releaseNotes(changelog, tauri.version)!.lines.length).toBeGreaterThan(0);
  });
});
