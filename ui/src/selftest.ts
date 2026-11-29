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

  if (await invoke<boolean>('dev_update_only').catch(() => false)) {
    await step('update_check', api.updateCheck, (u) => u);
    await step('update_download', () => invoke<number>('dev_update_download'), (n) => ({ bytes: n }));
    await invoke('dev_quit');
    return;
  }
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
    await step('scenario_run', () => api.scenarioRun(smoke.path, name), (r) => ({ ok: r.ok, ticks: r.ticks_run, ended: r.ended_by, checks: r.checks.map((c) => `${c.name}=${JSON.stringify(c.value)} ${c.ok}`), commit: r.git?.commit }));
    un4();
    await report({ step: 'scenario_log', lines: lines.length, first: lines.slice(0, 3) });
    await step('scenario_reports', () => api.scenarioReports('smoke'), (r) => r.map((x) => `${x.git?.commit}:${x.ok}`));
  }
  await report({ step: 'ui_text', text: document.body.innerText.replace(/\s+/g, ' ').slice(0, 900) });
  unlisten();
  await invoke('dev_quit');
}
