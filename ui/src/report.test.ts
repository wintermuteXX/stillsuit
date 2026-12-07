import { describe, expect, it } from 'vitest';
import { bugReportUrl } from './report';

describe('bug report link', () => {
  it('opens the bug form with version and system filled in', () => {
    const u = new URL(bugReportUrl('0.4.1', 'Linux (x86_64)'));
    expect(u.origin + u.pathname).toBe('https://github.com/wintermuteXX/stillsuit/issues/new');
    expect(u.searchParams.get('template')).toBe('bug_report.yml');
    expect(u.searchParams.get('version')).toBe('STILLSUIT 0.4.1 on Linux (x86_64)');
  });
});
