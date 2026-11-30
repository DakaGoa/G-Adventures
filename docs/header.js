// Copy of ui/header.js (GitHub Pages serves only the docs folder); keep the two in step.
// The header comes alive: the name rises, pine trees and leaves jump out of the trail marker
// (the trees land as a treeline along the bottom), and leaves keep drifting down across the header.
// Clicking the logo plays the jump again. Nothing moves when the system asks for reduced motion.
(() => {
  const top = document.querySelector('.top');
  const canopy = top.querySelector('.canopy');
  const brand = top.querySelector('.brand');
  const mark = top.querySelector('.mark');
  const h1 = brand.querySelector('h1');

  // each letter in its own span so they can rise one after another
  h1.setAttribute('aria-label', h1.textContent);
  h1.innerHTML = [...h1.textContent].map((c, i) => `<span class="ch" style="--i:${i}" aria-hidden="true">${c}</span>`).join('');

  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;

  const LEAVES = ['#8fb46f', '#6f9a4f', '#a9c47f', '#c9a23f', '#b5562b'];
  const rnd = (a, b) => a + Math.random() * (b - a);
  const pick = (list) => list[Math.floor(Math.random() * list.length)];
  const sprite = (id) => `<svg viewBox="0 0 20 ${id === 'pine' ? 28 : 20}" aria-hidden="true"><use href="#${id}"/></svg>`;
  const leafShape = () => (Math.random() < 0.65 ? 'leaf' : 'leaf2');

  // how far a leaf falls: the header's height, which changes when it wraps on phones
  new ResizeObserver(() => top.style.setProperty('--fall', `${top.offsetHeight + 48}px`)).observe(top);
  // leaves only fall while the header can be seen
  new IntersectionObserver(([e]) => top.classList.toggle('still', !e.isIntersecting)).observe(top);

  function rain() {
    const n = Math.max(6, Math.round(top.offsetWidth / 85));
    for (let i = 0; i < n; i++) {
      const d = rnd(8, 15);
      const leaf = document.createElement('i');
      leaf.className = 'leaf fall';
      // a negative delay puts each leaf mid-fall already, instead of all starting at the top
      leaf.style.cssText = `--x:${rnd(0, 100)}%;--s:${rnd(10, 17)}px;--d:${d}s;--delay:${-rnd(0, d)}s;--o:${rnd(0.45, 0.85)};color:${pick(LEAVES)}`;
      leaf.innerHTML = sprite(leafShape());
      canopy.append(leaf);
    }
  }

  function burst() {
    canopy.querySelectorAll('.tree, .pop').forEach((el) => el.remove());
    const box = top.getBoundingClientRect();
    const m = mark.getBoundingClientRect();
    const x0 = m.left - box.left + m.width / 2;
    const y0 = m.top - box.top + m.height / 2;

    // pines land along the bottom edge, from the marker to about two thirds across
    const end = Math.max(x0 + 160, box.width * 0.66);
    let x = x0 + rnd(10, 30);
    for (let i = 0; x < end; i++) {
      const h = rnd(18, 36);
      const w = (h * 20) / 28;
      const tree = document.createElement('i');
      tree.className = 'tree';
      tree.style.cssText = `left:${((x - w / 2) / box.width) * 100}%;width:${w}px`;
      tree.innerHTML = sprite('pine');
      canopy.append(tree);
      const sx = x0 - x;
      const sy = y0 - (box.height - h / 2);
      tree.animate(
        [
          { transform: `translate(${sx}px, ${sy}px) scale(.1)`, opacity: 0, easing: 'cubic-bezier(.2, .7, .4, 1)' },
          { transform: `translate(${sx / 2}px, ${sy / 2 - rnd(40, 75)}px) scale(.8) rotate(${rnd(-30, 30)}deg)`, opacity: 1, offset: 0.5, easing: 'cubic-bezier(.6, 0, .9, .5)' },
          { transform: 'translate(0, 0) scale(1.2, .7)', offset: 0.86, easing: 'ease-out' },
          { transform: 'none' },
        ],
        { duration: rnd(850, 1150), delay: 420 + i * 85, fill: 'backwards' },
      );
      x += rnd(w * 0.7, w * 1.9);
    }

    // leaves pop out, flutter up and tumble out of the header
    for (let i = 0; i < 9; i++) {
      const s = rnd(11, 17);
      const leaf = document.createElement('i');
      leaf.className = 'leaf pop';
      leaf.style.cssText = `left:${x0 - s / 2}px;top:${y0 - s / 2}px;--s:${s}px;color:${pick(LEAVES)}`;
      leaf.innerHTML = sprite(leafShape());
      canopy.append(leaf);
      const dx = rnd(-40, Math.min(320, box.width - x0));
      const up = rnd(25, 70);
      leaf.animate(
        [
          { transform: 'translate(0, 0) scale(.2)', opacity: 0, easing: 'cubic-bezier(.2, .8, .4, 1)' },
          { transform: `translate(${dx * 0.35}px, ${-up}px) scale(1) rotate(${rnd(-120, 120)}deg)`, opacity: 1, offset: 0.3, easing: 'cubic-bezier(.5, 0, .9, .6)' },
          { transform: `translate(${dx}px, ${box.height - y0 + 30}px) scale(.85) rotate(${rnd(200, 560)}deg)`, opacity: 0 },
        ],
        { duration: rnd(1700, 2600), delay: 260 + i * 70, fill: 'backwards' },
      ).onfinish = () => leaf.remove();
    }
  }

  brand.addEventListener('click', () => {
    // restart the letters and the marker from the beginning
    brand.classList.remove('intro');
    void brand.offsetWidth;
    brand.classList.add('intro');
    burst();
  });

  rain();
  burst();
})();
