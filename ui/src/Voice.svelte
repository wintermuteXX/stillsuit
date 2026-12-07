<script lang="ts">
  import Fold from './Fold.svelte';
  import Switch from './Switch.svelte';
  import { onDestroy } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { api, type VoiceEnvelope, type VoiceView } from './api';

  let { profile, canLogin }: { profile: string; canLogin: boolean } = $props();

  type Item = { id: number; time: string; said: boolean; text: string; why: string | null; rule: string };
  let view = $state<VoiceView | null>(null);
  let items = $state<Item[]>([]);
  let error = $state('');
  let nextId = 0;

  function add(env: VoiceEnvelope, time = new Date()) {
    if (env.notice.notice !== 'utterance') return;
    const u = env.notice.utterance;
    items.unshift({ id: nextId++, time: time.toLocaleTimeString(), said: !u.suppressed, text: u.text, why: u.suppressed, rule: u.rule });
    if (items.length > 50) items.length = 50;
  }

  async function load() {
    try {
      view = await api.voiceView();
      items = [];
      for (const env of view.recent) add(env);
    } catch (e) {
      error = String(e);
    }
  }

  async function watchThis() {
    error = '';
    try {
      view = await api.voiceWatch(profile);
    } catch (e) {
      error = String(e);
    }
  }

  async function stop() {
    await api.voiceStop();
    await load();
  }

  async function toggleMute() {
    await api.voiceMute(!view?.muted);
  }

  const subs = [
    listen<VoiceEnvelope>('voice', (e) => add(e.payload)),
    listen<boolean>('voice-muted', (e) => view && (view.muted = e.payload)),
    listen<string>('voice-error', (e) => (error = `voice: ${e.payload}`)),
  ];
  onDestroy(() => subs.forEach((p) => p.then((u) => u())));
  load();
</script>

<Fold id="voice" title="Voice">
  {#snippet extra()}
    <span class="muted status">{view?.profile ? `${view.profile} · ${view.backend}${view.muted ? ' · muted' : ''}` : 'off'}</span>
  {/snippet}
  <!-- On/off watches this profile's server (or stops); the speaker only silences: notices still come and are listed. -->
  <div class="row">
    <Switch on={view?.profile === profile} onchange={(on) => (on ? watchThis() : stop())} disabled={!canLogin && view?.profile !== profile}
      title={view?.profile === profile ? 'Voice for this profile is on. Off: stop watching, no more notices.'
        : canLogin ? `Speak the notices of ${profile}${view?.profile ? ` (instead of ${view.profile})` : ''}` : 'needs a login'} />
    <button class="mute" class:on={view?.muted} onclick={toggleMute} disabled={!view?.profile} aria-pressed={!!view?.muted}
      aria-label={view?.muted ? 'Unmute' : 'Mute'}
      title={view?.muted ? 'Muted: notices are still listed, not spoken. Click to speak again.' : 'Mute: keep watching and listing notices, just silently (also in the tray menu)'}>{view?.muted ? '🔇' : '🔊'}</button>
    <span class="spacer"></span>
    <button onclick={() => api.voiceTest(`Voice test for ${profile}`)} disabled={view?.muted} title="Say a test sentence">Test</button>
  </div>
  {#if view?.rules_from}<p class="muted small" title={view.rules_from}>Rules: {view.rules_from}</p>{/if}
  {#if error}<p class="fail small">{error}</p>{/if}
  <ul>
    {#each items as i (i.id)}
      <li class:dim={!i.said}>
        <span class="time">{i.time}</span>
        <span>{i.said ? '🔊' : '·'} {i.text}{#if i.why}<span class="muted"> ({i.why})</span>{/if}</span>
      </li>
    {:else}
      <li class="muted">Nothing said yet.</li>
    {/each}
  </ul>
</Fold>

<style>
  .status { font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .spacer { flex: 1; }
  .row { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  .mute { padding: 4px 8px; line-height: 1; }
  .mute.on { border-color: var(--accent); }
  .small { font-size: 12px; margin: 6px 0 0; word-break: break-all; }
  ul { list-style: none; margin: 8px 0 0; padding: 0; max-height: 220px; overflow: auto; font-size: 12.5px; }
  li { display: flex; gap: 8px; padding: 2px 0; border-top: 1px solid var(--line); }
  li.dim { color: var(--muted); }
  .time { color: var(--muted); font-family: var(--mono); flex: none; }
</style>
