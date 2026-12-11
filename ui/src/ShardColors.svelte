<script lang="ts">
  // The shards of an MMO profile and their colours (shown wherever shards are told apart). Used in Settings →
  // Profiles and Settings → Appearance; the colours are stored in the profile (profiles.toml).
  import { api, type ShardUse } from './api';

  let { profile, start = null, onchange }: { profile: string; start?: string | null; onchange: () => void } = $props();

  const PALETTE = ['#f0b43c', '#5aa9e6', '#b18cf0', '#3fc1b0', '#f07aa8', '#a7b4c2'];
  let shards = $state<ShardUse[] | null>(null);
  let error = $state('');

  async function load() {
    const name = profile;
    shards = null;
    error = '';
    try {
      const v = await api.shards(name);
      if (name === profile) shards = v.shards;
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => {
    profile;
    load();
  });
  async function setColor(shard: string, color: string | null) {
    try {
      await api.shardColor(profile, shard, color);
      await load();
      onchange();
    } catch (e) {
      error = String(e);
    }
  }
</script>

{#if error}<p class="small fail">{error}</p>{/if}
{#if shards}
  <table class="shards">
    <thead><tr><th>Shard</th><th class="num">Rooms</th><th class="num">CPU</th><th>Colour</th></tr></thead>
    <tbody>
      {#each shards as sh (sh.name)}
        <tr class:unused={!sh.in_use}>
          <td>{sh.name}{sh.name === start ? ' · start' : ''}</td>
          <td class="num">{sh.rooms}{sh.reserved ? ` + ${sh.reserved} reserved` : ''}</td>
          <td class="num">{sh.cpu ?? '—'}</td>
          <td>
            {#if sh.in_use}
              <span class="swatches">
                {#each PALETTE as c (c)}
                  <button class="swatch" class:on={sh.color.toLowerCase() === c} style:background={c} aria-label="Colour {c} for {sh.name}" aria-pressed={sh.color.toLowerCase() === c} onclick={() => setColor(sh.name, c)}></button>
                {/each}
                <input type="color" value={sh.color} aria-label="Own colour for {sh.name}" onchange={(e) => setColor(sh.name, (e.target as HTMLInputElement).value)} />
                <button class="reset" title="Back to the colour STILLSUIT picks" aria-label="Default colour for {sh.name}" onclick={() => setColor(sh.name, null)}>↺</button>
              </span>
            {:else}<span class="muted small">not in use</span>{/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
  <button class="small" onclick={load}>Check again</button>
{:else if !error}<p class="small muted">Asking the server…</p>{/if}

<style>
  .shards { border-collapse: collapse; font-size: 13px; margin-bottom: 8px; }
  .shards th, .shards td { padding: 4px 10px 4px 0; text-align: left; }
  .shards th { font-weight: 500; color: var(--muted); font-size: 12px; }
  .shards .num { text-align: right; }
  .shards tr.unused { color: var(--muted); }
  .swatches { display: inline-flex; align-items: center; gap: 4px; }
  .swatch { width: 20px; height: 20px; padding: 0; border-radius: 5px; border: 2px solid transparent; }
  .swatch.on { border-color: var(--text); }
  .swatches input[type='color'] { width: 28px; height: 22px; padding: 0; border: none; background: none; }
  .reset { padding: 0 6px; font-size: 13px; line-height: 20px; }
  .small { font-size: 12.5px; }
</style>
