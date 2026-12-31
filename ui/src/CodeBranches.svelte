<script lang="ts">
  // Which code branch the world runs, and switching it: the player's branches on the server, as in the official client.
  import { untrack } from 'svelte';
  import { branches, type CodeBranch, type ProfileView } from './api';
  import { ask } from './ask';
  import Fold from './Fold.svelte';
  import { latest } from './latest';

  let { current, reachable }: { current: ProfileView; reachable: boolean | null } = $props();
  const profile = $derived(current.name);

  let list = $state<CodeBranch[] | null>(null);
  let picked = $state('');
  let error = $state('');
  let switching = $state(false);
  const active = $derived(list?.find((b) => b.active)?.name ?? '');

  const asked = latest();
  let readAt = 0;
  async function read() {
    const name = profile;
    const mine = asked.next();
    readAt = Date.now();
    try {
      const l = await branches.list(name);
      if (!mine()) return;
      const before = active;
      list = l;
      error = '';
      // A choice not made yet stays; otherwise the list shows what runs.
      if (picked === before || !l.some((b) => b.name === picked)) picked = active;
    } catch (e) {
      if (mine()) error = String(e);
    }
  }
  $effect(() => {
    profile;
    untrack(() => {
      asked.drop();
      list = null;
      picked = '';
      error = '';
    });
  });
  // At first, and again when the server is back.
  $effect(() => {
    profile;
    if (reachable) untrack(read);
  });
  /** It may have been switched elsewhere meanwhile (the official client): looked up on return, at most once a minute. */
  function onfocus() {
    if (reachable && !switching && Date.now() - readAt > 60_000) read();
  }

  async function activate() {
    const [name, branch, from] = [profile, picked, active];
    const where = current.kind === 'mmo' ? 'Your rooms on all shards run' : 'Your rooms run';
    if (!(await ask(`Switch ${name} to the code branch "${branch}"?\n\n${where} its code from the next tick on${from ? `, instead of "${from}"` : ''}.`, 'Switch'))) return;
    if (name !== profile) return;
    switching = true;
    error = '';
    try {
      await branches.activate(name, branch);
      if (name === profile) await read();
    } catch (e) {
      if (name === profile) error = String(e);
    } finally {
      switching = false;
    }
  }
</script>

<svelte:window {onfocus} />

<Fold id="control.branch" title="Code branch">
  {#if list}
    <div class="row">
      <select bind:value={picked} disabled={switching} aria-label="Code branch">
        {#each list as b (b.name)}<option value={b.name}>{b.name}{b.active ? ' (active)' : ''}</option>{/each}
      </select>
      <button class:primary={picked !== active} onclick={activate} disabled={switching || !picked || picked === active}>{switching ? 'Switching…' : 'Switch…'}</button>
    </div>
    {#if active && current.branch !== active}
      <p class="small muted">Deploy uploads to <b>{current.branch}</b> (Settings → Profiles), which is not the active branch.</p>
    {/if}
  {:else if !error}
    <p class="small muted">{reachable === false ? 'Shown once the server answers.' : 'Loading…'}</p>
  {/if}
  {#if error}<p class="small fail">{error} <button class="link" onclick={read}>Reload the list</button></p>{/if}
</Fold>

<style>
  .row { display: flex; gap: 8px; }
  select { flex: 1; min-width: 0; }
  p { margin: 6px 0 0; overflow-wrap: anywhere; }
  .small { font-size: 12px; }
  .link { background: none; border: none; padding: 0 0 0 6px; color: var(--accent); cursor: pointer; text-decoration: underline; font: inherit; }
</style>
