// The README's room view: the Control tab with the demo room's factory (tile 27,25) selected, by a click on its
// tile as a person would (the whole room shows, no zoom: the canvas spans the room's 50 tiles).
(() => {
  const stage = document.querySelector('[data-rv="stage"]');
  const canvas = stage && stage.querySelector('canvas');
  if (!canvas) return false;
  const r = canvas.getBoundingClientRect();
  const at = { clientX: r.left + (27.5 / 50) * r.width, clientY: r.top + (25.5 / 50) * r.height, bubbles: true };
  stage.dispatchEvent(new MouseEvent('click', at));
  return true;
})()
