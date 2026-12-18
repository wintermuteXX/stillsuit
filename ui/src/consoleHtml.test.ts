// @vitest-environment jsdom
// The console shows bot output as HTML. Bot output is untrusted: these lines try what a hostile or broken bot could
// send, and check that only formatting survives.
import { describe, expect, it } from 'vitest';
import { clickAction, consoleHtml } from './consoleHtml';

const dom = (html: string) => {
  const d = document.createElement('div');
  d.innerHTML = consoleHtml(html);
  return d;
};

describe('console HTML', () => {
  it('keeps formatting as the client shows it', () => {
    const d = dom('<span style="color:#f88;font-weight:bold">red</span> <b>b</b><br><table><tr><td>1</td></tr></table>');
    expect(d.querySelector('span')?.getAttribute('style')).toContain('color:#f88');
    expect(d.querySelector('b')).not.toBeNull();
    expect(d.querySelector('td')?.textContent).toBe('1');
  });

  it('never keeps scripts or event handlers', () => {
    const d = dom('<script>alert(1)</script><img src=x onerror="alert(2)"><a href="javascript:alert(3)" onmouseover="x()">a</a><svg onload="alert(4)"></svg>');
    expect(d.querySelector('script')).toBeNull();
    expect(d.querySelector('svg')).toBeNull();
    for (const el of d.querySelectorAll('*')) {
      for (const a of el.attributes) expect(a.name.startsWith('on')).toBe(false);
    }
    expect(d.querySelector('a')?.getAttribute('href')).toBeNull();
    expect(d.innerHTML).not.toContain('javascript:');
  });

  it('drops dangerous styles but keeps harmless ones', () => {
    const d = dom('<span style="position:fixed;top:0;background:url(https://evil.example/x);color:red">s</span>');
    const style = d.querySelector('span')?.getAttribute('style') ?? '';
    expect(style).toContain('color:red');
    expect(style).not.toContain('url(');
    expect(style).not.toContain('fixed');
  });

  it('loads images only from the official icon host', () => {
    expect(dom('<img src="https://s3.amazonaws.com/static.screeps.com/upload/mineral-icons/energy.png" alt="energy">').querySelector('img')).not.toBeNull();
    const other = dom('<img src="https://evil.example/track.png" alt="[tracker]">');
    expect(other.querySelector('img')).toBeNull();
    expect(other.textContent).toBe('[tracker]');
  });

  it('keeps a stray < as text (stack traces)', () => {
    expect(dom('at loop (<runtime>:15:7) a < b').textContent).toBe('at loop (<runtime>:15:7) a < b');
  });

  it('turns room links and client idioms into app actions', () => {
    const room = dom('<a href="#!/room/shard3/W5N8">W5N8</a>').querySelector('a')!;
    expect(room.dataset.room).toBe('W5N8');
    const run = dom(`<a onclick="var i=angular.element(document.body).injector();i.get('Console').sendCommand('Game.time',1)">t</a>`).querySelector('a')!;
    expect(run.dataset.run).toBe('Game.time');
    expect(run.getAttribute('onclick')).toBeNull();
  });

  it('never takes action attributes from the bot text', () => {
    const d = dom('<a data-run="Game.market.deal(\'x\',1)" data-fill="x" data-url="http://evil.example" data-room="W1N1">a</a><span data-run="y">s</span>');
    for (const el of d.querySelectorAll('*')) {
      for (const a of ['run', 'fill', 'url', 'room', 'select']) expect((el as HTMLElement).dataset[a]).toBeUndefined();
    }
    // A recognised idiom always says what a click does.
    const run = dom(`<a data-run="evil()" onclick="i.get('Console').sendCommand('Game.time')">t</a>`).querySelector('a')!;
    expect(run.dataset.run).toBe('Game.time');
    expect(run.title).toBe('Run: Game.time');
  });

  it('reads the commands out of the client idioms', () => {
    expect(clickAction(`i.get('Console').sendCommand('os.plan.show(\\'W1N1\\')',x)`)).toEqual({ run: "os.plan.show('W1N1')" });
    expect(clickAction(`d.setValue("Game.rooms['W1N4']",1)`)).toEqual({ fill: "Game.rooms['W1N4']" });
    expect(clickAction('alert(1)')).toEqual({});
    expect(clickAction(`angular.element($('body')).injector().get('RoomViewPendingSelector').set('5bbcab1d9099fc012e63a3f1')`))
      .toEqual({ select: '5bbcab1d9099fc012e63a3f1' });
    expect(clickAction(`x.get('RoomViewPendingSelector').set('a b')`)).toEqual({});
  });

  it('selects an object only together with its room link', () => {
    const sel = `angular.element($('body')).injector().get('RoomViewPendingSelector').set('abc123')`;
    const a = dom(`<a href="#!/room/shard3/W1N1" onclick="${sel}">Harvester1</a>`).querySelector('a')!;
    expect(a.dataset.room).toBe('W1N1');
    expect(a.dataset.select).toBe('abc123');
    const lone = dom(`<a onclick="${sel}">Harvester1</a>`).querySelector('a')!;
    expect(lone.dataset.select).toBeUndefined();
  });
});
