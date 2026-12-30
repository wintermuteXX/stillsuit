import { commands as ipc } from './bindings';
import { mount } from 'svelte';
import App from './Shell.svelte';
import './app.css';
import { watchAppearance } from './theme';
import { enhanceSelects } from './chip';

// Light or dark and the highlight colour (Settings → Appearance), before anything is drawn.
watchAppearance();

// Errors nothing else caught go to the app's log file (Settings → Diagnostics), so a bug report can show them.
function report(message: string) {
  ipc.diagLog('error', message).catch(() => {});
}
window.addEventListener('error', (e) => report(`${e.message} (${e.filename}:${e.lineno})`));
window.addEventListener('unhandledrejection', (e) => report(`unhandled: ${e.reason instanceof Error ? e.reason.stack ?? e.reason.message : String(e.reason)}`));

async function boot() {
  // Dev only: `?mock` in a plain browser shows the UI with canned data (no Tauri).
  if (import.meta.env.DEV && location.search.includes('mock') && !('__TAURI_INTERNALS__' in window && (window as any).__TAURI_INTERNALS__.invoke)) {
    (await import('./mock')).installMock();
    // Make the demo unmistakable: nothing here is saved or sent anywhere.
    const note = document.createElement('div');
    note.textContent = 'Demo data (?mock) — nothing is saved. Start the real app with: npx tauri dev';
    note.setAttribute('role', 'status');
    note.style.cssText =
      'position:fixed;bottom:8px;left:50%;transform:translateX(-50%);z-index:100;background:#b97a00;color:#111;font:600 12px system-ui;padding:4px 10px;border-radius:6px;pointer-events:none';
    document.body.append(note);
  }
  mount(App, { target: document.getElementById('app')! });
  // Every dropdown as a chip with a list of its own (chip.ts).
  enhanceSelects();
  // In development, and in builds made for the CI's start test (VITE_SELFTEST=1); the app's self-test commands
  // exist only in debug builds anyway.
  if (import.meta.env.DEV || import.meta.env.VITE_SELFTEST === '1') (await import('./selftest')).maybeSelftest();
  // Finished packages are started once before they are published (packageCheck.ts).
  if (import.meta.env.PROD && (await ipc.packageCheckOn().catch(() => false))) (await import('./packageCheck')).packageCheck();
}

boot();
