import { mount } from 'svelte';
import App from './Shell.svelte';
import './app.css';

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
  // In development, and in builds made for the CI's start test (VITE_SELFTEST=1); the app's self-test commands
  // exist only in debug builds anyway.
  if (import.meta.env.DEV || import.meta.env.VITE_SELFTEST === '1') (await import('./selftest')).maybeSelftest();
}

boot();
