<script lang="ts">
  // Which widgets the top row of the Room View tab shows, in which order, and how. Every change shows (and is saved) at once.
  import type { Widget } from './api';
  import { clampTicks, hasViews, MAX_TICKS, MAX_WIDGETS, MIN_TICKS, widget, WIDGETS } from './statusTiles';

  let { widgets, usual, onchange }: { widgets: Widget[]; usual: boolean; onchange: (l: Widget[] | null) => void } = $props();

  const of = (kind: Widget['kind']) => WIDGETS.find((w) => w.kind === kind)!;
  const addable = $derived(WIDGETS.filter((w) => hasViews(w.kind) || !widgets.some((x) => x.kind === w.kind)));
  const copy = () => widgets.map((w) => ({ ...w }));

  function move(i: number, by: number) {
    const l = copy();
    [l[i], l[i + by]] = [l[i + by], l[i]];
    onchange(l);
  }
  function change(i: number, to: Partial<Widget>) {
    const l = copy();
    l[i] = { ...l[i], ...to };
    onchange(l);
  }
</script>

<section class="editor" aria-label="Widgets">
  <ol>
    {#each widgets as w, i (i)}
      <li>
        <span class="name" title={of(w.kind).about}>{of(w.kind).label}</span>
        <button onclick={() => move(i, -1)} disabled={i === 0} title="Further left" aria-label="Move {of(w.kind).label} further left">←</button>
        <button onclick={() => move(i, 1)} disabled={i === widgets.length - 1} title="Further right" aria-label="Move {of(w.kind).label} further right">→</button>
        <button onclick={() => onchange(copy().filter((_, j) => j !== i))} title="Remove" aria-label="Remove {of(w.kind).label}">✕</button>
        {#if hasViews(w.kind)}
          <span class="how">
            <select value={w.view} onchange={(e) => change(i, { view: e.currentTarget.value as Widget['view'] })} aria-label="What {of(w.kind).label} shows">
              <option value="now">now</option>
              <option value="average">average</option>
              <option value="graph">graph</option>
            </select>
            {#if w.view !== 'now'}
              <label>of <input type="number" min={MIN_TICKS} max={MAX_TICKS} value={w.ticks}
                onchange={(e) => { const t = clampTicks(e.currentTarget.valueAsNumber); e.currentTarget.value = String(t); change(i, { ticks: t }); }} /> ticks</label>
            {/if}
          </span>
        {/if}
      </li>
    {/each}
  </ol>
  <div class="add">
    <span class="muted">Add:</span>
    {#each addable as w (w.kind)}
      <button onclick={() => onchange([...copy(), widget(w.kind)])} disabled={widgets.length >= MAX_WIDGETS} title={w.about}>+ {w.label}</button>
    {/each}
    <span class="grow"></span>
    <button onclick={() => onchange(null)} disabled={usual} title="Back to the widgets STILLSUIT starts with">Reset</button>
  </div>
</section>

<style>
  .editor { background: var(--panel); border: 1px solid var(--accent); border-radius: 8px; padding: 10px 12px; font-size: 13px; }
  ol { list-style: none; margin: 0 0 10px; padding: 0; display: flex; flex-wrap: wrap; gap: 8px; }
  li { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; padding: 4px 6px 4px 10px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; }
  .name { font-weight: 600; margin-right: 4px; }
  li button { padding: 1px 7px; }
  .how, .how label { display: flex; align-items: center; gap: 4px; }
  input { width: 72px; padding: 2px 6px; }
  .add { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .add button { padding: 2px 9px; }
  .grow { flex: 1; }
</style>
