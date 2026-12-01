// RoomVisuals: what a bot draws with `room.visual`, as the server sends it with each room update (one JSON object
// per line: t = c circle, l line, r rect, p poly, t text; s = style). Drawn on a 2D canvas over the room, in the
// game's units: a tile is 1, its centre is the integer coordinate. Defaults as in the game's documentation.

type Style = Record<string, any>;
export type Visual = { t: string; s?: Style; [k: string]: any };

/** The lines of one tick's drawing; broken lines are skipped. */
export function parseVisuals(text: string): Visual[] {
  const out: Visual[] = [];
  for (const line of text.split('\n')) {
    if (!line.trim()) continue;
    try {
      const v = JSON.parse(line);
      if (v && typeof v.t === 'string') out.push(v);
    } catch {
      // a bot's broken line must not stop the rest
    }
  }
  return out;
}

/** `font` is a size in tiles (0.5) or a CSS-like string ("bold 0.7 serif"); the size is in tiles. */
export function parseFont(font: unknown): { size: number; css: (px: number) => string } {
  if (typeof font === 'number') return { size: font, css: (px) => `${px}px sans-serif` };
  if (typeof font === 'string') {
    const parts = font.trim().split(/\s+/);
    const i = parts.findIndex((p) => /^\d*\.?\d+(px)?$/.test(p));
    if (i >= 0) {
      const size = parseFloat(parts[i]);
      const before = parts.slice(0, i).join(' ');
      const family = parts.slice(i + 1).join(' ') || 'sans-serif';
      return { size, css: (px) => `${before ? before + ' ' : ''}${px}px ${family}` };
    }
  }
  return { size: 0.5, css: (px) => `${px}px sans-serif` };
}

function dash(ctx: CanvasRenderingContext2D, lineStyle: unknown, width: number) {
  if (lineStyle === 'dashed') ctx.setLineDash([width * 4, width * 3]);
  else if (lineStyle === 'dotted') ctx.setLineDash([width, width * 2]);
  else ctx.setLineDash([]);
}

const point = (p: any): [number, number] | null =>
  Array.isArray(p) && p.length >= 2 ? [Number(p[0]), Number(p[1])] : p && typeof p === 'object' ? [Number(p.x), Number(p.y)] : null;

/** Draws one tick's visuals; `cell` is a tile in canvas pixels. */
export function drawVisuals(ctx: CanvasRenderingContext2D, visuals: Visual[], cell: number) {
  const X = (x: number) => (x + 0.5) * cell;
  const Y = (y: number) => (y + 0.5) * cell;
  for (const v of visuals) {
    const s: Style = v.s ?? {};
    ctx.save();
    try {
      switch (v.t) {
        case 'c': {
          ctx.globalAlpha = s.opacity ?? 0.5;
          ctx.beginPath();
          ctx.arc(X(v.x), Y(v.y), (s.radius ?? 0.15) * cell, 0, Math.PI * 2);
          const fill = s.fill ?? '#ffffff';
          if (fill && fill !== 'transparent') {
            ctx.fillStyle = fill;
            ctx.fill();
          }
          if (s.stroke) {
            ctx.lineWidth = (s.strokeWidth ?? 0.1) * cell;
            dash(ctx, s.lineStyle, ctx.lineWidth);
            ctx.strokeStyle = s.stroke;
            ctx.stroke();
          }
          break;
        }
        case 'l': {
          ctx.globalAlpha = s.opacity ?? 0.5;
          ctx.lineWidth = (s.width ?? 0.1) * cell;
          dash(ctx, s.lineStyle, ctx.lineWidth);
          ctx.strokeStyle = s.color ?? '#ffffff';
          ctx.beginPath();
          ctx.moveTo(X(v.x1), Y(v.y1));
          ctx.lineTo(X(v.x2), Y(v.y2));
          ctx.stroke();
          break;
        }
        case 'r': {
          ctx.globalAlpha = s.opacity ?? 0.5;
          // x, y is the top-left corner in game units (rect(x - 0.5, y - 0.5, 1, 1) covers tile x, y).
          const x = (v.x + 0.5) * cell;
          const y = (v.y + 0.5) * cell;
          const w = v.w * cell;
          const h = v.h * cell;
          const fill = s.fill ?? '#ffffff';
          if (fill && fill !== 'transparent') {
            ctx.fillStyle = fill;
            ctx.fillRect(x, y, w, h);
          }
          if (s.stroke) {
            ctx.lineWidth = (s.strokeWidth ?? 0.1) * cell;
            dash(ctx, s.lineStyle, ctx.lineWidth);
            ctx.strokeStyle = s.stroke;
            ctx.strokeRect(x, y, w, h);
          }
          break;
        }
        case 'p': {
          const pts = (Array.isArray(v.points) ? v.points : []).map(point).filter((p: unknown): p is [number, number] => !!p);
          if (pts.length < 2) break;
          ctx.globalAlpha = s.opacity ?? 0.5;
          ctx.beginPath();
          ctx.moveTo(X(pts[0][0]), Y(pts[0][1]));
          for (const [x, y] of pts.slice(1)) ctx.lineTo(X(x), Y(y));
          if (s.fill && s.fill !== 'transparent') {
            ctx.fillStyle = s.fill;
            ctx.fill();
          }
          const stroke = s.stroke ?? '#ffffff';
          if (stroke && stroke !== 'transparent') {
            ctx.lineWidth = (s.strokeWidth ?? 0.1) * cell;
            dash(ctx, s.lineStyle, ctx.lineWidth);
            ctx.strokeStyle = stroke;
            ctx.stroke();
          }
          break;
        }
        case 't': {
          const text = String(v.text ?? '');
          if (!text) break;
          const font = parseFont(s.font);
          const px = font.size * cell;
          ctx.font = font.css(px);
          ctx.textAlign = s.align === 'left' || s.align === 'right' ? s.align : 'center';
          ctx.textBaseline = 'alphabetic';
          ctx.globalAlpha = s.opacity ?? 1;
          const x = X(v.x);
          const y = Y(v.y);
          if (s.backgroundColor) {
            const pad = (s.backgroundPadding ?? 0.3) * cell;
            const w = ctx.measureText(text).width;
            const left = ctx.textAlign === 'center' ? x - w / 2 : ctx.textAlign === 'right' ? x - w : x;
            ctx.fillStyle = s.backgroundColor;
            ctx.fillRect(left - pad, y - px * 0.85 - pad / 2, w + pad * 2, px + pad);
          }
          if (s.stroke) {
            ctx.lineWidth = (s.strokeWidth ?? 0.15) * cell;
            ctx.strokeStyle = s.stroke;
            ctx.strokeText(text, x, y);
          }
          ctx.fillStyle = s.color ?? '#ffffff';
          ctx.fillText(text, x, y);
          break;
        }
      }
    } catch {
      // skip what cannot be drawn
    }
    ctx.restore();
  }
}
