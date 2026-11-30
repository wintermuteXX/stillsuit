// Dev only: a demo room for `?mock` (checking the drawing in a plain browser).
export function demoTerrain(): string {
  let terrain = '';
  for (let i = 0; i < 2500; i++) {
    const x = i % 50;
    const y = (i / 50) | 0;
    terrain += x === 0 || y === 0 || x === 49 || y === 49 ? (x % 10 === 5 || y % 10 === 5 ? '0' : '1') : x > 30 && y > 30 && x < 38 ? '2' : '0';
  }
  return terrain;
}

export const demoStatus = {
  profile: 'local', kind: 'local', url: null, current: 'W1N4', locked: false, autopilot: true, preset: 'balanced',
  own_rooms: ['W1N4'], bookmarks: ['W7N7'], declared: [], player: null, ranking: [{ room: 'W7N7', score: 46.5, reasons: ['combat (2 players)', '20 creeps'] }],
};
