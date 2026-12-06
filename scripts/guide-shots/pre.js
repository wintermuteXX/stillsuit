(() => {
  for (const el of document.querySelectorAll('body *')) if (el.children.length === 0 && /^Demo data \(\?mock\)/.test(el.textContent)) el.remove();
  const later = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Later'); if (later) later.click();
  const sel = document.querySelector('select'); if (sel && window.__PROFILE) { sel.value = window.__PROFILE; sel.dispatchEvent(new Event('change', { bubbles: true })); }
  return true;
})()
