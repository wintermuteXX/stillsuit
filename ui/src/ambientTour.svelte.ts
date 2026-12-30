// Ambient mode (ambient.ts): fullscreen, no controls, the camera tours your rooms and the busiest ones on its own
// and goes at once to a room where the voice monitor reports a fight, a nuke, a new level or a new room. Esc ends it.
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import * as amb from './ambient';
import type { Heat } from './heat';
import { DETAIL_ROOM_SIZE, MAX_SIZE, MIN_SIZE, parseRoom } from './mapView';

const DWELL_MS = 22_000;
const URGENT = new Set(['attack', 'battle', 'battle-end', 'nuke', 'rcl', 'room-gained', 'room-lost']);

/** The map the tour flies over. */
export type TourMap = {
  profile: () => string;
  view: () => amb.View;
  look: (v: amb.View) => void;
  /** Width and height on the screen, in CSS pixels. */
  box: () => [number, number];
  own: () => string[];
  /** Traffic per room so far. */
  traffic: () => ReturnType<Heat['totals']>;
  ownerOf: (room: string) => string | null;
  /** The camera rests: what is in view may be loaded. */
  settled: () => void;
};

export function ambientTour(map: TourMap) {
  let on = $state(false);
  let caption = $state<{ room: string; owner: string | null; line: string } | null>(null);
  let clock = $state('');
  let hint = $state(false);
  let urgent: { room: string; line: string }[] = [];
  let round: string[] = [];
  let tourFrame = 0;
  let tourTimer: ReturnType<typeof setTimeout> | undefined;
  let clockTimer: ReturnType<typeof setInterval> | undefined;
  let hintTimer: ReturnType<typeof setTimeout> | undefined;
  let wasFull = false;
  const unlistenVoice = listen<{ profile: string; notice: { notice: string; event?: { kind: string; room?: string | null; text: string } } }>('voice', (e) => {
    const ev = e.payload.notice.event;
    if (!on || e.payload.profile !== map.profile() || e.payload.notice.notice !== 'event' || !ev?.room || !URGENT.has(ev.kind)) return;
    const room = ev.room;
    urgent = [...urgent.filter((u) => u.room !== room), { room, line: ev.text }];
  });
  /** Pixels per room at a stop: the room about half the screen, close enough for every object's shape. */
  const closeSize = () => Math.min(MAX_SIZE, Math.max(DETAIL_ROOM_SIZE, Math.min(...map.box()) * 0.55));
  function fly(to: amb.View, ms: number, mid: number): Promise<void> {
    const from = map.view();
    const t0 = performance.now();
    return new Promise((done) => {
      const step = (now: number) => {
        if (!on) return done();
        const t = Math.min(1, (now - t0) / ms);
        map.look(amb.between(from, to, t, mid));
        if (t < 1) tourFrame = requestAnimationFrame(step);
        else done();
      };
      tourFrame = requestAnimationFrame(step);
    });
  }
  /** Rests at a stop, drifting slowly closer; cut short when something urgent comes in. */
  function rest(ms: number): Promise<void> {
    const from = map.view();
    const t0 = performance.now();
    return new Promise((done) => {
      const step = (now: number) => {
        if (!on) return done();
        const t = Math.min(1, (now - t0) / ms);
        map.look({ ...from, size: from.size * (1 + 0.12 * t) });
        if (t < 1 && !(urgent.length && t > 0.25)) tourFrame = requestAnimationFrame(step);
        else done();
      };
      tourFrame = requestAnimationFrame(step);
    });
  }
  async function tour() {
    while (on) {
      const next = urgent.shift();
      let room = next?.room;
      if (!room) {
        if (!round.length) round = amb.stops(map.own(), map.traffic(), 12, caption?.room);
        room = round.shift();
      }
      const p = room ? parseRoom(room) : null;
      if (!room || !p) {
        // Nothing to tour (no rooms of yours, nothing seen yet): look at the whole map and wait.
        caption = null;
        await new Promise((r) => (tourTimer = setTimeout(r, 5000)));
        continue;
      }
      caption = null;
      const from = map.view();
      const dist = Math.hypot(p.x + 0.5 - from.cx, p.y + 0.5 - from.cy);
      const to = { cx: p.x + 0.5, cy: p.y + 0.5, size: closeSize() };
      await fly(to, amb.flightMs(dist), amb.midSize(dist, Math.max(...map.box()), to.size, MIN_SIZE));
      if (!on) break;
      map.settled();
      caption = { room, owner: map.ownerOf(room), line: next?.line ?? '' };
      await rest(DWELL_MS);
    }
  }
  async function start() {
    if (on) return;
    on = true;
    urgent = [];
    round = [];
    // The whole window fills the screen (the map takes it all, see the style); back as it was afterwards.
    try {
      const win = getCurrentWindow();
      wasFull = await win.isFullscreen();
      if (!wasFull) await win.setFullscreen(true);
    } catch {
      // The browser preview has no window to make fullscreen; the map still fills the page.
    }
    const tick = () => (clock = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }));
    tick();
    clockTimer = setInterval(tick, 10_000);
    showHint();
    tour();
  }
  async function stop() {
    if (!on) return;
    on = false;
    caption = null;
    cancelAnimationFrame(tourFrame);
    clearTimeout(tourTimer);
    clearInterval(clockTimer);
    try {
      if (!wasFull) await getCurrentWindow().setFullscreen(false);
    } catch {
      // as above
    }
    map.settled();
  }
  function showHint() {
    hint = true;
    clearTimeout(hintTimer);
    hintTimer = setTimeout(() => (hint = false), 3000);
  }
  function key(e: KeyboardEvent) {
    if (on && e.key === 'Escape') {
      e.preventDefault();
      stop();
    }
  }

  window.addEventListener('keydown', key);
  return {
    get on() { return on; },
    /** The room it rests at, and what just happened there. */
    get caption() { return caption; },
    get clock() { return clock; },
    /** The line that says how to leave shows. */
    get hint() { return hint; },
    start,
    stop,
    showHint,
    /** The map goes. */
    end: () => {
      stop();
      window.removeEventListener('keydown', key);
      unlistenVoice.then((f) => f());
      clearTimeout(hintTimer);
    },
  };
}
