import { describe, expect, it } from 'vitest';
import { latest } from './latest';

describe('latest', () => {
  it('takes the answer to the last question only, whichever comes first', async () => {
    const asked = latest();
    const got: string[] = [];
    const ask = async (what: string, ms: number) => {
      const mine = asked.next();
      await new Promise((r) => setTimeout(r, ms));
      if (mine()) got.push(what);
    };
    await Promise.all([ask('slow, of the profile before', 20), ask('quick, of the one picked now', 5)]);
    expect(got).toEqual(['quick, of the one picked now']);
  });

  it('drops all', () => {
    const asked = latest();
    const mine = asked.next();
    expect(mine()).toBe(true);
    asked.drop();
    expect(mine()).toBe(false);
  });
});
