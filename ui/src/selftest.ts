// Debug-only self-test: drives every command through the real IPC bridge and prints results on the
// app's stdout. Runs only when the debug build is started with STILLSUIT_SELFTEST=1.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { api, mybots, type ConsoleEvent } from './api';

const report = (data: unknown) => invoke('dev_report', { line: JSON.stringify(data) });
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function step<T>(name: string, fn: () => Promise<T>, summarise: (v: T) => unknown = (v) => v) {
  const t0 = performance.now();
  try {
    const v = await fn();
    await report({ step: name, ok: true, ms: Math.round(performance.now() - t0), result: summarise(v) });
    return v;
  } catch (e) {
    await report({ step: name, ok: false, error: String(e) });
    return undefined;
  }
}

async function drawDemoRoom() {
  const { emit } = await import('@tauri-apps/api/event');
  const { mountRoomView } = await import('./fishbowl/roomView');
  const { DEMO_ROOM, demoState, demoTerrain } = await import('./demoRoom');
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
    await invoke('dev_snapshot', { name: 'demo-room', dataUrl: picture });
    const error = box.querySelector('[data-rv=error]')?.textContent;
    view.destroy();
    if (error) problems.push(error);
    const seen = { terrain, room, objects: demoState(1).length };
    if (problems.length) throw new Error(`${[...new Set(problems)].join(' / ')} ${JSON.stringify(seen)}`);
    // Every object is at least one sprite of its own.
    if (room.all - terrain.all < seen.objects) throw new Error(`objects are missing: ${JSON.stringify(seen)}`);
    return seen;
  } finally {
    window.removeEventListener('unhandledrejection', onProblem);
    box.remove();
  }
}

export async function maybeSelftest() {
  const on = await invoke<boolean>('dev_selftest').catch(() => false);
  if (!on) return;
  await sleep(1500); // let the UI load its first status
  const events: ConsoleEvent[] = [];
  const unlisten = await listen<ConsoleEvent>('console', (e) => events.push(e.payload));
  const steps: string[] = [];

  if (await invoke<boolean>('dev_bench_only').catch(() => false)) {
    const { bench } = await import('./api');
    await step('bots_list', bench.bots, (b) => b.map((x) => `${x.entry.id}:${x.installed ? x.installed.version : 'no'}:copyleft=${x.copyleft}`));
    await step('bench scenarios listed', () => invoke<{ name: string; kind: string; runs: number }[]>('scenario_list', { bot: null }), (l) => l.filter((x) => x.kind !== 'scenario').map((x) => `${x.name}:${x.kind}:${x.runs}`));
    await step('results_board duel-near', () => invoke<{ rows: unknown[] }>('results_board', { name: 'duel-near' }), (b) => ({ rows: b.rows.length }));
    await step('bench_server_status', bench.server);
    await step('links_list', () => invoke<{ groups: { name: string; links: unknown[] }[]; problem: string | null }>('links_list'), (v) => ({ groups: v.groups.map((g) => `${g.name}:${g.links.length}`), problem: v.problem }));
    await step('api_examples', () => invoke<{ examples: Record<string, string[]>; fetched: number; problem?: string | null }>('api_examples', { refresh: false }), (v) => ({ anchors: Object.keys(v.examples).length, moveTo: v.examples['Creep.moveTo']?.length, problem: v.problem ?? null }));
    // The drawing library under the app's own security rules (dev mode has none): its shader part refuses to start
    // where code from text is forbidden, unless noEval.ts took care of it.
    await step('room view without eval', async () => {
      const { evalAllowed } = await import('./fishbowl/noEval');
      await import('./fishbowl/roomView');
      new (window as any).PIXI.ShaderSystem({});
      if (evalAllowed()) throw new Error('the page allows eval: this proves nothing');
      return 'ok';
    });
    // A whole room in the real app: its address scheme, its security rules, its web engine. Issue 57 came back because
    // the step above only started the library: the pictures then failed to load.
    await step('room view draws a room', drawDemoRoom);
    await step('bot_detect folder', () => invoke('bot_detect', { input: '/definitely/not/here' }));
    await report({ step: 'header', nav: document.querySelector('nav')?.textContent?.replace(/\s+/g, ' ').trim(), brandTitle: document.querySelector('.brand')?.getAttribute('title') });
    await step('open_url refuses non-https', () => invoke('open_url', { url: 'http://example.org' }));
    await invoke('dev_quit');
    return;
  }
  if (await invoke<boolean>('dev_rooms_only').catch(() => false)) {
    await roomsTest(step);
    await invoke('dev_quit');
    return;
  }
  if (await invoke<boolean>('dev_setup_only').catch(() => false)) {
    await setupTest(step);
    await invoke('dev_quit');
    return;
  }
  if (await invoke<boolean>('dev_update_only').catch(() => false)) {
    await step('update_check', api.updateCheck, (u) => u);
    await step('update_download', () => invoke<number>('dev_update_download'), (n) => ({ bytes: n }));
    await invoke('dev_quit');
    return;
  }
  const profiles = await step('profiles', api.profiles, (p) => p.map((x) => `${x.name}:${x.kind}:${x.login}`));
  const name = profiles?.find((p) => p.login)?.name ?? profiles?.[0]?.name ?? 'local';
  await step('status', () => api.status(name), (s) => ({ reachable: s.reachable, tick: s.tick_ms, user: s.user, login_error: s.login_error }));
  await step('doctor', () => api.doctor(name), (c) => c.map((x) => `${x.id}=${x.level}`).join(' '));
  // The console component of the UI already subscribes; run an expression and wait for its result.
  await sleep(3000);
  await step('console_exec', () => api.consoleExec(name, '"selftest " + Game.time'));
  await sleep(4000);
  const kinds = events.reduce<Record<string, number>>((a, e) => ((a[e.event.kind] = (a[e.event.kind] ?? 0) + 1), a), {});
  const result = events.find((e) => e.event.kind === 'result' && e.event.lines.some((l) => l.startsWith('selftest')));
  await report({ step: 'console_events', kinds, gotResult: !!result });
  const voice = await step('voice_view', api.voiceView, (v) => ({ profile: v.profile, backend: v.backend, muted: v.muted, recent: v.recent.length }));
  if (voice && voice.profile !== name) await step('voice_watch', () => api.voiceWatch(name), (v) => ({ profile: v.profile, rules: v.rules_from }));
  await step('voice_mute', () => api.voiceMute(true));
  await step('voice_unmute', () => api.voiceMute(false));
  await step('voice_test', () => api.voiceTest('STILLSUIT selftest'));
  const bots: string[] = [];
  const un2 = await listen<{ event: { kind: string; fields: Record<string, string> } }>('bot-event', (e) => bots.push(`${e.payload.event.kind}:${e.payload.event.fields.bucket ?? ''}`));
  const notices: string[] = [];
  const un3 = await listen<{ notice: { notice: string; utterance?: { text: string; suppressed: string | null }; event?: { kind: string } } }>('voice', (e) =>
    notices.push(e.payload.notice.notice === 'utterance' ? `say:${e.payload.notice.utterance!.text}${e.payload.notice.utterance!.suppressed ? ` (${e.payload.notice.utterance!.suppressed})` : ''}` : `ev:${e.payload.notice.event!.kind}`),
  );
  await sleep(35000);
  un2();
  un3();
  await report({ step: 'bot_events', count: bots.length, sample: bots.slice(0, 3) });
  await report({ step: 'voice_notices', count: notices.length, said: notices.filter((n) => n.startsWith('say:')), kinds: [...new Set(notices.filter((n) => n.startsWith('ev:')))] });
  const scenarios = await step('scenario_list', api.scenarioList, (l) => l.map((x) => `${x.name}${x.error ? ' (invalid)' : ''}`));
  const smoke = scenarios?.find((x) => x.name === 'smoke');
  if (smoke) {
    const lines: string[] = [];
    const un4 = await listen<{ line: string }>('scenario-log', (e) => lines.push(e.payload.line));
    await step('scenario_run', () => api.scenarioRun(smoke.path, name, null), (r) => ({ ok: r.ok, ticks: r.ticks_run, ended: r.ended_by, checks: r.checks.map((c) => `${c.name}=${JSON.stringify(c.value)} ${c.ok}`), commit: r.git?.commit }));
    un4();
    await report({ step: 'scenario_log', lines: lines.length, first: lines.slice(0, 3) });
    await step('scenario_reports', () => api.scenarioReports('smoke'), (r) => r.map((x) => `${x.git?.commit}:${x.ok}`));
  }
  await report({ step: 'ui_text', text: document.body.innerText.replace(/\s+/g, ' ').slice(0, 900) });
  unlisten();
  await invoke('dev_quit');
}

// STILLSUIT_SETUP_TEST=1: the setup commands through the IPC bridge, on a config folder that starts empty
// except for the copied `test` profile and its keychain login.
async function setupTest(step: <T>(name: string, fn: () => Promise<T>, summarise?: (v: T) => unknown) => Promise<T | undefined>) {
  const { setup } = await import('./api');
  await step('first_run', setup.firstRun);
  await step('details', setup.details, (d) => d.map((p) => `${p.name}:${p.profile.kind}:login=${p.has_login}:default=${p.is_default}`));
  const base = (await setup.details()).find((p) => p.name === 'test')!.profile;
  await step('rename test→test2 (moves login)', () => setup.save('test', 'test2', { ...base }));
  await step('details after rename', setup.details, (d) => d.map((p) => `${p.name}:login=${p.has_login}:default=${p.is_default}`));
  await step('rename back', () => setup.save('test2', 'test', { ...base }));
  await step('details after rename back', setup.details, (d) => d.map((p) => `${p.name}:login=${p.has_login}`));
  await step('wrong password is refused', () => setup.login('test', 'definitely-wrong-password'));
  await step('login still stored after refusal', setup.details, (d) => d.find((p) => p.name === 'test')?.has_login);
  await step('invalid name refused', () => setup.save(null, 'bad name', { ...base }));
  await step('password login without username refused', () => setup.save(null, 'wiz', { kind: 'private', url: 'http://127.0.0.1:21025', branch: 'default', auth: 'password', username: null }));
  await step('new private profile', () => setup.save(null, 'wiz', { kind: 'private', url: 'http://127.0.0.1:21025', branch: 'default', auth: 'none', username: null }));
  await step('account: bad username refused', () => setup.createAccount('wiz', 'x', 'longenoughpassword'));
  const pw = Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) => b.toString(16).padStart(2, '0')).join('');
  await step('account: create stillsuit-wiz', () => setup.createAccount('wiz', 'stillsuit-wiz', pw));
  await step('wiz has login', setup.details, (d) => d.find((p) => p.name === 'wiz'));
  await step('make wiz default', () => setup.makeDefault('wiz'));
  await step('defaults', setup.details, (d) => d.filter((p) => p.is_default).map((p) => p.name));
  await step('make test default again', () => setup.makeDefault('test'));
  await step('delete wiz (and its login)', () => setup.remove('wiz'));
  await step('profiles left', setup.details, (d) => d.map((p) => p.name));
  const mine = await step('mybots_list', mybots.list, (l) => l.map((b) => `${b.name}:${b.found}`));
  if (mine?.[0]) await step('mybot_build', () => mybots.build(mine[0].name), (b) => b);
  await step('local_status', setup.localStatus);
  await step('docker_checks', setup.dockerChecks, (c) => c.map((x) => `${x.id}=${x.level}`));
}

// STILLSUIT_ROOMS_TEST=1: fishbowl settings applied live, console rules and focus events boosting rooms.
async function roomsTest(step: <T>(name: string, fn: () => Promise<T>, summarise?: (v: T) => unknown) => Promise<T | undefined>) {
  const { fishbowl, api } = await import('./api');
  const top = (st: { ranking: { room: string; score: number; reasons: string[] }[] }) => st.ranking.slice(0, 4).map((r) => `${r.room}:${r.score}:${r.reasons[0] ?? ''}`);
  await step('open room view', () => api.fishbowlOpen('test'));
  await sleep(8000);
  const before = await step('status before', fishbowl.status, (s) => ({ preset: s.preset, autopilot: s.autopilot, top: top(s) }));
  const original = await fishbowl.config('test');
  const cfg = { ...original, preset: 'tour' as const, excluded: ['W7N7'], pinned: ['W2N8'],
    rule: [{ name: 'raid', pattern: 'Launching attack on (?P<room>[WE]\\d+[NS]\\d+)', boost: 120 }] };
  await step('save: tour, exclude W7N7, pin W2N8, raid rule', () => fishbowl.save('test', cfg));
  await step('status after save', fishbowl.status, (s) => ({ preset: s.preset, hasW7N7: s.ranking.some((r) => r.room === 'W7N7'), top: top(s) }));
  await step('bad rule refused', () => fishbowl.save('test', { ...cfg, rule: [{ name: 'x', pattern: 'no group', boost: 1 }] }));
  await step('console line for the rule', () => api.consoleExec('test', 'console.log("Launching attack on W3N3 now")'));
  await sleep(5000);
  await step('after rule line', fishbowl.status, (s) => top(s));
  await step('focus event', () => api.consoleExec('test', `console.log('@stillsuit ' + JSON.stringify({type: 'focus', room: 'W4N6', weight: 400}))`));
  await sleep(5000);
  await step('after focus', fishbowl.status, (s) => ({ autopilot: s.autopilot, current: s.current, top: top(s) }));
  await step('restore settings', () => fishbowl.save('test', original));
  void before;
}
