// Frame timing for the fps display and the bench.

/** Measures the time between frames while `alive`. */
export function frameTimes(alive: () => boolean) {
  const frames: number[] = [];
  let lastFrame = performance.now();
  let worst: number | null = null;
  function onFrame(now: number) {
    if (!alive()) return;
    const dt = now - lastFrame;
    lastFrame = now;
    frames.push(dt);
    if (frames.length > 240) frames.shift();
    if (worst !== null) worst = Math.max(worst, dt);
    requestAnimationFrame(onFrame);
  }
  requestAnimationFrame(onFrame);
  return {
    /** Frames per second, and the time 95 % of the last frames stayed under (ms). */
    fps: () => {
      const s = [...frames].sort((a, b) => a - b);
      const mean = s.reduce((a, b) => a + b, 0) / (s.length || 1);
      return { fps: +(1000 / mean).toFixed(1), p95: +(s[Math.floor(s.length * 0.95)] ?? 0).toFixed(1) };
    },
    /** From now on the longest frame is kept; `takeWorst` gives it and stops. */
    watchWorst: () => (worst = 0),
    takeWorst: () => {
      const ms = Math.round(worst ?? 0);
      worst = null;
      return ms;
    },
  };
}
