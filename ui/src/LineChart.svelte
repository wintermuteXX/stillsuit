<script lang="ts">
  // A small line chart in SVG: time across, value up, labels for the range, and the value under the mouse.
  // Gaps longer than `gap` seconds (the app was not running) are left open instead of drawn as a line.
  // `extra`: more lines on the same scale (e.g. one per shard), each with its name and colour.
  type Series = { name: string; color: string; points: [number, number][] };
  let {
    points,
    from,
    to,
    format = (v: number) => v.toFixed(1),
    gap = 900,
    color = 'var(--accent)',
    name = '',
    extra = [],
  }: { points: [number, number][]; from: number; to: number; format?: (v: number) => string; gap?: number; color?: string; name?: string; extra?: Series[] } = $props();
  const all = $derived<Series[]>([{ name, color, points }, ...extra].filter((s) => s.points.length));

  // Drawn at the width it is shown at (one unit a pixel), so labels keep their size in wide boxes.
  let width = $state(600);
  const W = $derived(Math.max(200, width));
  const H = 140;
  /** Under the mouse: the time and, per line, its nearest value. */
  let hover = $state<{ t: number; at: { s: Series; p: [number, number] }[] } | null>(null);

  const range = $derived.by(() => {
    const vals = all.flatMap((s) => s.points.map((p) => p[1]));
    if (!vals.length) return { lo: 0, hi: 1 };
    let lo = Math.min(...vals);
    let hi = Math.max(...vals);
    if (hi === lo) {
      hi += Math.abs(hi) * 0.05 || 1;
      lo -= Math.abs(lo) * 0.05 || 0;
    }
    return { lo, hi };
  });
  // Room on the left for the longest value label.
  const PAD = $derived({ l: Math.max(44, 7 * Math.max(format(range.hi).length, format(range.lo).length) + 12), r: 8, t: 8, b: 20 });
  const x = (t: number) => PAD.l + ((t - from) / Math.max(1, to - from)) * (W - PAD.l - PAD.r);
  const y = (v: number) => PAD.t + (1 - (v - range.lo) / (range.hi - range.lo)) * (H - PAD.t - PAD.b);
  const pathOf = (pts: [number, number][]) => {
    let d = '';
    let last: number | null = null;
    for (const [t, v] of pts) {
      d += `${last === null || t - last > gap ? 'M' : 'L'}${x(t).toFixed(1)},${y(v).toFixed(1)} `;
      last = t;
    }
    return d;
  };
  const timeLabel = (t: number) => {
    const d = new Date(t * 1000);
    return to - from > 2 * 86400 ? d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' }) : d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
  };

  function onMove(e: MouseEvent) {
    if (!all.length) return;
    const svg = e.currentTarget as SVGSVGElement;
    const r = svg.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * W;
    const t = from + ((px - PAD.l) / (W - PAD.l - PAD.r)) * (to - from);
    const at = all.map((s) => {
      let best = s.points[0];
      for (const p of s.points) if (Math.abs(p[0] - t) < Math.abs(best[0] - t)) best = p;
      return { s, p: best };
    });
    hover = { t: at[0].p[0], at };
  }
</script>

<div class="box" bind:clientWidth={width}>
<svg viewBox="0 0 {W} {H}" width={W} height={H} role="img" onmousemove={onMove} onmouseleave={() => (hover = null)}>
  <line class="axis" x1={PAD.l} x2={W - PAD.r} y1={H - PAD.b} y2={H - PAD.b} />
  <text class="lbl" x={PAD.l - 6} y={PAD.t + 8} text-anchor="end">{format(range.hi)}</text>
  <text class="lbl" x={PAD.l - 6} y={H - PAD.b} text-anchor="end">{format(range.lo)}</text>
  <text class="lbl" x={PAD.l} y={H - 4}>{timeLabel(from)}</text>
  <text class="lbl" x={(PAD.l + W - PAD.r) / 2} y={H - 4} text-anchor="middle">{timeLabel((from + to) / 2)}</text>
  <text class="lbl" x={W - PAD.r} y={H - 4} text-anchor="end">{timeLabel(to)}</text>
  {#if all.length}
    {#each all as s (s.name)}<path d={pathOf(s.points)} fill="none" stroke={s.color} stroke-width="1.6" vector-effect="non-scaling-stroke" />{/each}
  {:else}
    <text class="lbl" x={(PAD.l + W) / 2} y={H / 2} text-anchor="middle">No values recorded in this range yet.</text>
  {/if}
  {#if hover}
    {@const tx = Math.min(x(hover.t) + 6, W - 170)}
    <line class="cursor" x1={x(hover.t)} x2={x(hover.t)} y1={PAD.t} y2={H - PAD.b} />
    {#each hover.at as a, i (a.s.name)}
      <circle cx={x(a.p[0])} cy={y(a.p[1])} r="3" fill={a.s.color} />
      <text class="tip" x={tx} y={PAD.t + 12 + i * 13} style:fill={hover.at.length > 1 ? a.s.color : null}>{a.s.name ? `${a.s.name} ` : ''}{format(a.p[1])}{i === 0 ? ` · ${new Date(hover.t * 1000).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}` : ''}</text>
    {/each}
  {/if}
</svg>
</div>

<style>
  .box { width: 100%; min-width: 0; }
  svg { display: block; }
  .axis { stroke: var(--line); }
  .cursor { stroke: var(--muted); stroke-dasharray: 3 3; }
  .lbl { fill: var(--muted); font-size: 10.5px; font-family: var(--mono); }
  .tip { fill: var(--text); font-size: 11px; font-family: var(--mono); }
</style>
