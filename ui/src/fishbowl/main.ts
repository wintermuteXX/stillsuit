// The room view window (`fishbowl.html`): the room view filling the whole window.
import { mountRoomView } from './roomView';

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) {
    const { mockIPC } = await import('@tauri-apps/api/mocks');
    const { demoTerrain, demoStatus } = await import('./demo');
    mockIPC((cmd) => {
      if (cmd === 'fishbowl_status') return demoStatus;
      if (cmd === 'fishbowl_terrain') return demoTerrain();
      if (cmd === 'fishbowl_map') return [];
      return null;
    }, { shouldMockEvents: true });
  }
  await mountRoomView(document.getElementById('app')!);
}

start().catch((e) => (document.body.textContent = String(e)));
