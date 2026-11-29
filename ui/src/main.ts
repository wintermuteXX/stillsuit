import { mount } from 'svelte';
import App from './Shell.svelte';
import './app.css';

async function boot() {
  // Dev only: `?mock` in a plain browser shows the UI with canned data (no Tauri).
  if (import.meta.env.DEV && location.search.includes('mock') && !('__TAURI_INTERNALS__' in window && (window as any).__TAURI_INTERNALS__.invoke)) {
    (await import('./mock')).installMock();
  }
  mount(App, { target: document.getElementById('app')! });
  if (import.meta.env.DEV) (await import('./selftest')).maybeSelftest();
}

boot();
