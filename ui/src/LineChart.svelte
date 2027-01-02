<script lang="ts" module>
  let count = 0;
</script>

<script lang="ts">
  // A line chart in SVG: time across, value up, round steps on both axes, soft lines, and all values under the mouse.
  // Gaps longer than `gap` seconds (the app was not running) are left open instead of drawn as a line.
  // `extra`: more lines on the same scale (e.g. one per shard), each with its name and colour.
  // `onzoom`: called with the time range dragged over, and with null on a double click; the owner passes it back as
  // `from` and `to`, so several charts can zoom together.
  import { curve, groupMarkers, inView, MARKS, nearest, niceTicks, pieces, timeTicks, valueRange, type Marker, type Point, type Range } from './chart';

  type Series = { name: string; color: string; points: Point[] };
  let {
    points,
    from,
    to,
    format = (v: number) => v.toFixed(1),
    /** The labels at the side, where they are shorter than the values under the mouse. */
    axis = format,
    gap = 900,
    breaks = [],
    color = 'var(--accent)',
    name = '',
    extra = [],
    zero = false,
    height = 170,
    markers = [],
    onzoom,
  }: {
    points: Point[]; from: number; to: number; format?: (v: number) => string; axis?: (v: number) => string; gap?: number; breaks?: number[]; color?: string; name?: string; extra?: Series[];
    /** The value axis starts at 0. */
    zero?: boolean; height?: number; markers?: Marker[]; onzoom?: (r: Range | null) => void;
  } = $props();
  const id = `chart-${count++}`;
  const all = $derived<Series[]>(
    [{ name, color, points }, ...extra].map((s) => ({ ...s, points: inView(s.points, { from, to }) })).filter((s) => s.points.length),
  );

  // Drawn at the width it is shown at (one unit a pixel), so labels keep their size in wide boxes.
  let width = $state(600);
  const W = $derived(Math.max(200, width));
  const H = $derived(height);
  /** Under the mouse, in pixels. */
  let mouse = $state<number | null>(null);
  let drag = $state<number | null>(null);

  const range = $derived(valueRange(all.flatMap((s) => s.points.map((p) => p[1])), zero));
  const ticks = $derived(niceTicks(range.lo, range.hi));
  // Room on the left for the longest value label, above for the events' signs.
  const PAD = $derived({ l: Math.max(36, 6.6 * Math.max(...ticks.map((v) => axis(v).length)) + 12), r: 10, t: markers.length ? 20 : 8, b: 20 });
  const x = $derived((t: number) => PAD.l + ((t - from) / Math.max(1, to - from)) * (W - PAD.l - PAD.r));
  const y = $derived((v: number) => PAD.t + (1 - (v - range.lo) / (range.hi - range.lo)) * (H - PAD.t - PAD.b));
  const timeAt = (px: number) => from + ((px - PAD.l) / (W - PAD.l - PAD.r)) * (to - from);
  const lines = $derived(
    all.map((s) => {
      const parts = pieces(s.points, gap, breaks).map((p) => p.map(([t, v]): Point => [x(t), y(v)]));
      return { s, d: parts.map(curve).join(''), parts };
    }),
  );
  // A single line stands on a soft area; with more they would cover each other.
  const area = $derived(
    lines.length === 1 ? lines[0].parts.filter((p) => p.length > 1).map((p) => `${curve(p)}L${p[p.length - 1][0].toFixed(1)},${H - PAD.b}L${p[0][0].toFixed(1)},${H - PAD.b}Z`).join('') : '',
  );
  const groups = $derived(groupMarkers(markers.filter((m) => m.t >= from && m.t <= to), x));

  /** Twice the same label (small ranges in a coarse format) says nothing: once is enough. */
  const labels = $derived(ticks.map((v, i) => ({ v, text: i && axis(ticks[i - 1]) === axis(v) ? '' : axis(v) })));
  const days = $derived(to - from > 2 * 86400);
  const timeLabel = (t: number) => {
    const d = new Date(t * 1000);
    return days || (d.getHours() === 0 && d.getMinutes() === 0)
      ? d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
      : d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
  };
  const when = (t: number) => new Date(t * 1000).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });

  const hover = $derived.by(() => {
    if (mouse === null || !all.length) return null;
    const t = timeAt(mouse);
    // The nearest point of any line sets the time; a line with nothing near it there stays out.
    const near = all.map((s) => nearest(s.points, t)!).reduce((a, b) => (Math.abs(b[0] - t) < Math.abs(a[0] - t) ? b : a));
    const reach = Math.min(gap, (to - from) / 10);
    const at = all.map((s) => ({ s, p: nearest(s.points, near[0])! })).filter((a) => Math.abs(a.p[0] - near[0]) <= reach);
    const mark = groups.find((g) => Math.abs(g.x - mouse!) <= 7);
    return { x: x(near[0]), t: near[0], at: at.sort((a, b) => b.p[1] - a.p[1]), mark };
  });

  const at = (e: PointerEvent) => {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    return Math.min(W - PAD.r, Math.max(PAD.l, ((e.clientX - r.left) / r.width) * W));
  };
  function down(e: PointerEvent) {
    if (!onzoom || e.button !== 0) return;
    drag = at(e);
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function up(e: PointerEvent) {
    if (drag === null) return;
    const [a, b] = [Math.min(drag, at(e)), Math.max(drag, at(e))];
    drag = null;
    // Less than that is a click; a range of seconds shows nothing.
    if (b - a > 8 && timeAt(b) - timeAt(a) >= 300) onzoom?.({ from: timeAt(a), to: timeAt(b) });
  }
</script>

<div class="box" bind:clientWidth={width}>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<svg viewBox="0 0 {W} {H}" width={W} height={H} role="img" aria-label={name || 'chart'} class:zoomable={!!onzoom}
  onpointermove={(e) => (mouse = at(e))} onpointerleave={() => (mouse = null)} onpointerdown={down} onpointerup={up} onpointercancel={() => (drag = null)}
  ondblclick={() => onzoom?.(null)}>
  <defs>
    <clipPath {id}><rect x={PAD.l} y={PAD.t - 2} width={W - PAD.l - PAD.r} height={H - PAD.t - PAD.b + 4} /></clipPath>
    <linearGradient id="{id}-fill" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color={all[0]?.color ?? color} stop-opacity="0.22" /><stop offset="1" stop-color={all[0]?.color ?? color} stop-opacity="0.02" />
    </linearGradient>
  </defs>
  {#if all.length}
    {#each labels as l (l.v)}
      <line class="grid" x1={PAD.l} x2={W - PAD.r} y1={y(l.v)} y2={y(l.v)} />
      <text class="lbl" x={PAD.l - 6} y={y(l.v) + 3.5} text-anchor="end">{l.text}</text>
    {/each}
  {/if}
  <line class="axis" x1={PAD.l} x2={W - PAD.r} y1={H - PAD.b} y2={H - PAD.b} />
  {#each timeTicks(from, to, Math.max(2, Math.floor(W / 90))) as t (t)}
    <line class="axis" x1={x(t)} x2={x(t)} y1={H - PAD.b} y2={H - PAD.b + 3} />
    <text class="lbl" x={Math.min(Math.max(x(t), PAD.l + 14), W - 20)} y={H - 5} text-anchor="middle">{timeLabel(t)}</text>
  {/each}
  <g clip-path="url(#{id})">
    {#if area}<path d={area} fill="url(#{id}-fill)" />{/if}
    {#each lines as l (l.s.name)}<path d={l.d} fill="none" stroke={l.s.color} stroke-width="2" stroke-linejoin="round" stroke-linecap="round" />{/each}
  </g>
  {#if !all.length}<text class="lbl" x={(PAD.l + W) / 2} y={H / 2} text-anchor="middle">No values recorded in this range yet.</text>{/if}
  {#each groups as g (g.x)}
    {@const m = MARKS[g.kind]}
    <line class="mark" x1={g.x} x2={g.x} y1={PAD.t - 4} y2={H - PAD.b} style:stroke={m.color} />
    <text class="sign" x={g.x} y={PAD.t - 7} text-anchor="middle" style:fill={m.color}>{m.sign}{g.list.length > 1 ? g.list.length : ''}</text>
  {/each}
  {#if drag !== null && mouse !== null}
    <rect class="zoom" x={Math.min(drag, mouse)} y={PAD.t} width={Math.abs(mouse - drag)} height={H - PAD.t - PAD.b} />
  {:else if hover}
    <line class="cursor" x1={hover.x} x2={hover.x} y1={PAD.t} y2={H - PAD.b} />
    {#each hover.at as a (a.s.name)}<circle cx={x(a.p[0])} cy={y(a.p[1])} r="3.5" fill={a.s.color} />{/each}
  {/if}
</svg>
{#if hover && drag === null}
  <div class="tip" class:left={hover.x > W / 2} style:left={hover.x > W / 2 ? null : `${hover.x + 12}px`} style:right={hover.x > W / 2 ? `${W - hover.x + 12}px` : null} style:top="{PAD.t}px">
    <div class="when">{when(hover.t)}</div>
    {#each hover.at as a (a.s.name)}<div class="row"><i style:background={a.s.color}></i>{#if a.s.name}<span>{a.s.name}</span>{/if}<b>{format(a.p[1])}</b></div>{/each}
    {#if hover.mark}{#each hover.mark.list.slice(0, 6) as m, i (i)}<div class="event"><span style:color={MARKS[m.kind].color}>{MARKS[m.kind].sign}</span> {m.text}</div>{/each}
      {#if hover.mark.list.length > 6}<div class="when">and {hover.mark.list.length - 6} more</div>{/if}{/if}
  </div>
{/if}
</div>

<style>
  .box { width: 100%; min-width: 0; position: relative; }
  svg { display: block; }
  .zoomable { cursor: crosshair; touch-action: pan-y; user-select: none; -webkit-user-select: none; }
  .axis { stroke: var(--line); }
  .grid { stroke: var(--line); opacity: 0.55; }
  .cursor { stroke: var(--muted); stroke-dasharray: 3 3; }
  .mark { stroke-dasharray: 4 3; opacity: 0.55; }
  .sign { font-size: 11px; }
  .zoom { fill: var(--accent); opacity: 0.18; }
  .lbl { fill: var(--muted); font-size: 10.5px; font-family: var(--mono); }
  .tip { position: absolute; z-index: 5; pointer-events: none; background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; padding: 5px 9px; font-size: 12px; box-shadow: 0 4px 14px rgba(0, 0, 0, 0.3); max-width: 260px; }
  .when { color: var(--muted); font-size: 11px; }
  .row { display: flex; align-items: center; gap: 6px; white-space: nowrap; }
  .row b { margin-left: auto; padding-left: 10px; font-family: var(--mono); font-weight: 600; }
  .row i { width: 8px; height: 8px; border-radius: 50%; flex: none; }
</style>
