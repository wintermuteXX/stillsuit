// The pictures of the world map: terrain (the server's, or drawn tile by tile close up) and the players' badges. Loaded
// when first needed and kept.
import * as terrain from './terrain';

/** Where the app's own address scheme answers; Windows' web engine writes it differently. */
export const SRV = navigator.userAgent.includes('Windows') ? 'http://srv.localhost/' : 'srv://localhost/';
const PIC = `${SRV}map/`;
/** No srv scheme in the browser mock. */
export const BADGES = !(import.meta.env.DEV && location.search.includes('mock'));
/** How many pictures are read back at the same time for the exits. */
const READING = 24;
/** The most pixels kept in drawn rooms (about 4 bytes each). */
const DETAIL_BUDGET = 24_000_000;

export type MapPictures = ReturnType<typeof mapPictures>;

/**
 * `where`: whose map it is. `redrawNow`: called when pictures came, once a frame. `counted`: told of every picture asked for, for the
 * messages over the map.
 */
export function mapPictures(
  where: () => { profile: string; shard: string | null },
  redrawNow: () => void,
  counted: (what: 'terrain' | 'badges', img: HTMLImageElement) => void,
) {
  // Pictures come by the hundred: one drawing for all that came since the last frame.
  let due = 0;
  const redraw = () => {
    due ||= requestAnimationFrame(() => {
      due = 0;
      redrawNow();
    });
  };
  const keyOf = (room: string) => `${where().profile}|${where().shard ?? ''}|${room}`;
  /** Resets so far; in the addresses, so the web engine does not give its own copies. */
  let resets = 0;
  const again = () => (resets ? `?reset=${resets}` : '');
  const terrainUrl = (room: string) => {
    const { profile, shard } = where();
    return `${shard ? `${PIC}${profile}/${shard}` : `${SRV}lmap/${profile}`}/${room}.png${again()}`;
  };
  const pics = new Map<string, HTMLImageElement | 'failed'>();
  // The browser mock: made-up rooms, drawn as small as the pictures, a few in each frame.
  const demoPics = new Map<string, HTMLCanvasElement>();
  function demoPic(room: string): HTMLCanvasElement | null {
    const c = demoPics.get(room);
    if (c || paintBudget <= 0) {
      if (!c) redraw();
      return c ?? null;
    }
    paintBudget--;
    const made = terrain.paint(terrain.demo(room), 3);
    demoPics.set(room, made);
    return made;
  }
  // The MMO has official pictures per shard; other servers draw them from their own terrain (lmap).
  function pic(room: string): HTMLImageElement | HTMLCanvasElement | null {
    if (!where().profile) return null;
    if (!BADGES) return demoPic(room);
    const key = keyOf(room);
    const p = pics.get(key);
    if (p === 'failed') return null;
    if (p) return p.complete && p.naturalWidth ? p : null;
    const img = new Image();
    img.onload = () => redraw();
    img.onerror = () => pics.set(key, 'failed');
    counted('terrain', img);
    img.src = terrainUrl(room);
    pics.set(key, img);
    return null;
  }

  // Terrain per tile, read back from the picture once (a picture loaded for reading: crossOrigin, so the canvas may
  // read it; the picture on the map is left as it is). The mock has no pictures: made-up terrain there.
  const grids = new Map<string, Uint8Array | 'loading' | 'failed'>();
  let reading = 0;
  function grid(room: string): Uint8Array | null {
    if (!where().profile) return null;
    const key = keyOf(room);
    const g = grids.get(key);
    if (g instanceof Uint8Array) return g;
    if (g) return null;
    if (!BADGES) {
      const d = terrain.demo(room);
      grids.set(key, d);
      return d;
    }
    grids.set(key, 'loading');
    reading++;
    const mine = resets;
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      reading--;
      if (mine !== resets) return redraw();
      try {
        const c = document.createElement('canvas');
        c.width = c.height = 150;
        const x = c.getContext('2d', { willReadFrequently: true })!;
        x.drawImage(img, 0, 0, 150, 150);
        grids.set(key, terrain.decode(x.getImageData(0, 0, 150, 150).data));
      } catch {
        grids.set(key, 'failed');
      }
      redraw();
    };
    img.onerror = () => {
      reading--;
      if (mine === resets) grids.set(key, 'failed');
      redraw();
    };
    img.src = terrainUrl(room);
    return null;
  }
  const ways = new Map<string, terrain.Exits>();
  /** Where a room is open to the east and south; none until its terrain is read, a few rooms at a time. */
  function exits(room: string): terrain.Exits | null {
    const key = keyOf(room);
    const known = ways.get(key);
    if (known) return known;
    // Only once the picture itself is there, so it is not fetched twice.
    if (!grids.has(key) && (reading >= READING || (BADGES && !pic(room)))) return null;
    const tiles = grid(room);
    if (!tiles) return null;
    const found = terrain.exits(tiles);
    ways.set(key, found);
    return found;
  }
  /** Rooms drawn at a scale, newest last; the oldest go when they hold more than DETAIL_BUDGET pixels. */
  const painted = new Map<string, HTMLCanvasElement>();
  let paintedPx = 0;
  /** Rooms still to be drawn in this frame; the rest wait for the next ones (the picture stands in meanwhile). */
  let paintBudget = 0;
  let paintMore = 0;
  function paintedRoom(room: string, tiles: Uint8Array, t: number): HTMLCanvasElement | null {
    const key = `${keyOf(room)}|${t}`;
    let c = painted.get(key);
    if (c) {
      painted.delete(key);
      painted.set(key, c);
      return c;
    }
    if (paintBudget <= 0) {
      if (!paintMore) paintMore = requestAnimationFrame(() => { paintMore = 0; redraw(); });
      return null;
    }
    paintBudget--;
    c = terrain.paint(tiles, t);
    painted.set(key, c);
    paintedPx += c.width * c.height;
    for (const [k, old] of painted) {
      if (paintedPx <= DETAIL_BUDGET || k === key) break;
      painted.delete(k);
      paintedPx -= old.width * old.height;
    }
    return c;
  }

  // Player badges from the server (through the srv scheme), loaded when first needed and kept.
  const badgePics = new Map<string, HTMLImageElement | 'failed'>();
  const badgeUrl = (user: string) => `${SRV}badge/${where().profile}/${encodeURIComponent(user)}.svg${again()}`;
  function badge(user: string): HTMLImageElement | null {
    if (!where().profile || !BADGES) return null;
    const p = badgePics.get(user);
    if (p === 'failed') return null;
    if (p) return p.complete && p.naturalWidth ? p : null;
    const img = new Image();
    img.onload = () => redraw();
    img.onerror = () => badgePics.set(user, 'failed');
    counted('badges', img);
    img.src = badgeUrl(user);
    badgePics.set(user, img);
    return null;
  }

  return {
    terrain: pic,
    exits,
    /** The room drawn tile by tile with `t` pixels per tile; none until its terrain is read (and it is its turn). */
    close: (room: string, t: number) => {
      const tiles = grid(room);
      return tiles ? paintedRoom(room, tiles, t) : null;
    },
    badge,
    badgeUrl,
    /** Before each drawing: this many rooms may be drawn tile by tile in it. */
    newFrame: () => {
      paintBudget = 8;
    },
    /** Everything goes and is asked for again. */
    reset: () => {
      resets++;
      pics.clear();
      grids.clear();
      ways.clear();
      painted.clear();
      paintedPx = 0;
      badgePics.clear();
    },
    stop: () => {
      cancelAnimationFrame(paintMore);
      cancelAnimationFrame(due);
    },
  };
}
