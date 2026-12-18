// Dropdowns as chips (Settings → the user's choice for the whole app): every <select> gets a small rounded button
// with its current choice and a ▾, and a list of its own on click, in the app's colours (the system's dropdown looks
// out of place, worst in the dark). The <select> stays in the page, hidden, and stays the source of truth: the code
// that sets or reads its value, binds it or listens to `change` keeps working, and a value set from code shows at
// once. Selects added later (a tab opened, a form shown) are found by a MutationObserver. `data-native` keeps one as
// it is; `multiple` ones are left alone.
import './chip.css';

type Entry = { btn: HTMLButtonElement; label: HTMLSpanElement; update: () => void };
const entries = new WeakMap<HTMLSelectElement, Entry>();
let openList: { sel: HTMLSelectElement; list: HTMLElement; close: () => void } | null = null;

const wanted = (el: Element): el is HTMLSelectElement => el instanceof HTMLSelectElement && !el.multiple && !el.hasAttribute('data-native');

let patched = false;
/** Svelte (bind:value, value=) picks by setting `option.selected`: that, too, shows on the chip at once. */
function patchOptions() {
  if (patched) return;
  patched = true;
  const d = Object.getOwnPropertyDescriptor(HTMLOptionElement.prototype, 'selected')!;
  Object.defineProperty(HTMLOptionElement.prototype, 'selected', {
    configurable: true,
    get() {
      return d.get!.call(this);
    },
    set(v) {
      d.set!.call(this, v);
      const sel = (this as HTMLOptionElement).closest('select');
      if (sel) entries.get(sel)?.update();
    },
  });
}

/** Turns every select under `root` into a chip, now and when more appear. */
export function enhanceSelects(root: HTMLElement = document.body) {
  patchOptions();
  root.querySelectorAll('select').forEach((s) => wanted(s) && enhance(s));
  new MutationObserver((muts) => {
    for (const m of muts) {
      for (const n of m.addedNodes) {
        if (!(n instanceof Element)) continue;
        const found = wanted(n) ? [n] : [...n.querySelectorAll('select')].filter(wanted);
        for (const s of found) {
          const e = entries.get(s);
          if (!e) enhance(s);
          // Moved by the page (a keyed list re-ordered): the chip goes along.
          else if (e.btn.nextSibling !== s) s.before(e.btn);
        }
      }
      for (const n of m.removedNodes) {
        if (!(n instanceof Element)) continue;
        const gone = n instanceof HTMLSelectElement ? [n] : [...n.querySelectorAll('select')];
        for (const s of gone) {
          const e = entries.get(s);
          // Removed for good (not just moved): its chip goes too.
          if (e) queueMicrotask(() => !s.isConnected && e.btn.remove());
        }
      }
    }
  }).observe(root, { childList: true, subtree: true });
}

function enhance(sel: HTMLSelectElement) {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'chip-select';
  btn.setAttribute('aria-haspopup', 'listbox');
  btn.setAttribute('aria-expanded', 'false');
  const label = document.createElement('span');
  label.className = 'cs-label';
  const caret = document.createElement('span');
  caret.className = 'cs-caret';
  caret.setAttribute('aria-hidden', 'true');
  caret.textContent = '▾';
  btn.append(label, caret);
  sel.before(btn);
  sel.classList.add('chip-native');
  sel.tabIndex = -1;
  sel.setAttribute('aria-hidden', 'true');

  const update = () => {
    const o = sel.selectedOptions[0];
    label.textContent = o?.textContent?.trim() || '—';
    btn.disabled = sel.disabled;
    const name = sel.getAttribute('aria-label');
    if (name) btn.setAttribute('aria-label', `${name}: ${label.textContent}`);
    else btn.removeAttribute('aria-label');
    const tip = sel.getAttribute('title');
    if (tip) btn.title = tip;
    else btn.removeAttribute('title');
  };
  entries.set(sel, { btn, label, update });

  // A value set from code (sel.value = …, bind:value) shows at once.
  for (const prop of ['value', 'selectedIndex'] as const) {
    const d = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, prop)!;
    Object.defineProperty(sel, prop, {
      configurable: true,
      get() {
        return d.get!.call(this);
      },
      set(v) {
        d.set!.call(this, v);
        update();
      },
    });
  }
  new MutationObserver(update).observe(sel, { childList: true, subtree: true, characterData: true, attributes: true });
  sel.addEventListener('change', update);
  // The label of the select (a <label> around it, or for=) puts the focus on the chip.
  sel.addEventListener('focus', () => btn.focus());

  btn.addEventListener('click', () => (openList?.sel === sel ? openList.close() : open(sel, btn)));
  btn.addEventListener('keydown', (e) => {
    if (openList?.sel === sel) return; // the open list handles keys
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      open(sel, btn);
    }
  });
  update();
}

function choose(sel: HTMLSelectElement, index: number) {
  if (index < 0 || sel.selectedIndex === index) return;
  sel.selectedIndex = index;
  sel.dispatchEvent(new Event('input', { bubbles: true }));
  sel.dispatchEvent(new Event('change', { bubbles: true }));
}

function open(sel: HTMLSelectElement, btn: HTMLButtonElement) {
  openList?.close();
  const list = document.createElement('div');
  list.className = 'chip-list';
  list.setAttribute('role', 'listbox');
  const opts = [...sel.options];
  const items: HTMLElement[] = [];
  let group: HTMLOptGroupElement | null = null;
  opts.forEach((o, i) => {
    const g = o.parentElement instanceof HTMLOptGroupElement ? o.parentElement : null;
    if (g && g !== group) {
      const h = document.createElement('div');
      h.className = 'cl-group';
      h.textContent = g.label;
      list.append(h);
    }
    group = g;
    const it = document.createElement('div');
    it.className = 'cl-item';
    it.setAttribute('role', 'option');
    it.setAttribute('aria-selected', String(i === sel.selectedIndex));
    if (o.disabled) it.setAttribute('aria-disabled', 'true');
    it.textContent = o.textContent?.trim() || '—';
    if (o.title) it.title = o.title;
    it.addEventListener('mousedown', (e) => e.preventDefault()); // keep the focus on the chip
    it.addEventListener('click', () => {
      if (o.disabled) return;
      close();
      choose(sel, i);
      btn.focus();
    });
    it.addEventListener('mousemove', () => mark(i));
    list.append(it);
    items.push(it);
  });

  // Inside the room view the list takes its dark colours; elsewhere the app's.
  const host = (btn.closest('.roomview, .rv-info') as HTMLElement | null) ?? document.body;
  host.append(list);
  const place = () => {
    const r = btn.getBoundingClientRect();
    list.style.minWidth = `${Math.max(r.width, 140)}px`;
    const below = innerHeight - r.bottom - 8;
    const above = r.top - 8;
    const h = Math.min(list.scrollHeight, 320);
    const up = below < h && above > below;
    list.style.maxHeight = `${Math.max(120, Math.min(320, up ? above : below))}px`;
    list.style.left = `${Math.min(r.left, innerWidth - list.offsetWidth - 8)}px`;
    list.style.top = up ? `${r.top - Math.min(h, above) - 4}px` : `${r.bottom + 4}px`;
  };
  place();

  let active = sel.selectedIndex;
  const mark = (i: number) => {
    items[active]?.classList.remove('active');
    active = i;
    items[active]?.classList.add('active');
    items[active]?.scrollIntoView({ block: 'nearest' });
  };
  mark(Math.max(0, active));
  const step = (d: number) => {
    let i = active;
    for (let n = 0; n < opts.length; n++) {
      i = (i + d + opts.length) % opts.length;
      if (!opts[i].disabled) return mark(i);
    }
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'ArrowDown') step(1);
    else if (e.key === 'ArrowUp') step(-1);
    else if (e.key === 'Home') mark(0);
    else if (e.key === 'End') mark(opts.length - 1);
    else if (e.key === 'Enter' || e.key === ' ') {
      close();
      if (!opts[active]?.disabled) choose(sel, active);
    } else if (e.key === 'Escape') close();
    else if (e.key === 'Tab') return close();
    else if (e.key.length === 1) {
      // Typing a letter jumps to the next choice that starts with it.
      const k = e.key.toLowerCase();
      const next = opts.findIndex((o, i) => i > active && o.textContent?.trim().toLowerCase().startsWith(k));
      const first = opts.findIndex((o) => o.textContent?.trim().toLowerCase().startsWith(k));
      if (next >= 0 || first >= 0) mark(next >= 0 ? next : first);
    } else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const onDown = (e: MouseEvent) => {
    if (!list.contains(e.target as Node) && e.target !== btn && !btn.contains(e.target as Node)) close();
  };
  // Only a scroll that moves the chip closes the list (not, say, the console scrolling to a new line elsewhere).
  const onScroll = (e: Event) => {
    const t = e.target;
    if (t === document || (t instanceof Node && !list.contains(t) && t.contains(btn))) close();
  };
  btn.addEventListener('keydown', onKey);
  document.addEventListener('mousedown', onDown, true);
  window.addEventListener('scroll', onScroll, true);
  window.addEventListener('resize', close);
  btn.setAttribute('aria-expanded', 'true');
  btn.classList.add('open');

  function close() {
    list.remove();
    btn.removeEventListener('keydown', onKey);
    document.removeEventListener('mousedown', onDown, true);
    window.removeEventListener('scroll', onScroll, true);
    window.removeEventListener('resize', close);
    btn.setAttribute('aria-expanded', 'false');
    btn.classList.remove('open');
    if (openList?.list === list) openList = null;
  }
  openList = { sel, list, close };
}
