// The world map reads owners in blocks of 20 × 20 rooms, counted from the centre: block 0 is E0–E19, block -1 W0–W19.
export const BLOCK = 20;

/** Rooms on each side of the centre: the official worlds lie around it, private ones anywhere, also all on one side. */
export const reachOf = (rooms: number, mmo: boolean) => (mmo ? rooms / 2 : rooms);

/** Whether block `b` has rooms of a world that reaches `reach` rooms from the centre, along one axis. */
export function blockInWorld(b: number, reach: number): boolean {
  const x = b * BLOCK;
  // Its room closest to the centre.
  const near = b >= 0 ? x : x + BLOCK - 1;
  return near >= -reach && near < reach;
}
