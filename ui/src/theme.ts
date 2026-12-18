// Appearance: light or dark (or the system's choice) and the highlight colour, for every window.
//
// Both are view choices in the UI's storage (`stillsuit.theme`, `stillsuit.accent`), so they go along with settings
// export/import and every window of the app sees them; a change in one window reaches the others by the `storage`
// event. The CSS reads `data-theme` on <html> and the `--accent*` variables set here.

export type Theme = 'auto' | 'light' | 'dark';
/** How a group of marks stands out (Settings → Appearance): grey like the rest, colourful, or own colours. */
export type CardColors = 'grey' | 'colourful' | 'custom';
export type ColorMode = CardColors;

/**
 * A group of things that can have colours of their own: the room data cards (Tools, Memory), the tags in Tests
 * (scenario, benchmark, duel, shipped) and the bot groups in Bots (mine, open-source). Stored as `<mode key>` and `<colour key>.<name>`; when not grey, <html> gets
 * `data-<attr>` and the CSS variables `--<prefix>-<name>`.
 */
export type ColorGroup = { modeKey: string; colorKey: string; attr: string; prefix: string; defaults: Record<string, string> };

export const THEME_KEY = 'stillsuit.theme';
export const ACCENT_KEY = 'stillsuit.accent';
export const CARDS_KEY = 'stillsuit.cardColors';
export const TOOLS_KEY = 'stillsuit.cardColor.tools';
export const MEMORY_KEY = 'stillsuit.cardColor.memory';
/** "Colourful": Tools brown, Memory green; also where own colours start. */
export const CARD_DEFAULTS = { tools: '#b07a45', memory: '#4fae6a' };
export const CARDS: ColorGroup = { modeKey: CARDS_KEY, colorKey: 'stillsuit.cardColor', attr: 'cards', prefix: 'card', defaults: CARD_DEFAULTS };
/** Tags in Tests: what kind a test is, and whether it ships with STILLSUIT. */
export const TAG_DEFAULTS = { scenario: '#3fc1b0', benchmark: '#5aa9e6', duel: '#e06c75', shipped: '#b18cf0' };
export const TAGS: ColorGroup = { modeKey: 'stillsuit.tagColors', colorKey: 'stillsuit.tagColor', attr: 'tags', prefix: 'tag', defaults: TAG_DEFAULTS };
/** The two kinds of bots in the Bots tab: your own, and the open-source ones STILLSUIT can fetch. */
export const BOT_DEFAULTS = { mine: '#5aa9e6', open: '#b18cf0' };
export const BOTS: ColorGroup = { modeKey: 'stillsuit.botColors', colorKey: 'stillsuit.botColor', attr: 'bots', prefix: 'bots', defaults: BOT_DEFAULTS };
const GROUPS = [CARDS, TAGS, BOTS];
/** The default highlight colour (on dark; app.css has its light-mode shade). */
export const DEFAULT_ACCENT = '#f0b43c';
/** Offered in Settings → Appearance; any other colour comes from the colour picker. */
export const PRESETS = ['#f0b43c', '#5aa9e6', '#7c8cf8', '#b18cf0', '#f07aa8', '#3fc1b0', '#8bc34a', '#a7b4c2'];
/** The warning colour (app.css `--warn`, dark and light); a highlight too close to it hides warnings. */
const WARN = ['#e5a442', '#a86a00'];
const DARK_BG = '#121417';
const LIGHT_BG = '#ffffff';
const DARK_TEXT = '#1a1a1a';

type Rgb = [number, number, number];

export function parseHex(s: string): Rgb | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(s.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function hex([r, g, b]: Rgb): string {
  return '#' + [r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
}

function luminance([r, g, b]: Rgb): number {
  const lin = (v: number) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** WCAG contrast ratio of two colours (1 to 21). */
export function contrast(a: string, b: string): number {
  const la = luminance(parseHex(a)!);
  const lb = luminance(parseHex(b)!);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function mix(a: Rgb, b: Rgb, t: number): Rgb {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

/** `color` moved towards white (on dark) or black (on light) just far enough to reach `ratio` against `bg`. */
export function readableOn(color: string, bg: string, ratio: number): string {
  const c = parseHex(color);
  if (!c) return color;
  if (contrast(color, bg) >= ratio) return hex(c);
  const toward: Rgb = luminance(parseHex(bg)!) < 0.5 ? [255, 255, 255] : [0, 0, 0];
  for (let t = 0.05; t <= 1; t += 0.05) {
    const out = hex(mix(c, toward, t));
    if (contrast(out, bg) >= ratio) return out;
  }
  return hex(toward);
}

/** Text on a highlight-coloured background (a primary button): dark or white, whichever reads better. */
export function textOn(color: string): string {
  return contrast(color, DARK_TEXT) >= contrast(color, '#ffffff') ? DARK_TEXT : '#ffffff';
}

/** The highlight as used on dark and on light backgrounds. The default colour keeps its hand-picked shades. */
export function accentShades(color: string | null): { dark: string; light: string } {
  if (!color || !parseHex(color) || color.toLowerCase() === DEFAULT_ACCENT) return { dark: DEFAULT_ACCENT, light: '#b97a00' };
  // Highlight text (links, the active tab) must stay readable: 4.5:1 on the dark background, 3:1 on white (as the
  // default's light shade).
  return { dark: readableOn(color, DARK_BG, 4.5), light: readableOn(color, LIGHT_BG, 3) };
}

/** Whether a chosen highlight colour is hard to tell from the warning colour (the default is close by design). */
export function nearWarning(color: string): boolean {
  const c = parseHex(color);
  if (!c || color.toLowerCase() === DEFAULT_ACCENT) return false;
  return WARN.some((w) => {
    const d = parseHex(w)!;
    return Math.hypot(c[0] - d[0], c[1] - d[1], c[2] - d[2]) < 70;
  });
}

export function storedTheme(): Theme {
  const v = localStorage.getItem(THEME_KEY);
  return v === 'light' || v === 'dark' ? v : 'auto';
}

export function storedColors(g: ColorGroup): { mode: ColorMode; colors: Record<string, string> } {
  const v = localStorage.getItem(g.modeKey);
  const mode: ColorMode = v === 'colourful' || v === 'custom' ? v : 'grey';
  const colors: Record<string, string> = {};
  for (const [name, d] of Object.entries(g.defaults)) {
    const c = localStorage.getItem(`${g.colorKey}.${name}`);
    colors[name] = c && parseHex(c) ? c.toLowerCase() : d;
  }
  return { mode, colors };
}

/** The colours in use, or null for grey. */
export function groupColors(g: ColorGroup): Record<string, string> | null {
  const s = storedColors(g);
  return s.mode === 'grey' ? null : s.mode === 'colourful' ? { ...g.defaults } : s.colors;
}

export function setColors(g: ColorGroup, mode: ColorMode, own?: Record<string, string>) {
  if (mode === 'grey') localStorage.removeItem(g.modeKey);
  else localStorage.setItem(g.modeKey, mode);
  for (const [name, c] of Object.entries(own ?? {})) if (name in g.defaults && parseHex(c)) localStorage.setItem(`${g.colorKey}.${name}`, c.toLowerCase());
  applyAppearance();
}

export function storedCards(): { mode: CardColors; tools: string; memory: string } {
  const s = storedColors(CARDS);
  return { mode: s.mode, tools: s.colors.tools, memory: s.colors.memory };
}

export function cardColors(): { tools: string; memory: string } | null {
  return groupColors(CARDS) as { tools: string; memory: string } | null;
}

export function storedAccent(): string | null {
  const v = localStorage.getItem(ACCENT_KEY);
  return v && parseHex(v) ? v.toLowerCase() : null;
}

const systemLight = () => window.matchMedia?.('(prefers-color-scheme: light)').matches ?? false;

/** Puts the stored choices on this window's document. */
export function applyAppearance(doc: Document = document) {
  const theme = storedTheme();
  const mode = theme === 'auto' ? (systemLight() ? 'light' : 'dark') : theme;
  const root = doc.documentElement;
  root.dataset.theme = mode;
  const { dark, light } = accentShades(storedAccent());
  const accent = mode === 'light' ? light : dark;
  // `--accent-dark`: the highlight on a dark surface, for the room view (always dark).
  for (const [k, v] of [['--accent', accent], ['--accent-text', textOn(accent)], ['--accent-dark', dark]] as const) root.style.setProperty(k, v);
  // Colour groups (room data cards, tags in Tests): unset means grey like the rest.
  for (const g of GROUPS) {
    const colors = groupColors(g);
    if (colors) root.dataset[g.attr] = 'on';
    else delete root.dataset[g.attr];
    for (const name of Object.keys(g.defaults)) {
      const k = `--${g.prefix}-${name}`;
      if (colors) root.style.setProperty(k, colors[name]);
      else root.style.removeProperty(k);
    }
  }
  nativeTheme(theme);
}

let lastNative: Theme | undefined;
/** The window frame (title bar) follows too, where the system lets it. */
function nativeTheme(theme: Theme) {
  if (theme === lastNative || !('__TAURI_INTERNALS__' in window)) return;
  lastNative = theme;
  import('@tauri-apps/api/window')
    .then(({ getCurrentWindow }) => getCurrentWindow().setTheme(theme === 'auto' ? null : theme))
    .catch(() => {});
}

export function setTheme(theme: Theme) {
  if (theme === 'auto') localStorage.removeItem(THEME_KEY);
  else localStorage.setItem(THEME_KEY, theme);
  applyAppearance();
}

export function setAccent(color: string | null) {
  if (!color || !parseHex(color) || color.toLowerCase() === DEFAULT_ACCENT) localStorage.removeItem(ACCENT_KEY);
  else localStorage.setItem(ACCENT_KEY, color.toLowerCase());
  applyAppearance();
}

/** Applies now and keeps following: the system's setting (for Auto) and changes made in another window. */
export function watchAppearance() {
  applyAppearance();
  window.matchMedia?.('(prefers-color-scheme: light)').addEventListener('change', () => applyAppearance());
  window.addEventListener('storage', (e) => {
    if (e.key === null || e.key === THEME_KEY || e.key === ACCENT_KEY || e.key?.startsWith('stillsuit.card') || e.key?.startsWith('stillsuit.tag')) applyAppearance();
  });
}
