import { describe, expect, it } from 'vitest';
import { isNewer } from './api';

describe('isNewer (server package versions)', () => {
  it('compares like the core', () => {
    expect(isNewer('4.3.4', '4.3.2')).toBe(true);
    expect(isNewer('4.10.0', '4.9.9')).toBe(true);
    expect(isNewer('4.3.0', '4.3.0-beta.11')).toBe(true);
    expect(isNewer('4.3.4', '4.3.4')).toBe(false);
    expect(isNewer('4.3.2', '4.3.4')).toBe(false);
    expect(isNewer('4.3.0-beta', '4.3.0')).toBe(false);
    expect(isNewer('garbage', '4.3.4')).toBe(false);
  });
});
