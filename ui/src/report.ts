// Reporting a problem: GitHub issues are the way (no e-mail address). The report is sent by the reporter's own GitHub
// account in the browser; the app holds no token.
import { invoke } from '@tauri-apps/api/core';
import { openExternal } from './api';

export const REPO = 'https://github.com/wintermuteXX/stillsuit';
/** GitHub's private vulnerability report: only the maintainers see it (see SECURITY.md). */
export const SECURITY_REPORT_URL = `${REPO}/security/advisories/new`;

/** The bug report form with the version and system filled in (the field `version` of bug_report.yml). */
export function bugReportUrl(version: string, system: string) {
  const q = new URLSearchParams({ template: 'bug_report.yml', version: `STILLSUIT ${version} on ${system}` });
  return `${REPO}/issues/new?${q}`;
}

/**
 * Copies the diagnostics and opens the bug report form. The diagnostics go to the clipboard, not into the address:
 * they hold profile names, server addresses and log lines, so the reporter looks them over before pasting them.
 * Returns what to tell the user.
 */
export async function reportProblem(): Promise<{ text: string; error: boolean }> {
  try {
    const d = await invoke<{ info: { version: string; os: string; arch: string }; text: string }>('diag_get');
    const copied = await navigator.clipboard.writeText(d.text).then(() => true, () => false);
    openExternal(bugReportUrl(d.info.version, `${d.info.os} (${d.info.arch})`));
    return copied
      ? { text: 'The report form opens in your browser. The diagnostics are copied: look them over, then paste them into the Diagnostics field.', error: false }
      : { text: 'The report form opens in your browser. Copying the diagnostics failed: use Settings → Diagnostics → Copy diagnostics.', error: false };
  } catch (e) {
    return { text: `Could not prepare the report: ${e}`, error: true };
  }
}
