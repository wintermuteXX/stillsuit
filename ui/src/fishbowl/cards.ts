// The cards of what is on a tile, as HTML.
import { groupStore, n, resourceName, type Card, type Held } from './objectInfo';
import { esc, escA } from './html';

const ICONS = 'https://s3.amazonaws.com/static.screeps.com/upload/mineral-icons/';
const PART_COLORS: Record<string, string> = { move: '#a9b7c6', work: '#ffe56d', carry: '#777', attack: '#f93842',
  ranged_attack: '#5d80b2', heal: '#65fd62', tough: '#fff', claim: '#b99cfb' };

/** One object. `bodyCircles`: a creep's parts as circles instead of boxes with counts. `player`: whose power creeps link to their powers. */
export function cardHtml(c: Card, bodyCircles: boolean, player: string | null = null) {
  const color = (part: string) => PART_COLORS[part] ?? '#888';
  const name = (part: string) => part.replace('_', ' ');
  const switcher = `<button class="bodystyle" data-bodystyle title="${bodyCircles ? 'Show the parts as boxes with counts' : 'Show every part as a circle, like the official client'}" aria-label="Switch how the body is shown">${bodyCircles ? '▭' : '●'}</button>`;
  const body = !c.body?.length
    ? ''
    : bodyCircles && c.parts?.length
      ? `<div class="body circles">${c.parts
          .map((p) => `<span class="dot${p.boost ? ' boosted' : ''}${p.hits <= 0 ? ' gone' : ''}" style="--c:${color(p.part)}" title="${esc(name(p.part))}${p.boost ? `, boosted (${esc(p.boost)})` : ''}${p.hits < 100 ? `, ${p.hits} hits` : ''}"></span>`)
          .join('')}${switcher}</div>`
      : `<div class="body">${c.body
          .map((b) => `<span class="part${b.boosted ? ' boosted' : ''}" style="border-color:${color(b.part)}" title="${esc(name(b.part))}${b.boosted ? `, ${b.boosted} boosted` : ''}">${esc(b.part.replace('_attack', ''))} <b>${b.count}</b>${b.boosted ? ` <span class="star">★${b.boosted}</span>` : ''}</span>`)
          .join('')}${switcher}</div>`;
  const rows = (r: [string, string][]) => r.map(([k, v]) => `<dt>${esc(k)}</dt><dd${k === 'ID' ? ' class="id" title="Click to copy"' : ''}>${esc(v)}</dd>`).join('');
  // The game's resource icons (as in the client); the full name shows on hover, the code if an icon is missing.
  // A few resources: a small table with names. Many: groups in the game's order, three aligned columns each.
  const icon = (h: Held) => `<img src="${ICONS}${encodeURIComponent(h.res)}.png" alt="${esc(h.res)}" />`;
  let store = '';
  if (c.store?.length && c.store.length <= 3) {
    store = `<table class="store-list">${groupStore(c.store)
      .flatMap((g) => g.items)
      .map((h) => `<tr><td>${icon(h)}</td><td>${esc(resourceName(h.res))}</td><td class="num">${esc(n(h.amount))}</td></tr>`)
      .join('')}</table>`;
  } else if (c.store?.length) {
    store = groupStore(c.store)
      .map(
        (g) => `<div class="store-group"><div class="store-label">${esc(g.label)}</div><div class="store-grid">${g.items
          .map((h) => `<span class="res" data-name="${esc(resourceName(h.res))}">${icon(h)}<span class="num">${esc(n(h.amount))}</span></span>`)
          .join('')}</div></div>`,
      )
      .join('');
  }
  const character = c.bio ? `<p class="bio">${esc(c.bio.line)}${c.bio.says ? ` <q>${esc(c.bio.says.replace(/^"|"$/g, ''))}</q>` : ''}</p>` : '';
  // Only the player's own are in the Power creeps tab.
  const powers = c.powerCreep && c.powerCreep.user === player
    ? `<button type="button" class="powers" data-powers="${escA(c.powerCreep.name)}" title="Its powers and their levels, in the Power creeps tab">Show powers</button>`
    : '';
  return `<section class="card"><h4>${esc(c.title)}${c.kind ? ` <small>${esc(c.kind)}</small>` : ''}</h4>${character}
    <dl>${rows(c.rows)}</dl>${store}${body}${powers}
    ${c.more.length ? `<details><summary>More</summary><dl>${rows(c.more)}</dl></details>` : ''}</section>`;
}
