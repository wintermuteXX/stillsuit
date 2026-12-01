<script lang="ts">
  // A small line chart in SVG: time across, value up, labels for the range, and the value under the mouse.
  // Gaps longer than `gap` seconds (the app was not running) are left open instead of drawn as a line.
  let {
    points,
    from,
    to,
    format = (v: number) => v.toFixed(1),
    gap = 900,
    color = 'var(--accent)',
  }: { points: [number, number][]; from: number; to: number; format?: (v: number) => string; gap?: number; color?: string } = $props();

  const W = 600;
  const H = 140;
  const PAD = { l: 52, r: 8, t: 8, b: 20 };
  let hover = $state<[number, number] | null>(null);

  const range = $derived.by(() => {
    if (!points.length) return { lo: 0, hi: 1 };
    let lo = Math.min(...points.map((p) => p[1]));
    let hi = Math.max(...points.map((p) => p[1]));
    if (hi === lo) {
      hi += Math.abs(hi) * 0.05 || 1;
      lo -= Math.abs(lo) * 0.05 || 0;
    }
    return { lo, hi };
  });
  const x = (t: number) => PAD.l + ((t - from) / Math.max(1, to - from)) * (W - PAD.l - PAD.r);
  const y = (v: number) => PAD.t + (1 - (v - range.lo) / (range.hi - range.lo)) * (H - PAD.t - PAD.b);
  const path = $derived.by(() => {
    let d = '';
    let last: number | null = null;
    for (const [t, v] of points) {
      d += `${last === null || t - last > gap ? 'M' : 'L'}${x(t).toFixed(1)},${y(v).toFixed(1)} `;
      last = t;
    }
    return d;
  });
  const timeLabel = (t: number) => {
    const d = new Date(t * 1000);
    return to - from > 2 * 86400 ? d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' }) : d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
  };

  function onMove(e: MouseEvent) {
    if (!points.length) return;
    const svg = e.currentTarget as SVGSVGElement;
    const r = svg.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * W;
    const t = from + ((px - PAD.l) / (W - PAD.l - PAD.r)) * (to - from);
    let best = points[0];
    for (const p of points) if (Math.abs(p[0] - t) < Math.abs(best[0] - t)) best = p;
    hover = best;
  }
</script>

<svg viewBox="0 0 {W} {H}" role="img" onmousemove={onMove} onmouseleave={() => (hover = null)}>
  <line class="axis" x1={PAD.l} x2={W - PAD.r} y1={H - PAD.b} y2={H - PAD.b} />
  <text class="lbl" x={PAD.l - 6} y={PAD.t + 8} text-anchor="end">{format(range.hi)}</text>
  <text class="lbl" x={PAD.l - 6} y={H - PAD.b} text-anchor="end">{format(range.lo)}</text>
  <text class="lbl" x={PAD.l} y={H - 4}>{timeLabel(from)}</text>
  <text class="lbl" x={(PAD.l + W - PAD.r) / 2} y={H - 4} text-anchor="middle">{timeLabel((from + to) / 2)}</text>
  <text class="lbl" x={W - PAD.r} y={H - 4} text-anchor="end">{timeLabel(to)}</text>
  {#if points.length}
    <path d={path} fill="none" stroke={color} stroke-width="1.6" vector-effect="non-scaling-stroke" />
  {:else}
    <text class="lbl" x={(PAD.l + W) / 2} y={H / 2} text-anchor="middle">No values recorded in this range yet.</text>
  {/if}
  {#if hover}
    <line class="cursor" x1={x(hover[0])} x2={x(hover[0])} y1={PAD.t} y2={H - PAD.b} />
    <circle cx={x(hover[0])} cy={y(hover[1])} r="3" fill={color} />
    <text class="tip" x={Math.min(x(hover[0]) + 6, W - 150)} y={PAD.t + 12}>{format(hover[1])} · {new Date(hover[0] * 1000).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}</text>
  {/if}
</svg>

<style>
  svg { width: 100%; height: auto; display: block; }
  .axis { stroke: var(--line); }
  .cursor { stroke: var(--muted); stroke-dasharray: 3 3; }
  .lbl { fill: var(--muted); font-size: 10.5px; font-family: var(--mono); }
  .tip { fill: var(--text); font-size: 11px; font-family: var(--mono); }
</style>
