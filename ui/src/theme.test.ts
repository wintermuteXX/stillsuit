import { describe, expect, it } from 'vitest';
import { DEFAULT_ACCENT, accentShades, contrast, nearWarning, parseHex, readableOn, textOn } from './theme';

describe('theme colours', () => {
  it('parses six-digit hex only', () => {
    expect(parseHex('#f0b43c')).toEqual([240, 180, 60]);
    expect(parseHex('F0B43C')).toEqual([240, 180, 60]);
    expect(parseHex('#fff')).toBeNull();
    expect(parseHex('red')).toBeNull();
  });

  it('computes WCAG contrast', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 5);
    expect(contrast('#777777', '#777777')).toBeCloseTo(1, 5);
  });

  it('keeps the default shades', () => {
    expect(accentShades(null)).toEqual({ dark: DEFAULT_ACCENT, light: '#b97a00' });
    expect(accentShades('#F0B43C')).toEqual({ dark: DEFAULT_ACCENT, light: '#b97a00' });
  });

  it('makes a chosen colour readable in both modes', () => {
    for (const c of ['#f0b43c', '#5aa9e6', '#1a237e', '#ffff00', '#8bc34a', '#000000', '#ffffff']) {
      const { dark, light } = accentShades(c);
      expect(contrast(dark, '#121417')).toBeGreaterThanOrEqual(4.5);
      expect(contrast(light, '#ffffff')).toBeGreaterThanOrEqual(3);
    }
    // Already readable: unchanged.
    expect(readableOn('#5aa9e6', '#121417', 4.5)).toBe('#5aa9e6');
  });

  it('puts readable text on the highlight', () => {
    expect(textOn('#f0b43c')).toBe('#1a1a1a');
    expect(textOn('#1d4ed8')).toBe('#ffffff');
  });

  it('notices a highlight close to the warning colour', () => {
    expect(nearWarning('#e8a040')).toBe(true);
    expect(nearWarning('#5aa9e6')).toBe(false);
    expect(nearWarning(DEFAULT_ACCENT)).toBe(false);
  });
});
