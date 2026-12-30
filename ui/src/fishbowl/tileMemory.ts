// Memory of what is on the tile (and of the room), read on request: the MMO allows few memory reads.
import { commands as ipc } from '../bindings';
import { esc, escA } from './html';
import { CAN_DESTROY, words } from './tileTools';
import type { Obj, Tile } from './types';

type MemTarget = { key: string; kind: string; label: string; vars: Record<string, string> };
type MemResult = { source: string; templates: string[]; entries: { path: string; value: unknown }[] };

const MEM_MAX = 6000;
function memText(v: unknown) {
  const t = JSON.stringify(v, null, 2) ?? 'undefined';
  return t.length > MEM_MAX ? `${t.slice(0, MEM_MAX)}\n… (${t.length.toLocaleString()} characters; open it in the Memory tab for all)` : t;
}

/** The memory card, drawn into `el`. */
export function tileMemory(el: HTMLElement, tile: Tile) {
  /** Per profile: the object kinds that have memory paths (asked again on each tile click). */
  const memKinds = new Map<string, string[]>();
  const memState = new Map<string, { busy?: boolean; result?: MemResult; error?: string }>();
  let memKey = '';

  function memoryKinds(a: { profile: string }) {
    if (!memKinds.has(a.profile)) {
      memKinds.set(a.profile, []);
      ipc.memoryKinds(a.profile).then((k) => {
        memKinds.set(a.profile, k);
        memKey = '';
        render();
      }, () => {});
    }
    return memKinds.get(a.profile)!;
  }
  function memTargets(): MemTarget[] {
    const a = tile.actor();
    const selected = tile.selected();
    const state = tile.state();
    if (!a || !selected || !state) return [];
    const kinds = memoryKinds(a);
    const out: MemTarget[] = [];
    for (const o of state.objects as Obj[]) {
      if (o.x !== selected.x || o.y !== selected.y) continue;
      const own = o.type === 'flag' || o.user === a.player;
      const kind = ['creep', 'powerCreep', 'spawn', 'flag'].includes(o.type) ? o.type : 'structure';
      if (!own || !kinds.includes(kind) || (kind === 'structure' && !CAN_DESTROY.has(o.type) && o.type !== 'controller')) continue;
      const name = typeof o.name === 'string' ? o.name : '';
      out.push({ key: `${a.profile}|${a.shard ?? ''}|${kind}|${o._id}`, kind, label: name || words(o.type).trim(), vars: { name, id: String(o._id), room: a.room, type: o.type } });
    }
    if (kinds.includes('room')) out.push({ key: `${a.profile}|${a.shard ?? ''}|room|${a.room}`, kind: 'room', label: `the room ${a.room}`, vars: { room: a.room, name: a.room, type: 'room' } });
    return out;
  }
  function render() {
    const targets = memTargets();
    const key = JSON.stringify(targets.map((t) => [t.key, memState.get(t.key)]));
    if (key === memKey) return;
    memKey = key;
    if (!targets.length) {
      el.innerHTML = '';
      return;
    }
    const where = (r: MemResult) => (r.source === 'game' ? 'the game\u2019s place' : r.source === 'bot' ? 'where your bot said' : 'your setting');
    el.innerHTML = `<section class="card rv-mem-card"><h4>Memory</h4>${targets.map((t) => {
      const m = memState.get(t.key);
      const head = `<div class="rv-mem-head"><span>${esc(t.label)}</span>
        <button type="button" data-mem="${escA(t.key)}"${m?.busy ? ' disabled' : ''}>${m?.busy ? 'Reading…' : m?.result ? 'Refresh' : 'Show memory'}</button></div>`;
      if (m?.error) return `${head}<p class="rv-warn">${esc(m.error)}</p>`;
      if (!m?.result) return head;
      const r = m.result;
      const found = r.entries.filter((e) => e.value !== null && e.value !== undefined);
      if (!found.length) {
        return `${head}<p class="rv-note">Nothing at ${r.entries.map((e) => `<code>${esc(e.path)}</code>`).join(', ') || r.templates.map((x) => `<code>${esc(x)}</code>`).join(', ')} (${where(r)}). If your bot keeps it elsewhere, set the path in Settings → Rooms → Memory paths.</p>`;
      }
      return head + found.map((e) => `<div class="rv-mem-path"><code>${esc(e.path)}</code><button type="button" data-open="${escA(e.path)}">Open in the Memory tab</button></div>
        <pre class="rv-mem">${esc(memText(e.value))}</pre>`).join('');
    }).join('')}</section>`;
  }
  tile.on(el, 'click', async (e: MouseEvent) => {
    const b = (e.target as Element).closest<HTMLElement>('[data-mem],[data-open]');
    const a = tile.actor();
    if (!b || !a) return;
    if (b.dataset.open) {
      ipc.openMemory(a.profile, a.shard, b.dataset.open).catch((err) => tile.toast(String(err)));
      return;
    }
    const t = memTargets().find((x) => x.key === b.dataset.mem);
    if (!t) return;
    const had = memState.get(t.key);
    memState.set(t.key, { ...had, busy: true, error: undefined });
    render();
    try {
      const result = await ipc.objectMemory(a.profile, a.shard, t.kind, t.vars, !!had?.result);
      memState.set(t.key, { result });
    } catch (err) {
      memState.set(t.key, { error: `Could not read the memory: ${err instanceof Error ? err.message : String(err)}` });
    }
    render();
  });

  return { render, forgetKinds: () => memKinds.clear() };
}
