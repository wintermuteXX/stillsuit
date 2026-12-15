import { commands as ipc } from './bindings';

/**
 * Asks a yes/no question and waits for the answer: true for OK. Use this, never `window.confirm`: in the app the
 * dialog plugin replaces `window.confirm` with an async one, so `if (!confirm(…))` would never stop anything.
 * `ok` and `cancel` label the buttons (e.g. "Delete the world", "Keep it").
 */
export async function ask(message: string, ok?: string, cancel?: string): Promise<boolean> {
  try {
    return (await ipc.confirmDialog(message, ok ?? null, cancel ?? null)) === true;
  } catch {
    // No answer is no.
    return false;
  }
}
