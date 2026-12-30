// The check of a finished package: does the app that players install start, and can it draw? It is part of every release
// build and does nothing unless the app is started with STILLSUIT_PACKAGE_CHECK=<folder> (scripts/package-check.mjs);
// then it writes report.json and room.png there and ends the app. It uses no server and changes nothing.
//
// Why in the release itself: what broke only in installed apps (issue 57: security rules, the address the app's files
// have) cannot be seen in a development build.
import { commands as ipc } from './bindings';
import { SRV } from './mapPictures';
import * as terrain from './terrain';

type Step = { step: string; ok: boolean; ms: number; result?: unknown; error?: string };
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** A picture through the app's own address scheme, drawn on a canvas and read back, as the world map does it. */
async function schemePicture() {
  const img = new Image();
  img.crossOrigin = 'anonymous';
  await new Promise<void>((done, fail) => {
    img.onload = () => done();
    img.onerror = () => fail(new Error(`${img.src} did not load`));
    img.src = `${SRV}badge/package-check.svg`;
  });
  const c = document.createElement('canvas');
  c.width = c.height = 20;
  const x = c.getContext('2d')!;
  x.drawImage(img, 0, 0, 20, 20);
  if (!x.getImageData(10, 10, 1, 1).data[3]) throw new Error('the picture is empty');
  return `${img.naturalWidth}x${img.naturalHeight}`;
}

/** A room of the world map, close up. */
async function mapRoom() {
  const c = terrain.paint(terrain.demo('W1N1'), 6);
  const px = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
  const colors = new Set<number>();
  for (let i = 0; i < px.length; i += 4) colors.add((px[i] << 16) | (px[i + 1] << 8) | px[i + 2]);
  if (colors.size < 2) throw new Error('the room has one colour only');
  return `${c.width}x${c.height}, ${colors.size} colours`;
}

/** Whether this machine's web engine can draw with WebGL at all, which the room view needs; says so when it cannot. */
async function graphics() {
  let reason = '';
  for (const kind of ['webgl2', 'webgl'] as const) {
    const c = document.createElement('canvas');
    c.addEventListener('webglcontextcreationerror', (e) => (reason = (e as WebGLContextEvent).statusMessage));
    const gl = c.getContext(kind, { stencil: true }) as WebGLRenderingContext | null;
    if (!gl) continue;
    // GitHub's Intel Macs hand one out that is lost from the start: it knows nothing about itself and draws nothing.
    if (gl.isContextLost() || !gl.getContextAttributes()) {
      reason = `(${kind}: lost from the start)`;
      continue;
    }
    const info = gl.getExtension('WEBGL_debug_renderer_info');
    const got = { kind, stencil: gl.getContextAttributes()?.stencil, renderer: String(gl.getParameter(info?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER)) };
    gl.getExtension('WEBGL_lose_context')?.loseContext();
    return got;
  }
  throw new Error(`no WebGL on this machine ${reason}`.trim());
}

/** Every page of the app once. The wiki and the like are other people's sites: left out. */
async function allPages() {
  const tabs = [...document.querySelectorAll<HTMLButtonElement>('nav [role=tab]')].filter((t) => t.textContent?.trim() !== 'Wiki');
  const seen: string[] = [];
  for (const t of tabs) {
    const name = t.textContent?.trim() ?? '';
    t.click();
    await sleep(400);
    if (!document.querySelector('.content .pane:not([hidden])')?.textContent?.trim()) throw new Error(`${name}: the page is empty`);
    seen.push(name);
  }
  if (!seen.includes('World map') || !seen.includes('Settings')) throw new Error(`pages are missing: ${seen.join(', ')}`);
  return seen;
}

export async function packageCheck() {
  const steps: Step[] = [];
  const problems: string[] = [];
  let picture = '';
  const step = async (name: string, fn: () => Promise<unknown>) => {
    const t0 = performance.now();
    const ms = () => Math.round(performance.now() - t0);
    try {
      const result = await fn();
      steps.push({ step: name, ok: true, ms: ms(), result });
    } catch (e) {
      steps.push({ step: name, ok: false, ms: ms(), error: String(e) });
    }
  };
  // Caught by nothing else: counts as a failure of its own.
  window.addEventListener('error', (e) => problems.push(e.message));
  window.addEventListener('unhandledrejection', (e) => problems.push(String(e.reason)));

  await sleep(1000); // the UI's first answers
  await step('pages', allPages);
  await step('picture through the app\'s scheme', schemePicture);
  await step('world map room', mapRoom);
  await step('graphics', graphics);
  await step('room view', async () => {
    const { drawDemoRoom } = await import('./demoDraw');
    const got = await drawDemoRoom();
    picture = got.picture;
    return { terrain: got.terrain, room: got.room, objects: got.objects };
  });
  await step('no uncaught errors', async () => {
    if (problems.length) throw new Error([...new Set(problems)].join(' / '));
  });
  await ipc.packageCheckDone(steps.every((s) => s.ok), JSON.stringify(steps), picture);
}
