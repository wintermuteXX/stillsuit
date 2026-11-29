// Code for a scenario target player: its towers shoot the closest hostile creep, nothing else runs.
module.exports.loop = function () {
  for (const name in Game.structures) {
    const s = Game.structures[name];
    if (s.structureType !== 'tower') continue;
    const target = s.pos.findClosestByRange(FIND_HOSTILE_CREEPS);
    if (target) s.attack(target);
  }
};
