// The room view window (`fishbowl.html`): the room view filling the whole window.
import { mountRoomView } from './roomView';
import { watchAppearance } from '../theme';

// The highlight colour (Settings → Appearance); the room view itself stays dark.
watchAppearance();

async function start() {
  // Dev only: `?mock` in a plain browser shows the demo data of the main window (the demo room, its tile panel).
  if (import.meta.env.DEV && location.search.includes('mock')) (await import('../mock')).installMock();
  await mountRoomView(document.getElementById('app')!);
}

start().catch((e) => (document.body.textContent = String(e)));
