<script lang="ts">
  // An on/off switch, looking like the room view's Fishbowl switch.
  let { on, onchange, disabled = false, title = '' }: { on: boolean; onchange: (on: boolean) => void; disabled?: boolean; title?: string } = $props();
</script>

<button class="switch" role="switch" aria-checked={on} {disabled} {title} onclick={() => onchange(!on)}><i></i><span>{on ? 'On' : 'Off'}</span></button>

<style>
  .switch { display: inline-flex; align-items: center; gap: 6px; }
  i { position: relative; width: 26px; height: 14px; border-radius: 7px; background: #343941; transition: background 150ms ease; }
  i::after { content: ''; position: absolute; top: 2px; left: 2px; width: 10px; height: 10px; border-radius: 50%; background: #9aa1ab; transition: left 150ms ease, background 150ms ease; }
  .switch[aria-checked='true'] { border-color: var(--accent); color: var(--accent); }
  .switch[aria-checked='true'] i { background: color-mix(in srgb, var(--accent) 45%, #1d2026); }
  .switch[aria-checked='true'] i::after { left: 14px; background: var(--accent); }
</style>
