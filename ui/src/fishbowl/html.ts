// Small helpers for the panels built as HTML text.

/** Text for the inside of an element or a double-quoted attribute. */
export const esc = (v: string) => v.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
/** Text for a single-quoted attribute. */
export const escA = (v: string) => esc(v).replace(/'/g, '&#39;');
/** The tags alone: two texts with the same shape differ in their words only. */
export const shape = (h: string) => h.replace(/>[^<]*</g, '><');

/** Writes the words of `html` into `target`, whose elements stay. False if the two do not fit together. */
export function patchText(target: HTMLElement, html: string): boolean {
  const t = document.createElement('template');
  t.innerHTML = html;
  const texts = (root: Node) => {
    const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const out: Text[] = [];
    while (w.nextNode()) out.push(w.currentNode as Text);
    return out;
  };
  const have = texts(target);
  const want = texts(t.content);
  if (have.length !== want.length) return false;
  have.forEach((node, i) => {
    if (node.nodeValue !== want[i].nodeValue) node.nodeValue = want[i].nodeValue;
  });
  return true;
}
