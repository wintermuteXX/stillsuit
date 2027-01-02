import { describe, expect, it } from 'vitest';
import { balanceLine, balanceSteps, changeKey, inOrder, parts } from './creditOrder';

const at = (s: number, tick: number, change: number, balance: number) => ({ date: new Date(s * 1000).toISOString(), tick, change, balance });

describe('the credit history in order', () => {
  // As the official server sent them: two fees and three purchases of one tick, mixed up.
  const older = at(1000, 1, 100, 1000);
  const fee1 = at(1003, 2, -10, 990);
  const fee2 = at(1003, 2, -5, 985);
  const buy1 = at(1003, 2, -20, 965);
  const buy2 = at(1003, 2, -200, 765);
  const buy3 = at(1003, 2, -100, 665);

  it('follows the balances within a tick', () => {
    expect(inOrder([buy3, buy1, buy2, fee1, fee2, older])).toEqual([buy3, buy2, buy1, fee2, fee1, older]);
    expect(inOrder([buy3, buy1, buy2, fee1, fee2])).toEqual([buy3, buy2, buy1, fee2, fee1]);
  });
  it('leaves what forms no chain, and other ticks, as they came', () => {
    const odd = [at(1003, 2, -1, 50), at(1003, 2, -1, 80), older];
    expect(inOrder(odd)).toEqual(odd);
    const ticks = [at(1006, 3, 5, 70), at(1003, 2, 5, 65)];
    expect(inOrder(ticks)).toEqual(ticks);
  });
  it('starts from the balance before when a tick ends where it began', () => {
    const up = at(1003, 2, 50, 1050);
    const down = at(1003, 2, -50, 1000);
    expect(inOrder([up, down, older])).toEqual([down, up, older]);
  });
  it('draws steps, one for a second', () => {
    expect(balanceSteps([buy3, buy2, buy1, fee2, fee1, older], 1010)).toEqual([[999.5, 900], [1000, 1000], [1002.5, 1000], [1003, 665], [1010, 665]]);
    expect(balanceSteps([], 5)).toEqual([]);
  });
  it('leaves a gap open', () => {
    const p = parts([buy1, fee2, older], [changeKey(fee2)]);
    expect(p).toEqual([[buy1, fee2], [older]]);
    expect(balanceLine(p, 1010)).toEqual({ points: [[999.5, 900], [1000, 1000], [1002.5, 990], [1003, 965], [1010, 965]], breaks: [1001.25] });
    expect(parts([fee2], [changeKey(fee2)])).toEqual([[fee2]]);
  });
});
