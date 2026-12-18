// Appearance: light or dark (or the system's choice) and the highlight colour, for every window.
//
// Both are view choices in the UI's storage (`stillsuit.theme`, `stillsuit.accent`), so they go along with settings
// export/import and every window of the app sees them; a change in one window reaches the others by the `storage`
// event. The CSS reads `data-theme` on <html> and the `--accent*` variables set here.

export type Theme = 'auto' | 'light' | 'dark';
/** How the Tools and Memory cards of the room data panel stand out: grey like the rest, colourful, or own colours. */
export type CardColors = 'grey' | 'colourful' | 'custom';

export const THEME_KEY = 'stillsuit.theme';
export const ACCENT_KEY = 'stillsuit.accent';
export const CARDS_KEY = 'stillsuit.cardColors';
export const TOOLS_KEY = 'stillsuit.cardColor.tools';
export const MEMORY_KEY = 'stillsuit.cardColor.memory';
/** "Colourful": Tools brown, Memory green; also where own colours start. */
export const CARD_DEFAULTS = { tools: '#b07a45', memory: '#4fae6a' };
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

export function storedCards(): { mode: CardColors; tools: string; memory: string } {
  const v = localStorage.getItem(CARDS_KEY);
  const mode: CardColors = v === 'colourful' || v === 'custom' ? v : 'grey';
  const own = (k: string, d: string) => {
    const c = localStorage.getItem(k);
    return c && parseHex(c) ? c.toLowerCase() : d;
  };
  return { mode, tools: own(TOOLS_KEY, CARD_DEFAULTS.tools), memory: own(MEMORY_KEY, CARD_DEFAULTS.memory) };
}

/** The colours the cards get, or null for grey. */
export function cardColors(): { tools: string; memory: string } | null {
  const s = storedCards();
  return s.mode === 'grey' ? null : s.mode === 'colourful' ? CARD_DEFAULTS : { tools: s.tools, memory: s.memory };
}

export function setCards(mode: CardColors, own?: { tools?: string; memory?: string }) {
  if (mode === 'grey') localStorage.removeItem(CARDS_KEY);
  else localStorage.setItem(CARDS_KEY, mode);
  if (own?.tools && parseHex(own.tools)) localStorage.setItem(TOOLS_KEY, own.tools.toLowerCase());
  if (own?.memory && parseHex(own.memory)) localStorage.setItem(MEMORY_KEY, own.memory.toLowerCase());
  applyAppearance();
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
  // The room data panel's Tools and Memory cards (roomView.css): unset means grey like the other cards.
  const cards = cardColors();
  if (cards) root.dataset.cards = 'on';
  else delete root.dataset.cards;
  for (const [k, v] of [['--card-tools', cards?.tools], ['--card-memory', cards?.memory]] as const) {
    if (v) root.style.setProperty(k, v);
    else root.style.removeProperty(k);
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
    if (e.key === null || e.key === THEME_KEY || e.key === ACCENT_KEY || e.key?.startsWith('stillsuit.card')) applyAppearance();
  });
}
