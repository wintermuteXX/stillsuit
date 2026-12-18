(() => {
  // The demo note and the update notice stay out of the pictures.
  for (const el of document.querySelectorAll('body *')) if (el.children.length === 0 && /^Demo data \(\?mock\)/.test(el.textContent)) el.remove();
  const later = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Later'); if (later) later.click();
  // The profile: through the sidebar's profile card and its list.
  if (window.__PROFILE) {
    const card = document.querySelector('.switcher .card');
    if (card && card.querySelector('b')?.textContent !== window.__PROFILE) {
      card.click();
      setTimeout(() => [...document.querySelectorAll('.switcher .item')].find(i => i.querySelector('.name')?.textContent === window.__PROFILE)?.click(), 300);
    }
  }
  return true;
})()
