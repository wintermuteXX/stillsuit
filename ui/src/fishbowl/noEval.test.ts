import { describe, expect, it } from 'vitest';
import main from '../../index.html?raw';
import roomView from '../../fishbowl.html?raw';

// The app's security rules apply only to built apps, never under `tauri dev`: what they break has to be caught here.
describe('pages under the installed app\'s rules', () => {
  it.each([['index.html', main], ['fishbowl.html', roomView]])('%s has no inline styles or scripts', (_file, html) => {
    expect(html).toContain('<script');
    expect(html).not.toMatch(/<style|\sstyle=|\son\w+=/);
    for (const tag of html.match(/<script[^>]*>/g) ?? []) expect(tag).toContain('src=');
  });
});
