// The demo room drawn by the real room view, for the two start tests: selftest.ts (debug builds) and packageCheck.ts
// (finished packages). Needs no server.
import { emit } from '@tauri-apps/api/event';
import { DEMO_ROOM, demoState, demoTerrain } from './demoRoom';
import { mountRoomView } from './fishbowl/roomView';

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Draws the demo room over the whole window, looks at what came of it and takes it away again; fails when something is missing. */
export async function drawDemoRoom() {
  const problems: string[] = [];
  const onProblem = (e: PromiseRejectionEvent) => problems.push(String(e.reason));
  window.addEventListener('unhandledrejection', onProblem);
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;inset:0;z-index:1000;background:#000';
  document.body.append(box);
  try {
    const view = await mountRoomView(box, { embedded: true, demoTerrain: demoTerrain() });
    const renderer = (box as any).__renderer ?? (box.querySelector('.roomview') as any)?.__renderer;
    const sprites = () => {
      let all = 0;
      let empty = 0;
      const walk = (c: any) => {
        if (c.texture && c.visible) c.texture.valid ? all++ : empty++;
        c.children?.forEach(walk);
      };
      walk(renderer.app.stage);
      return { all, empty };
    };
    await emit('fishbowl-room', { profile: '', room: DEMO_ROOM, reason: '' });
    await sleep(1500);
    const terrain = sprites();
    for (let t = 1; t <= 3; t++) {
      await emit('fishbowl-state', { room: DEMO_ROOM, objects: demoState(t), users: { u1: { _id: 'u1', username: 'stillsuit-test' }, u2: { _id: 'u2', username: 'Neighbour' } }, game_time: t, run_start: null, visual: '' });
      await sleep(1000);
    }
    const room = sprites();
    const picture = renderer.app.renderer.extract.canvas(renderer.app.stage).toDataURL('image/png');
    const error = box.querySelector('[data-rv=error]')?.textContent;
    view.destroy();
    if (error) problems.push(error);
    const seen = { terrain, room, objects: demoState(1).length };
    if (problems.length) throw new Error(`${[...new Set(problems)].join(' / ')} ${JSON.stringify(seen)}`);
    // Every object is at least one sprite of its own.
    if (room.all - terrain.all < seen.objects) throw new Error(`objects are missing: ${JSON.stringify(seen)}`);
    return { ...seen, picture };
  } finally {
    window.removeEventListener('unhandledrejection', onProblem);
    box.remove();
  }
}
