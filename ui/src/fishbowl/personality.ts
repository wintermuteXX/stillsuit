// Creep personalities: every creep gets a character in the room view's side panel: a temperament, a passion and
// something it says, picked from its id (so the same creep always has the same character) and its body (a creep
// full of WORK parts is a worker at heart). A tombstone gets a short eulogy. All of it is made up, for fun.

type Part = { type: string };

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

const TEMPER: Record<string, string[]> = {
  any: ['cheerful', 'grumpy', 'dreamy', 'punctual', 'chatty', 'shy', 'stubborn', 'curious', 'melodramatic', 'zen', 'easily distracted', 'proud'],
  fighter: ['fearless', 'hot-headed', 'disciplined', 'bloodthirsty (for a creep)'],
  healer: ['caring', 'anxious', 'patient'],
  miner: ['tireless', 'quiet', 'down to earth'],
  hauler: ['restless', 'hurried', 'organised'],
  scout: ['adventurous', 'nosy', 'lonely'],
};
const PASSION: Record<string, string[]> = {
  any: ['counts ticks for fun', 'collects shiny energy', 'hums while it walks', 'secretly loves swamps', 'names every road tile', 'writes poems about the controller', 'wants to see shard 3 one day', 'naps on containers'],
  miner: ['has never left its source', 'thinks the source is a friend', 'knows every pebble of the mineral'],
  worker: ['believes in a level 8 future', 'is proud of every rampart', 'dreams of finishing all construction sites'],
  hauler: ['knows every shortcut', 'keeps the storage tidy', 'races other haulers (and loses)'],
  fighter: ['polishes its attack parts', 'keeps a list of rivals', 'trains on walls when no one is looking'],
  healer: ['patches up everyone, even the walls', 'always carries spare hits'],
  claimer: ['talks to controllers', 'has big plans for the neighbours'],
  scout: ['has seen rooms you never heard of', 'draws maps in the sand'],
};
const SAYS: Record<string, string[]> = {
  any: ['"Another tick, another energy."', '"Did someone say spawn?"', '"I was born for this."', '"Is it lunch yet?"', '"Just 1500 ticks to make a difference."', '"Beep."'],
  fighter: ['"For the empire!"', '"Come closer."', '"I miss the tower."'],
  miner: ['"Dig, dig, dig."', '"The source provides."'],
  hauler: ['"Coming through!"', '"Where does this go?"'],
  healer: ['"Hold still."', '"It is just a scratch."'],
  worker: ['"Almost done."', '"Who put this wall here?"'],
  scout: ['"Nice room you have here."', '"Just looking."'],
  claimer: ['"This one is ours."'],
};
const all = (table: Record<string, string[]>, r: string) => [...(table[r] ?? []), ...table.any];

/** The creep's character: "A dreamy miner who thinks the source is a friend." and a saying. */
export function bio(id: string, body: Part[]): { line: string; says: string } {
  const h = hash(id);
  const r = role(body);
  const temper = pick(all(TEMPER, r), h, 0);
  const passion = pick(all(PASSION, r), h, 1);
  const a = /^[aeiou]/.test(temper) ? 'An' : 'A';
  return { line: `${a} ${temper} ${r} who ${passion}.`, says: pick(all(SAYS, r), h, 2) };
}

/** A tombstone's last words: who lies here and, by what it carried and how long it lived, a line about it. */
export function eulogy(name: string, id: string, body: Part[], carried: number): string {
  const r = role(body);
  const h = hash(id + name);
  const rest = pick(
    [
      'It did what it could.',
      'Gone, but not despawned from our hearts.',
      'It never complained, mostly because it could not.',
      'May its energy find a good container.',
      'It knew the way home. Most days.',
      'Taken too soon (or after 1500 ticks, as expected).',
    ],
    h,
    0,
  );
  const job = { claimer: 'claimer', healer: 'healer', fighter: 'warrior', miner: 'miner', worker: 'worker', hauler: 'hauler', scout: 'explorer', creep: 'creep' }[r];
  const load = carried > 0 ? ` It still carried ${carried} on its last trip.` : '';
  return `Here lies ${name}, ${/^[aeiou]/.test(job!) ? 'an' : 'a'} ${job}.${load} ${rest}`;
}
