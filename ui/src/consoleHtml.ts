// Console output as the Screeps client shows it: bots colour and lay out their logs with HTML (spans, tables, links,
// resource icons). Bot output is untrusted, so it goes through DOMPurify with a short list of formatting tags, and
// nothing in it can run code here:
// - `onclick` and `data-*` from the bot are never kept. Three well-known idioms of the official client are recognised instead and turned into
//   STILLSUIT actions: running a console command (`Console.sendCommand('…')`), filling the input (Ace `setValue('…')`)
//   and selecting an object (`RoomViewPendingSelector`, which also carries a room link).
// - Links: `#!/room/[shard/]W1N1` opens the room view, https links open in the browser; nothing navigates this window.
// - Styles: only layout and colour properties, no `url(...)`, no fixed positioning.
// - Images: only the official resource icons (static.screeps.com); others show their alt text.
import DOMPurify from 'dompurify';

const TAGS = ['span', 'font', 'b', 'i', 'u', 's', 'em', 'strong', 'small', 'big', 'sub', 'sup', 'br', 'hr', 'div', 'p', 'pre', 'code',
  'a', 'table', 'thead', 'tbody', 'tfoot', 'tr', 'td', 'th', 'caption', 'ul', 'ol', 'li', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'img', 'center'];
const ATTRS = ['style', 'color', 'title', 'alt', 'src', 'colspan', 'rowspan', 'align', 'valign', 'width', 'height', 'size',
  'data-run', 'data-fill', 'data-room', 'data-url', 'data-select'];
const STYLE_PROPS = new Set(['color', 'background', 'background-color', 'font-weight', 'font-style', 'font-size', 'font-family',
  'text-decoration', 'text-align', 'vertical-align', 'white-space', 'line-height', 'cursor', 'opacity', 'display',
  'width', 'min-width', 'max-width', 'height', 'border', 'border-top', 'border-bottom', 'border-left', 'border-right',
  'border-color', 'border-style', 'border-width', 'border-radius', 'border-collapse', 'border-spacing',
  'padding', 'padding-top', 'padding-bottom', 'padding-left', 'padding-right',
  'margin', 'margin-top', 'margin-bottom', 'margin-left', 'margin-right']);
const ICONS = 'https://s3.amazonaws.com/static.screeps.com/';
const ROOM_HREF = /^#!\/room\/(?:[\w-]+\/)?([WE]\d{1,3}[NS]\d{1,3})$/;
// Any `<` that does not start one of our tags is text (e.g. `(<runtime>:15:7)` in stack traces, `a < b`).
const STRAY_LT = new RegExp(`<(?!/?(?:${TAGS.join('|')})\\b)`, 'gi');

/** A JavaScript string literal (single or double quoted) starting at `s[i]`; returns its value. */
function literalAt(s: string, i: number): string | null {
  const q = s[i];
  if (q !== "'" && q !== '"') return null;
  let out = '';
  for (let j = i + 1; j < s.length; j++) {
    const c = s[j];
    if (c === '\\') {
      const n = s[++j];
      out += n === 'n' ? '\n' : n === 't' ? '\t' : n;
    } else if (c === q) return out;
    else out += c;
  }
  return null;
}

/** What a client `onclick` does, if it is one of the idioms STILLSUIT understands. `select`: the id of an object to
 *  select once its room shows (`…get('RoomViewPendingSelector').set('<id>')`, with a room link). */
export function clickAction(js: string): { run?: string; fill?: string; select?: string } {
  const pending = js.indexOf('RoomViewPendingSelector');
  if (pending >= 0) {
    const set = js.indexOf('.set(', pending);
    const v = set >= 0 ? literalAt(js, set + '.set('.length) : null;
    // Object ids are hex on the servers (letters, digits, - and _ allowed); anything else is not one.
    if (v != null && /^[\w-]{1,40}$/.test(v)) return { select: v };
  }
  const run = js.indexOf('sendCommand(');
  if (run >= 0) {
    const v = literalAt(js, run + 'sendCommand('.length);
    if (v != null) return { run: v };
  }
  const fill = js.indexOf('setValue(');
  if (fill >= 0) {
    const v = literalAt(js, fill + 'setValue('.length);
    if (v != null) return { fill: v };
  }
  return {};
}

function safeStyle(css: string): string {
  return css
    .split(';')
    .map((d) => d.trim())
    .filter((d) => {
      const at = d.indexOf(':');
      if (at < 0) return false;
      const prop = d.slice(0, at).trim().toLowerCase();
      const value = d.slice(at + 1).toLowerCase();
      return STYLE_PROPS.has(prop) && !/url\(|expression|@import|fixed|sticky|\\/.test(value);
    })
    .join(';');
}

const purify = DOMPurify(window);
// The action attributes are ours: written below from what was recognised, never taken from the bot's text. A bot
// that logs another player's text (a room sign, a creep name) would otherwise pass on a link that runs a command.
const ACTIONS = ['data-run', 'data-fill', 'data-room', 'data-url', 'data-select'];
purify.addHook('beforeSanitizeAttributes', (node) => {
  if (!(node instanceof Element)) return;
  for (const a of ACTIONS) node.removeAttribute(a);
  if (node.tagName === 'A') {
    const href = node.getAttribute('href') ?? '';
    const room = href.match(ROOM_HREF);
    if (room) node.setAttribute('data-room', room[1]);
    else if (/^https:\/\//i.test(href)) node.setAttribute('data-url', href);
    const click = clickAction(node.getAttribute('onclick') ?? '');
    if (click.run != null) node.setAttribute('data-run', click.run);
    if (click.fill != null) node.setAttribute('data-fill', click.fill);
    // Selecting needs the room to go to: only with a room link.
    if (click.select != null && room) node.setAttribute('data-select', click.select);
    if (click.run != null || click.fill != null) node.setAttribute('title', `${click.run != null ? 'Run' : 'Fill in'}: ${click.run ?? click.fill}`);
  }
  if (node.tagName === 'IMG' && !(node.getAttribute('src') ?? '').startsWith(ICONS)) node.removeAttribute('src');
});
purify.addHook('uponSanitizeAttribute', (_node, data) => {
  if (data.attrName === 'style') data.attrValue = safeStyle(data.attrValue);
});
purify.addHook('afterSanitizeAttributes', (node) => {
  if (node instanceof HTMLImageElement && !node.getAttribute('src')) node.replaceWith(document.createTextNode(node.getAttribute('alt') ?? ''));
});

const cache = new Map<string, string>();

/** Bot output (already unescaped) to safe HTML. */
export function consoleHtml(text: string): string {
  let out = cache.get(text);
  if (out == null) {
    out = purify.sanitize(text.replace(STRAY_LT, '&lt;'), { ALLOWED_TAGS: TAGS, ALLOWED_ATTR: ATTRS, ALLOW_DATA_ATTR: false }) as string;
    if (cache.size > 2000) cache.clear();
    cache.set(text, out);
  }
  return out;
}
