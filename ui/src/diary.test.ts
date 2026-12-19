import { describe, expect, it } from 'vitest';
import { dayKey, tell, type Entry } from './diary';

const at = (y: number, m: number, d: number, h = 12) => Math.floor(new Date(y, m - 1, d, h).getTime() / 1000);
const e = (when: number, kind: string, more: Partial<Entry> = {}): Entry => ({ at: when, kind, room: 'W7N7', text: '', owner: null, level: null, theirs: null, ours: null, ...more });

describe('diary', () => {
  const now = at(2026, 12, 19, 18);

  it('tells a busy day', () => {
    const days = tell(
      [
        e(at(2026, 12, 19, 9), 'rcl', { level: 6 }),
        e(at(2026, 12, 19, 10), 'attack', { owner: 'Vex' }),
        e(at(2026, 12, 19, 11), 'attack', { owner: 'Vex', room: 'W8N7' }),
        e(at(2026, 12, 19, 12), 'battle-end', { owner: 'Vex', theirs: 4, ours: 1 }),
        e(at(2026, 12, 19, 13), 'room-gained', { room: 'W9N9' }),
      ],
      { gcl: [[at(2026, 12, 19, 1), 11.9], [at(2026, 12, 19, 17), 12.1]], creeps: [[at(2026, 12, 19, 5), 40], [at(2026, 12, 19, 6), 44]] },
      now,
      2,
      'en-GB',
    );
    expect(days).toHaveLength(1);
    expect(days[0].title).toMatch(/^Today, /);
    const text = days[0].lines.join(' ');
    expect(text).toContain('W7N7 reached level 6.');
    expect(text).toContain('Vex attacked twice, in W7N7 and W8N7.');
    expect(text).toContain('We won the fight for W7N7 against Vex: 4 of theirs down, 1 of ours.');
    expect(text).toContain('W9N9');
    expect(text).toContain('GCL 12 reached');
    expect(text).toContain('about 42 creeps');
    expect(days[0].quiet).toBe(false);
  });

  it('calls a day with only numbers quiet, and leaves out empty days', () => {
    const days = tell([], { creeps: [[at(2026, 12, 18, 8), 30]] }, now, 3, 'en-GB');
    expect(days).toHaveLength(1);
    expect(days[0].title).toMatch(/^Yesterday, /);
    expect(days[0].quiet).toBe(true);
    expect(days[0].lines).toHaveLength(2);
  });

  it('keys days by local date', () => {
    expect(dayKey(at(2026, 1, 2, 0))).toBe('2026-01-02');
    expect(dayKey(at(2026, 1, 2, 23))).toBe('2026-01-02');
  });
});
