// Debug-only self-test: drives every command through the real IPC bridge and prints results on the
// app's stdout. Runs only when the debug build is started with STILLSUIT_SELFTEST=1.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { api, type ConsoleEvent } from './api';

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

export async function maybeSelftest() {
  const on = await invoke<boolean>('dev_selftest').catch(() => false);
  if (!on) return;
  await sleep(1500); // let the UI load its first status
  const events: ConsoleEvent[] = [];
  const unlisten = await listen<ConsoleEvent>('console', (e) => events.push(e.payload));
  const steps: string[] = [];
  listen<{ step: string }>('deploy-step', (e) => steps.push(e.payload.step));

  const profiles = await step('profiles', api.profiles, (p) => p.map((x) => `${x.name}:${x.kind}:${x.can_deploy}`));
  const name = profiles?.find((p) => p.can_deploy)?.name ?? profiles?.[0]?.name ?? 'local';
  await step('status', () => api.status(name), (s) => ({ reachable: s.reachable, tick: s.tick_ms, user: s.user, login_error: s.login_error }));
  await step('doctor', () => api.doctor(name), (c) => c.map((x) => `${x.id}=${x.level}`).join(' '));
  await step('deploy', () => api.deploy(name), (r) => ({ commit: r.git?.commit, modules: r.modules, steps }));
  await step('deploys', api.deploys, (d) => Object.keys(d));
  // The console component of the UI already subscribes; run an expression and wait for its result.
  await sleep(3000);
  await step('console_exec', () => api.consoleExec(name, '"selftest " + Game.time'));
  await sleep(4000);
  const kinds = events.reduce<Record<string, number>>((a, e) => ((a[e.event.kind] = (a[e.event.kind] ?? 0) + 1), a), {});
  const result = events.find((e) => e.event.kind === 'result' && e.event.lines.some((l) => l.startsWith('selftest')));
  await report({ step: 'console_events', kinds, gotResult: !!result });
  await report({ step: 'ui_text', text: document.body.innerText.replace(/\s+/g, ' ').slice(0, 900) });
  unlisten();
  await invoke('dev_quit');
}
