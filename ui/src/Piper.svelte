<script lang="ts">
  import { ask } from './ask';
  import { onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { openExternal } from './api';

  // Piper: neural voices that run offline, downloaded on request into STILLSUIT's own data folder. Nothing is
  // installed on the system; "Remove all" deletes that folder. Changes are announced as a `piper-changed` window event
  // so the voice settings can offer the downloaded voices.
  type PiperVoice = { id: string; language: string; name: string; quality: string; size: number; licence: string; licence_url: string; installed: boolean };
  type PiperStatus = { supported: boolean; installed: boolean; program_size: number | null; player: string | null; used: number; folder: string; voices: PiperVoice[] };

  let st = $state<PiperStatus | null>(null);
  let busy = $state(''); // "piper", a voice id, or "remove"
  let progress = $state<{ what: string; done: number; total: number } | null>(null);
  let playing = $state('');
  let msg = $state<{ text: string; error: boolean } | null>(null);

  const mb = (n: number) => `${Math.round(n / 1e6)} MB`;
  const SAMPLE: Record<string, string> = { German: 'Angriff in W7N7 durch Invader. Raum W8N7 hat Stufe 5 erreicht.' };
  const sample = (v: PiperVoice) => SAMPLE[v.language] ?? 'Attack in W7N7 by Invader. Room W8N7 reached level 5.';

  function set(s: PiperStatus) {
    st = s;
    window.dispatchEvent(new CustomEvent('piper-changed', { detail: s }));
  }

  async function load() {
    try {
      set(await invoke<PiperStatus>('piper_status'));
    } catch (e) {
      msg = { text: String(e), error: true };
    }
  }

  async function run(what: string, cmd: string, args: Record<string, unknown> = {}, done = '') {
    busy = what;
    msg = null;
    try {
      set(await invoke<PiperStatus>(cmd, args));
      if (done) msg = { text: done, error: false };
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      busy = '';
      progress = null;
    }
  }

  async function listen_(v: PiperVoice) {
    playing = v.id;
    msg = null;
    try {
      await invoke('piper_try', { id: v.id, rate: null, text: sample(v) });
    } catch (e) {
      msg = { text: String(e), error: true };
    } finally {
      playing = '';
    }
  }

  async function removeAll() {
    if (!st || !(await ask(`Remove Piper and all its voices (${mb(st.used)})? This deletes ${st.folder}. Speech falls back to the system's voice.`, 'Remove'))) return;
    run('remove', 'piper_remove_all', {}, 'Piper and its voices are removed.');
  }

  const sub = listen<{ what: string; done: number; total: number }>('piper-progress', (e) => (progress = e.payload));
  onDestroy(() => sub.then((u) => u()));
  load();

  const pct = (what: string) => (progress?.what === what ? Math.floor((progress.done * 100) / Math.max(1, progress.total)) : 0);
</script>

<section>
  <h3>Better voices (Piper)</h3>
  <p class="small muted">
    Natural-sounding voices that run on this computer, without internet once downloaded. Piper and the voices you pick
    are downloaded into STILLSUIT's own folder and checked; nothing is installed on the system.
    {#if st}<span class="mono">{st.folder}</span>{/if}
  </p>

  {#if st && !st.supported}
    <p class="small">Piper voices are for Linux for now. macOS and Windows have good voices of their own: choose one in the system's settings.</p>
  {:else if st}
    {#if !st.installed}
      <div class="row">
        <button class="primary" onclick={() => run('piper', 'piper_install', {}, 'Piper is downloaded. Now download a voice.')} disabled={!!busy}>
          {busy === 'piper' ? `Downloading Piper… ${pct('piper')} %` : `Download Piper (${mb(st.program_size ?? 0)})`}
        </button>
        <span class="small muted">From <a href="https://github.com/rhasspy/piper" onclick={(e) => { e.preventDefault(); openExternal('https://github.com/rhasspy/piper'); }}>rhasspy/piper</a> (MIT), release 2023.11.14-2.</span>
      </div>
    {/if}

    <table>
      <thead><tr><th>Voice</th><th>Language</th><th>Size</th><th>Licence</th><th></th></tr></thead>
      <tbody>
        {#each st.voices as v (v.id)}
          <tr>
            <td>{v.name} <span class="muted">{v.quality}</span></td>
            <td>{v.language}</td>
            <td class="muted">{mb(v.size)}</td>
            <td><a href={v.licence_url} onclick={(e) => { e.preventDefault(); openExternal(v.licence_url); }}>{v.licence}</a></td>
            <td class="acts">
              {#if v.installed}
                <button onclick={() => listen_(v)} disabled={!st.installed || !!playing || !st.player}>{playing === v.id ? 'Speaking…' : 'Listen'}</button>
                <button onclick={() => run(v.id, 'piper_voice_remove', { id: v.id })} disabled={!!busy || !!playing}>Remove</button>
              {:else}
                <button onclick={() => run(v.id, 'piper_voice_install', { id: v.id }, `${v.name} (${v.quality}) is downloaded.`)} disabled={!!busy}>
                  {busy === v.id ? `Downloading… ${pct(v.id)} %` : 'Download'}
                </button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="small muted">"medium" is the best trade; "high" sounds a little better and is twice the size. Voices from
      <a href="https://huggingface.co/rhasspy/piper-voices" onclick={(e) => { e.preventDefault(); openExternal('https://huggingface.co/rhasspy/piper-voices'); }}>rhasspy/piper-voices</a>.
      Choose "piper" as speech below; the voice field then picks one of the downloaded voices.</p>
    {#if st.installed && !st.player}
      <p class="small fail">No audio player found: STILLSUIT plays Piper's speech with pw-play, paplay or aplay.</p>
    {/if}
    {#if st.used > 0}
      <div class="row">
        <span class="small muted">{mb(st.used)} in the folder</span>
        <button onclick={removeAll} disabled={!!busy || !!playing}>{busy === 'remove' ? 'Removing…' : 'Remove all'}</button>
      </div>
    {/if}
  {/if}
  {#if msg}<p class="small {msg.error ? 'fail' : 'ok'}">{msg.text}</p>{/if}
</section>

<style>
  section { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; display: flex; flex-direction: column; gap: 8px; max-width: 860px; box-sizing: border-box; }
  h3 { font-size: 13.5px; margin: 0; }
  .small { font-size: 12.5px; margin: 0; }
  .mono { font-family: var(--mono); font-size: 11.5px; }
  .row { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  table { border-collapse: collapse; font-size: 13px; width: 100%; }
  th { text-align: left; color: var(--muted); font-weight: normal; padding: 2px 6px; }
  td { padding: 3px 6px; border-top: 1px solid var(--line); }
  .acts { text-align: right; white-space: nowrap; }
  .acts button { margin-left: 4px; }
</style>
