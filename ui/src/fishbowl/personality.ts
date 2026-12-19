// Creep personalities: every creep gets a character in the room view's side panel: a temperament, a passion and
// something it says, picked from its id (so the same creep always has the same character) and its body (a creep
// full of WORK parts is a worker at heart). A tombstone gets a short eulogy. All of it is made up, for fun.
//
// A bot can bring its own texts (`stillsuit.personalities.json` next to its code, docs/PERSONALITIES.md): they are
// added to these, or with `"replace": true` used instead of them.

type Part = { type: string };
type Table = Record<string, string[]>;

/** What a bot's file may hold; anything missing comes from the defaults. */
export type Texts = {
  replace?: boolean;
  temper?: Table;
  passion?: Table;
  says?: Table;
  /** The word for each role: miner, worker, hauler, fighter, healer, claimer, scout, creep. */
  jobs?: Record<string, string>;
  eulogy?: string[];
  /** Sentence templates: `{A}`/`{a}` is "A"/"An" by the next word, then {temper}, {job}, {passion}, {name}, {amount}. */
  bio?: string;
  epitaph?: string;
  carried?: string;
};

/** A stable number from a string (FNV-1a). */
export function hash(s: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}
/** One of `xs` for this hash; `salt` makes the choices of one creep independent of each other. */
const pick = <T>(xs: T[], h: number, salt: number) => xs[(Math.imul(h ^ Math.imul(salt + 1, 0x9e3779b9), 0x85ebca6b) >>> 0) % xs.length];

/** What the body says the creep is. */
export function role(body: Part[]): string {
  const c: Record<string, number> = {};
  for (const p of body) c[p.type] = (c[p.type] ?? 0) + 1;
  const n = (t: string) => c[t] ?? 0;
  if (n('claim')) return 'claimer';
  if (n('heal') > n('attack') + n('ranged_attack') && n('heal')) return 'healer';
  if (n('attack') + n('ranged_attack')) return 'fighter';
  if (n('work') && n('carry') <= 1) return 'miner';
  if (n('work')) return 'worker';
  if (n('carry')) return 'hauler';
  if (n('move') && body.length <= 2) return 'scout';
  return 'creep';
}

export const DEFAULTS: Required<Omit<Texts, 'replace'>> = {
  temper: {
    any: ['cheerful', 'grumpy', 'dreamy', 'punctual', 'chatty', 'shy', 'stubborn', 'curious', 'melodramatic', 'zen',
      'easily distracted', 'proud', 'overconfident', 'sleepy', 'suspicious', 'optimistic', 'sarcastic', 'polite',
      'nervous', 'philosophical', 'competitive', 'forgetful', 'romantic', 'pedantic', 'hopelessly loyal', 'slightly dramatic'],
    fighter: ['fearless', 'hot-headed', 'disciplined', 'surprisingly bloodthirsty', 'theatrical', 'trigger-happy', 'honourable'],
    healer: ['caring', 'anxious', 'patient', 'motherly', 'squeamish'],
    miner: ['tireless', 'quiet', 'down to earth', 'rock-solid', 'dusty'],
    worker: ['diligent', 'perfectionist', 'overworked', 'handy'],
    hauler: ['restless', 'hurried', 'organised', 'impatient', 'speed-obsessed'],
    claimer: ['ambitious', 'diplomatic', 'smug'],
    scout: ['adventurous', 'nosy', 'lonely', 'wide-eyed', 'carefree'],
  },
  passion: {
    any: ['counts ticks for fun', 'collects shiny energy', 'hums while it walks', 'secretly loves swamps',
      'names every road tile', 'writes poems about the controller', 'wants to see shard 3 one day', 'naps on containers',
      'thinks the bucket is a real bucket', 'keeps a diary of every tick', 'is afraid of tombstones', 'waves at the towers',
      'practises its speech for RCL 8', 'believes walls have feelings', 'collects other creeps’ names',
      'would like to be a power creep when it grows up', 'pretends the spawn is its mother', 'rates every road it walks on',
      'thinks pathfinding is a sport', 'is convinced it is the main character'],
    miner: ['has never left its source', 'thinks the source is a friend', 'knows every pebble of the mineral',
      'counts the ticks to regeneration', 'sings to the source when it is empty'],
    worker: ['believes in a level 8 future', 'is proud of every rampart', 'dreams of finishing all construction sites',
      'repairs roads nobody uses', 'signs its work on the walls'],
    hauler: ['knows every shortcut', 'keeps the storage tidy', 'races other haulers (and loses)',
      'never carries anything without a plan', 'has opinions about container placement'],
    fighter: ['polishes its attack parts', 'keeps a list of rivals', 'trains on walls when no one is looking',
      'tells everyone about the one time it beat an invader', 'sleeps with one eye on the exits'],
    healer: ['patches up everyone, even the walls', 'always carries spare hits', 'worries about everyone’s TOUGH parts'],
    claimer: ['talks to controllers', 'has big plans for the neighbours', 'practises its signature'],
    scout: ['has seen rooms you never heard of', 'draws maps in the sand', 'sends postcards from highways'],
  },
  says: {
    any: ['"Another tick, another energy."', '"Did someone say spawn?"', '"I was born for this."', '"Is it lunch yet?"',
      '"Just 1500 ticks to make a difference."', '"Beep."', '"I could do this with my parts tied."',
      '"Has anyone seen my memory?"', '"Who wrote this code?"', '"I am not lost, I am exploring."',
      '"ERR_NOT_IN_RANGE, story of my life."', '"Five more minutes."', '"Do I get paid for this?"',
      '"One day they will name a room after me."', '"Ticks fly when you are having fun."'],
    fighter: ['"For the empire!"', '"Come closer."', '"I miss the tower."', '"Is that all you got?"', '"Rampart, I choose you!"'],
    miner: ['"Dig, dig, dig."', '"The source provides."', '"Rock and roll."'],
    hauler: ['"Coming through!"', '"Where does this go?"', '"Express delivery!"', '"Fragile? Never heard of it."'],
    healer: ['"Hold still."', '"It is just a scratch."', '"Who needs a hug?"'],
    worker: ['"Almost done."', '"Who put this wall here?"', '"Measure twice, build once."'],
    scout: ['"Nice room you have here."', '"Just looking."', '"Wish you were here."'],
    claimer: ['"This one is ours."', '"Sign here, please."'],
  },
  jobs: { miner: 'miner', worker: 'worker', hauler: 'hauler', fighter: 'fighter', healer: 'healer', claimer: 'claimer', scout: 'scout', creep: 'creep' },
  eulogy: [
    'It did what it could.',
    'Gone, but not despawned from our hearts.',
    'It never complained, mostly because it could not.',
    'May its energy find a good container.',
    'It knew the way home. Most days.',
    'Taken too soon (or after 1500 ticks, as expected).',
    'It died as it lived: in range.',
    'Its last words were ERR_NOT_ENOUGH_ENERGY.',
    'The roads will miss its footsteps.',
    'Recycled into the great spawn in the sky.',
    'Somewhere, a container waits for it still.',
    'It finally reached the tile it was going to.',
  ],
  bio: '{A} {temper} {job} who {passion}.',
  epitaph: 'Here lies {name}, {a} {job}.',
  carried: 'It still carried {amount} on its last trip.',
};

/** The defaults with a bot's texts added (or, with `replace`, the bot's texts where it has them). */
export function merge(texts?: Texts | null): Required<Omit<Texts, 'replace'>> {
  if (!texts) return DEFAULTS;
  const strs = (v: unknown) => (Array.isArray(v) ? v.filter((s): s is string => typeof s === 'string' && s.length > 0) : []);
  const table = (base: Table, add: unknown): Table => {
    const out: Table = texts.replace ? {} : Object.fromEntries(Object.entries(base).map(([k, v]) => [k, [...v]]));
    if (add && typeof add === 'object')
      for (const [k, v] of Object.entries(add)) {
        const list = strs(v);
        if (list.length) out[k] = [...(out[k] ?? []), ...list];
      }
    // Every role needs something to fall back on: without an "any" list, the defaults' stay.
    if (!out.any?.length) out.any = base.any;
    return out;
  };
  const str = (v: unknown, d: string) => (typeof v === 'string' && v.trim() ? v : d);
  const jobs = { ...DEFAULTS.jobs };
  if (texts.jobs && typeof texts.jobs === 'object') for (const [k, v] of Object.entries(texts.jobs)) if (typeof v === 'string' && v) jobs[k] = v;
  const eulogy = strs(texts.eulogy);
  return {
    temper: table(DEFAULTS.temper, texts.temper),
    passion: table(DEFAULTS.passion, texts.passion),
    says: table(DEFAULTS.says, texts.says),
    jobs,
    eulogy: texts.replace && eulogy.length ? eulogy : [...DEFAULTS.eulogy, ...eulogy],
    bio: str(texts.bio, DEFAULTS.bio),
    epitaph: str(texts.epitaph, DEFAULTS.epitaph),
    carried: str(texts.carried, DEFAULTS.carried),
  };
}

const all = (table: Table, r: string) => [...(table[r] ?? []), ...(table.any ?? [])];

/** Fills a template; `{A}`/`{a}` become "A"/"An" (or "a"/"an") by the word that follows. */
export function fill(template: string, vars: Record<string, string>): string {
  let s = template.replace(/\{A\}/g, '\u0001').replace(/\{a\}/g, '\u0002');
  s = s.replace(/\{(\w+)\}/g, (m, k) => vars[k] ?? m);
  return s.replace(/([\u0001\u0002])(\s*)(\S?)/g, (_, art, sp, next) => {
    const an = /[aeiouAEIOU]/.test(next);
    return (art === '\u0001' ? (an ? 'An' : 'A') : an ? 'an' : 'a') + sp + next;
  });
}

/** The creep's character: "A dreamy miner who thinks the source is a friend." and a saying. */
export function bio(id: string, body: Part[], texts?: Texts | null): { line: string; says: string } {
  const t = merge(texts);
  const h = hash(id);
  const r = role(body);
  const vars = { temper: pick(all(t.temper, r), h, 0), passion: pick(all(t.passion, r), h, 1), job: t.jobs[r] ?? r };
  return { line: fill(t.bio, vars), says: pick(all(t.says, r), h, 2) };
}

/** A tombstone's last words: who lies here and, by what it carried, a line about it. */
export function eulogy(name: string, id: string, body: Part[], carried: number, texts?: Texts | null): string {
  const t = merge(texts);
  const r = role(body);
  const vars = { name, job: t.jobs[r] ?? r, amount: String(carried) };
  const parts = [fill(t.epitaph, vars)];
  if (carried > 0) parts.push(fill(t.carried, vars));
  parts.push(pick(t.eulogy, hash(id + name), 0));
  return parts.join(' ');
}
