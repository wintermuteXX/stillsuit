import { commands as ipc, type RoomAction } from '../bindings';
import { FLAG_COLORS } from './objectInfo';
import { esc, escA } from './html';
import type { Obj, Tile } from './types';

// Acting on the tile by hand (needs a login): flags, construction sites, safe mode, unclaim, destroy, kill,
// the first spawn. Each asks first; the dangerous ones need the room name typed. Intents act in the next tick.
type Form =
  | { kind: 'flag'; name: string }
  | { kind: 'recolour'; name: string; color: number; secondary: number }
  | { kind: 'build' }
  | { kind: 'spawn' }
  | { kind: 'confirm'; action: Record<string, unknown>; text: string; typed?: string };
type Btn = { act: string; label: string; danger?: boolean; data?: Record<string, string> };

const BUILD = ['road', 'container', 'extension', 'spawn', 'tower', 'storage', 'link', 'rampart', 'constructedWall', 'extractor', 'lab', 'terminal', 'factory', 'observer', 'powerSpawn', 'nuker'];
export const CAN_DESTROY = new Set([...BUILD, 'spawn']);
/** `constructedWall` → "constructed wall". */
export const words = (t: string) => t.replace(/([A-Z])/g, ' $1').toLowerCase();
const colourSelect = (field: string, value: number) =>
  `<select data-f="${field}">${FLAG_COLORS.map(([nm], i) => `<option value="${i + 1}"${i + 1 === value ? ' selected' : ''}>${nm}</option>`).join('')}</select>`;

/** The tools below the cards, drawn into `el`. */
export function tileTools(el: HTMLElement, tile: Tile) {
  let form: Form | null = null;
  let actionsKey = '';
  let busyAct = false;
  const worldStatus = new Map<string, string>();

  function wsKey(a: { profile: string; shard: string | null }) {
    return `${a.profile}|${a.shard ?? ''}`;
  }
  // "empty": the player has no spawn yet and may place one.
  function knowStatus(a: { profile: string; shard: string | null }) {
    const k = wsKey(a);
    if (worldStatus.has(k)) return;
    worldStatus.set(k, '');
    ipc.worldStatus(a.profile, a.shard).then((v) => {
      worldStatus.set(k, v);
      actionsKey = '';
      render();
    }, () => {});
  }

  function available(): Btn[] {
    const a = tile.actor();
    const selected = tile.selected();
    const state = tile.state();
    if (!a || !selected || !state) return [];
    knowStatus(a);
    const objs = state.objects as Obj[];
    const here = objs.filter((o) => o.x === selected.x && o.y === selected.y);
    const ctrl = objs.find((o) => o.type === 'controller') as Obj & { user?: string; safeMode?: number; safeModeAvailable?: number; safeModeCooldown?: number } | undefined;
    const mine = ctrl?.user === a.player;
    const others = !!ctrl?.user && !mine;
    const out: Btn[] = [{ act: 'flag', label: 'Flag here' }];
    const inner = selected.x > 0 && selected.y > 0 && selected.x < 49 && selected.y < 49;
    if (inner && !others) out.push({ act: 'build', label: 'Build here' });
    if (inner && ctrl && !ctrl.user && worldStatus.get(wsKey(a)) === 'empty') out.push({ act: 'spawn', label: 'Place your first spawn here' });
    const t = state.game_time ?? 0;
    for (const o of here) {
      const id = String(o._id);
      if (o.type === 'flag') {
        out.push({ act: 'recolour', label: `Colours of ${o.name}`, data: { name: String(o.name), color: String(o.color), secondary: String(o.secondaryColor) } });
        out.push({ act: 'remove_flag', label: `Remove ${o.name}`, data: { name: String(o.name) } });
      } else if (o.type === 'constructionSite' && (o.user === a.player || mine)) {
        out.push({ act: 'remove_site', label: `Remove the ${words(String(o.structureType ?? 'site'))} site`, data: { id } });
      } else if (o.type === 'creep' && o.user === a.player) {
        out.push({ act: 'suicide', label: `Kill ${o.name ?? 'creep'}`, danger: true, data: { id, name: String(o.name ?? 'the creep') } });
      } else if (o.type === 'controller' && mine) {
        const c = o as typeof ctrl & Obj;
        if (!(c!.safeMode && c!.safeMode > t) && (c!.safeModeAvailable ?? 0) > 0 && !(c!.safeModeCooldown && c!.safeModeCooldown > t)) {
          out.push({ act: 'safe_mode', label: 'Activate safe mode', danger: true, data: { id } });
        }
        out.push({ act: 'unclaim', label: 'Unclaim this room', danger: true, data: { id } });
      } else if (mine && CAN_DESTROY.has(String(o.type))) {
        out.push({ act: 'destroy', label: `Destroy the ${words(String(o.type))}`, danger: true, data: { id, what: words(String(o.type)) } });
      }
    }
    return out;
  }

  function render() {
    const selected = tile.selected();
    if (!selected) {
      el.innerHTML = '';
      actionsKey = '';
      return;
    }
    const btns = available();
    const key = JSON.stringify([btns, form, busyAct]);
    if (key === actionsKey) return;
    // A form being filled in stays as it is; only its buttons' state changes.
    if (form && el.querySelector('form') && actionsKey) {
      el.querySelectorAll<HTMLButtonElement>('button').forEach((b) => (b.disabled = busyAct));
      actionsKey = key;
      return;
    }
    actionsKey = key;
    if (!btns.length) {
      el.innerHTML = '';
      return;
    }
    const dataAttrs = (d?: Record<string, string>) => Object.entries(d ?? {}).map(([k, v]) => ` data-${k}='${escA(v)}'`).join('');
    let html = '';
    if (!form) {
      html = `<div class="rv-act-list">${btns.map((b) => `<button type="button" class="rv-act${b.danger ? ' danger' : ''}" data-act="${b.act}"${dataAttrs(b.data)}>${esc(b.label)}</button>`).join('')}</div>`;
    } else if (form.kind === 'flag') {
      html = `<form data-form="flag"><b>New flag</b>
        <label>Name <input data-f="name" maxlength="60" value='${escA(form.name)}' /></label>
        <label>Colour ${colourSelect('color', 1)}</label><label>Second colour ${colourSelect('secondary', 1)}</label>
        <div class="rv-row"><button type="submit">Place the flag</button><button type="button" data-act="cancel">Cancel</button></div></form>`;
    } else if (form.kind === 'recolour') {
      html = `<form data-form="recolour"><b>Colours of ${esc(form.name)}</b>
        <label>Colour ${colourSelect('color', form.color)}</label><label>Second colour ${colourSelect('secondary', form.secondary)}</label>
        <div class="rv-row"><button type="submit">Change</button><button type="button" data-act="cancel">Cancel</button></div></form>`;
    } else if (form.kind === 'build') {
      html = `<form data-form="build"><b>Construction site at ${selected.x}, ${selected.y}</b>
        <label>Structure <select data-f="structure">${BUILD.map((b) => `<option value="${b}">${words(b)}</option>`).join('')}</select></label>
        <label>Name (spawns only) <input data-f="name" maxlength="50" placeholder="Spawn2" /></label>
        <div class="rv-row"><button type="submit">Place the site</button><button type="button" data-act="cancel">Cancel</button></div></form>`;
    } else if (form.kind === 'spawn') {
      html = `<form data-form="spawn"><b>Your first spawn at ${selected.x}, ${selected.y} in ${esc(tile.actor()?.room ?? '')}</b>
        <label>Name <input data-f="name" maxlength="50" value="Spawn1" /></label>
        <p class="rv-note">Starts you in this room. It needs a free spot and a room nobody owns.</p>
        <div class="rv-row"><button type="submit">Place the spawn</button><button type="button" data-act="cancel">Cancel</button></div></form>`;
    } else {
      html = `<form data-form="confirm"><p class="rv-warn">${esc(form.text)}</p>
        ${form.typed ? `<label>Type <b>${esc(form.typed)}</b> to confirm <input data-f="typed" autocomplete="off" /></label>` : ''}
        <div class="rv-row"><button type="submit" class="danger">Do it</button><button type="button" data-act="cancel">Cancel</button></div></form>`;
    }
    el.innerHTML = `<section class="card rv-tools-card"><h4>Tools</h4>${html}</section>`;
    el.querySelector<HTMLInputElement>('form input')?.focus();
  }

  async function act(action: Record<string, unknown>, done: string) {
    const a = tile.actor();
    if (!a) return;
    busyAct = true;
    render();
    try {
      await ipc.roomAction(a.profile, a.shard, { room: a.room, ...action } as RoomAction);
      form = null;
      tile.toast(done);
      if (action.kind === 'place_spawn') worldStatus.delete(wsKey(a));
    } catch (e) {
      tile.toast(`Not done: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      busyAct = false;
      actionsKey = '';
      render();
    }
  }

  tile.on(el, 'click', async (e: MouseEvent) => {
    const b = (e.target as Element).closest<HTMLElement>('[data-act]');
    if (!b || busyAct) return;
    const d = b.dataset;
    const a = tile.actor();
    if (!a || !tile.selected()) return;
    switch (d.act) {
      case 'cancel': form = null; break;
      case 'flag': {
        const name = await ipc.flagName(a.profile, a.shard).catch(() => 'Flag1');
        form = { kind: 'flag', name };
        break;
      }
      case 'recolour': form = { kind: 'recolour', name: d.name!, color: Number(d.color), secondary: Number(d.secondary) }; break;
      case 'build': form = { kind: 'build' }; break;
      case 'spawn': form = { kind: 'spawn' }; break;
      case 'remove_flag': await act({ kind: 'remove_flag', name: d.name }, `Flag ${d.name} removed`); return;
      case 'remove_site': await act({ kind: 'remove_construction', id: d.id }, 'Construction site removed (next tick)'); return;
      case 'suicide': form = { kind: 'confirm', action: { kind: 'suicide', id: d.id }, text: `Kill ${d.name}? It dies in the next tick and drops what it carries.` }; break;
      case 'destroy': form = { kind: 'confirm', action: { kind: 'destroy', id: d.id }, text: `Destroy the ${d.what}? It leaves a ruin; this cannot be undone. (Not while hostile creeps are in the room.)`, typed: a.room }; break;
      case 'safe_mode': form = { kind: 'confirm', action: { kind: 'safe_mode', id: d.id }, text: `Activate safe mode in ${a.room}? It uses one of the available safe modes, lasts 20,000 ticks, and only one room can have it at a time.` }; break;
      case 'unclaim': form = { kind: 'confirm', action: { kind: 'unclaim', id: d.id }, text: `Unclaim ${a.room}? You lose the room and its controller level; your structures stay but stop working. This cannot be undone.`, typed: a.room }; break;
    }
    actionsKey = '';
    render();
  });
  tile.on(el, 'submit', async (e: SubmitEvent) => {
    e.preventDefault();
    const selected = tile.selected();
    if (!form || !selected || busyAct) return;
    const f = (k: string) => el.querySelector<HTMLInputElement | HTMLSelectElement>(`[data-f="${k}"]`)?.value.trim() ?? '';
    const { x, y } = selected;
    if (form.kind === 'flag') await act({ kind: 'create_flag', x, y, name: f('name'), color: Number(f('color')), secondary: Number(f('secondary')) }, `Flag ${f('name')} placed`);
    else if (form.kind === 'recolour') await act({ kind: 'change_flag_color', name: form.name, color: Number(f('color')), secondary: Number(f('secondary')) }, 'Flag colours changed');
    else if (form.kind === 'build') {
      const structure = f('structure');
      await act({ kind: 'create_construction', x, y, structure, name: structure === 'spawn' ? f('name') || null : null }, `Construction site for a ${words(structure)} placed`);
    } else if (form.kind === 'spawn') await act({ kind: 'place_spawn', x, y, name: f('name') }, 'Spawn placed: welcome to the room');
    else if (form.kind === 'confirm') {
      if (form.typed && f('typed').toUpperCase() !== form.typed.toUpperCase()) {
        tile.toast(`Type ${form.typed} to confirm`);
        return;
      }
      await act(form.action, 'Sent; the game acts in the next tick');
    }
  });

  return {
    render,
    /** Another tile: a form being filled in is dropped. */
    reset: () => {
      form = null;
      actionsKey = '';
    },
  };
}
