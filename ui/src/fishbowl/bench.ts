import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { commands as ipc } from '../bindings';
import type { MapCell, RoomChange } from './types';

export type BenchView = {
  renderer: any;
  shown: () => string;
  /** The room just picked does not show yet. */
  waiting: () => boolean;
  /** Called once, with the milliseconds, when the next room shows. */
  onVisible: (f: (ms: number) => void) => void;
  fps: () => { fps: number; p95: number };
  watchWorst: () => void;
  takeWorst: () => number;
  el: (id: string) => HTMLElement;
};

// Debug builds with STILLSUIT_FISHBOWL_BENCH=1: measure idle fps and switches, print, quit.
export async function bench(v: BenchView) {
  const report = (o: unknown) => invoke('dev_report', { line: JSON.stringify(o) });
  const until = async (cond: () => boolean, ms: number) => {
    const t = performance.now();
    while (!cond() && performance.now() - t < ms) await new Promise((r) => setTimeout(r, 100));
  };
  await until(() => !!v.shown() && !v.waiting(), 60_000);
  await new Promise((r) => setTimeout(r, 4000));
  const st = await ipc.fishbowlStatus();
  // Debug: every tiled or large sprite with its texture source, layer and blend mode, plus a snapshot.
  const PIXI = (window as any).PIXI;
  const seen: unknown[] = [];
  const walk = (o: any, depth: number) => {
    if (!o) return;
    const tex = o.texture;
    const src = tex?.baseTexture?.resource?.src ?? tex?.baseTexture?.resource?.url ?? tex?.baseTexture?.cacheId ?? '';
    const tiled = o instanceof PIXI.TilingSprite;
    if (tiled || (o instanceof PIXI.Sprite && o.width * o.scale.x >= 1000)) {
      seen.push({ tiled, src: String(src).split('/').pop()?.slice(0, 60), w: Math.round(o.width), h: Math.round(o.height),
        tex: tex ? `${tex.width}x${tex.height}` : null, tileScale: tiled ? `${o.tileScale.x.toFixed(2)}` : undefined,
        layer: o.parentLayer?.__id, blend: o.blendMode, alpha: +o.alpha.toFixed(2), visible: o.visible, depth });
    }
    for (const c of o.children ?? []) walk(c, depth + 1);
  };
  walk(v.renderer.app.stage, 0);
  await report({ event: 'sprites', list: seen });
  try {
    const dataUrl: string = await v.renderer.app.renderer.extract.base64(v.renderer.app.stage, 'image/png');
    await report({ event: 'snapshot', bytes: dataUrl.length });
    await invoke('dev_snapshot', { name: `room-${v.shown()}`, dataUrl });
  } catch (e) {
    await report({ event: 'snapshot-failed', error: String(e) });
  }
  await report({ event: 'idle', room: v.shown(), ...v.fps(), renderer: v.renderer.metrics?.fps, objects: v.renderer.metrics?.gameObjectCounter, ranking: st.ranking.slice(0, 6) });
  const results: unknown[] = [];
  for (const r of st.ranking.slice(0, 5)) {
    if (r.room === v.shown()) continue;
    const visible = new Promise<number>((res) => v.onVisible(res));
    v.watchWorst();
    const t0 = performance.now();
    await ipc.fishbowlPick(r.room);
    const ms = await Promise.race([visible, new Promise<number>((res) => setTimeout(() => res(-1), 8000))]);
    await new Promise((res) => setTimeout(res, 1500));
    results.push({ room: r.room, pickToVisibleMs: ms === -1 ? 'timeout' : Math.round(performance.now() - t0 - 1500), revealMs: ms, worstFrameMs: v.takeWorst(), ...v.fps() });
  }
  await report({ event: 'switches', results });
  // Navigation: picks paused the autopilot; step east and back west, read the map.
  const before = await ipc.fishbowlStatus();
  const east = await ipc.fishbowlStep('east').catch((e) => `error: ${e}`);
  await until(() => v.shown() === east && !v.waiting(), 8000);
  const west = await ipc.fishbowlStep('west').catch((e) => `error: ${e}`);
  await until(() => v.shown() === west && !v.waiting(), 8000);
  const map = await ipc.fishbowlMap(1).catch(() => [] as MapCell[]);
  await report({
    event: 'navigation', autopilotAfterPicks: before.autopilot, from: before.current, east, west, shown: v.shown(),
    map: map.map((c) => `${c.room}${c.current ? '*' : ''}:${c.exists === false ? 'none' : c.own ? 'own' : c.owner ?? 'free'}${c.level ? c.level : ''}`),
  });
  await ipc.fishbowlAutopilot(true);
  // Let the chooser work on its own for a while and record what it does.
  const auto: { atS: number; room: string; reason: string }[] = [];
  const t0 = performance.now();
  const un = await listen<RoomChange>('fishbowl-room', (e) => auto.push({ atS: Math.round((performance.now() - t0) / 1000), room: e.payload.room, reason: e.payload.reason }));
  await new Promise((r) => setTimeout(r, 70_000));
  un();
  await report({ event: 'auto', changes: auto });
  await report({ event: 'hud', text: v.el('hud').innerText.replace(/\s+/g, ' ').slice(0, 300), error: v.el('error').textContent });
  await invoke('dev_quit');
}
