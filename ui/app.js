const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const $ = (sel) => document.querySelector(sel);

let state = { events: [], sources: [], syncing: false };
const f = { q: '', from: '', to: '', len: 'any', source: '', country: '', tab: 'upcoming' };

// ---- language: English and Serbian (Latin) ----
const root = document.documentElement;
let lang = root.lang === 'sr' ? 'sr' : 'en';
const srPlural = new Intl.PluralRules('sr-Latn');
// Serbian has three forms: 1 / 21 akcija, 2–4 akcije, 5–20 akcija
const pl = (n, one, few, other) => ({ one, few })[srPlural.select(n)] ?? other;
const T = {
  en: {
    check: 'Check now', filters: 'Filters', place: 'Place or mountain', country: 'Country', dates: 'Dates', from: 'From', to: 'To',
    weekend: 'This weekend', next30: 'Next 30 days', length: 'Length', any: 'Any', dayHike: 'Day hike',
    n1: '1 night', n2: '2 nights', n3: '3+ nights', club: 'Club or group', clear: 'Clear filters', sources: 'Sources',
    upcoming: 'Upcoming', saved: 'Saved', language: 'Language', theme: 'Theme', light: 'Light', dark: 'Dark', black: 'AMOLED black', photo: 'Photo: Wikimedia', images: 'Search Google Images for this place', onMap: 'Show on Google Maps', website: 'Website', viaGoogle: 'Google search', orgLabel: (name) => `Website or Instagram of ${name}`,
    justNow: 'just now', ago: (s) => `${s} ago`, in: (s) => `in ${s}`,
    span: (days, n, until) => `${days} days, ${n} night${n > 1 ? 's' : ''}, until ${until}`,
    starts: (time) => `Starts ${time}`, new: 'New',
    openCal: 'Open in Google Calendar', addCal: 'Add to Google Calendar',
    unsaveLabel: 'Remove from saved', saveLabel: 'Save this hike', savedTitle: 'Saved', saveTitle: 'Save',
    emptySavedH: 'No saved hikes', emptySavedP: 'Tap the trail marker on a hike to save it. You will get a reminder the day before it starts.',
    loadingH: 'Checking the clubs', loadingP: 'Loading upcoming hikes from every club and group. The first check takes a few seconds.',
    noneH: 'No hikes loaded yet', noneP: 'Check the clubs now to load upcoming hikes.',
    noMatchH: 'No hikes match these filters', noMatchP: 'Try other dates, a longer range, or a nearby mountain.',
    hikes: (n) => `${n} hike${n > 1 ? 's' : ''}`,
    syncing: 'Checking clubs for new hikes…', updated: (a) => `Updated ${a}`, nextCheck: (a) => `Next check ${a}`, never: 'Not checked yet',
    signOut: 'Sign out', signIn: 'Sign in with Google', allClubs: 'All clubs and groups', allCountries: 'All countries',
    savedToast: 'Saved. You will get a reminder the day before it starts.', removedToast: 'Removed from saved hikes.',
    signInFirst: 'Sign in with Google first, then add the hike to your calendar.', adding: 'Adding…', added: 'Added to your Google Calendar.',
    notSetUp: 'Google sign-in is not set up in this build. Add GOOGLE_CLIENT_ID as described in the README.',
    finishInBrowser: 'Finish signing in in your browser…', signedInAs: (e) => `Signed in as ${e}.`,
    getApp: 'Get the app',
  },
  sr: {
    check: 'Proveri sada', filters: 'Filteri', place: 'Mesto ili planina', country: 'Država', dates: 'Datumi', from: 'Od', to: 'Do',
    weekend: 'Ovaj vikend', next30: 'Narednih 30 dana', length: 'Trajanje', any: 'Sve', dayHike: 'Jednodnevna',
    n1: '1 noćenje', n2: '2 noćenja', n3: '3+ noćenja', club: 'Klub ili grupa', clear: 'Poništi filtere', sources: 'Izvori',
    upcoming: 'Predstojeće', saved: 'Sačuvane', language: 'Jezik', theme: 'Tema', light: 'Svetla', dark: 'Tamna', black: 'AMOLED crna', photo: 'Foto: Wikimedia', images: 'Potraži slike ovog mesta na Google-u', onMap: 'Prikaži na Google mapama', website: 'Veb-sajt', viaGoogle: 'pretraga na Google-u', orgLabel: (name) => `Veb-sajt ili Instagram: ${name}`,
    justNow: 'upravo', ago: (s) => `pre ${s}`, in: (s) => `za ${s}`,
    span: (days, n, until) => `${days} ${pl(days, 'dan', 'dana', 'dana')}, ${n} ${pl(n, 'noćenje', 'noćenja', 'noćenja')}, do ${until}`,
    starts: (time) => `Polazak u ${time}`, new: 'Novo',
    openCal: 'Otvori u Google kalendaru', addCal: 'Dodaj u Google kalendar',
    unsaveLabel: 'Ukloni iz sačuvanih', saveLabel: 'Sačuvaj ovu akciju', savedTitle: 'Sačuvano', saveTitle: 'Sačuvaj',
    emptySavedH: 'Nema sačuvanih akcija', emptySavedP: 'Dodirnite planinarsku markaciju na akciji da je sačuvate. Dan pre polaska dobićete podsetnik.',
    loadingH: 'Proveravam klubove', loadingP: 'Učitavam predstojeće akcije svih klubova i grupa. Prva provera traje nekoliko sekundi.',
    noneH: 'Još nema učitanih akcija', noneP: 'Proverite klubove da biste učitali predstojeće akcije.',
    noMatchH: 'Nijedna akcija ne odgovara filterima', noMatchP: 'Probajte druge datume, duži period ili obližnju planinu.',
    hikes: (n) => `${n} ${pl(n, 'akcija', 'akcije', 'akcija')}`,
    syncing: 'Proveravam klubove za nove akcije…', updated: (a) => `Ažurirano ${a}`, nextCheck: (a) => `Sledeća provera ${a}`, never: 'Još nije provereno',
    signOut: 'Odjavi se', signIn: 'Prijavi se preko Google-a', allClubs: 'Svi klubovi i grupe', allCountries: 'Sve države',
    savedToast: 'Sačuvano. Dan pre polaska dobićete podsetnik.', removedToast: 'Uklonjeno iz sačuvanih akcija.',
    signInFirst: 'Prvo se prijavite preko Google-a, pa dodajte akciju u kalendar.', adding: 'Dodajem…', added: 'Dodato u vaš Google kalendar.',
    notSetUp: 'Prijava preko Google-a nije podešena u ovoj verziji. Dodajte GOOGLE_CLIENT_ID kako je opisano u README.',
    finishInBrowser: 'Završite prijavu u pregledaču…', signedInAs: (e) => `Prijavljeni ste kao ${e}.`,
    getApp: 'Preuzmi aplikaciju',
  },
};
const t = (key, ...args) => {
  const v = T[lang][key] ?? T.en[key];
  return typeof v === 'function' ? v(...args) : v;
};
// The Rust side reports errors in English; these are the ones a user can meet. Matched by prefix, the rest is kept.
const ERRORS_SR = [
  ['Instagram not configured', 'Instagram nije podešen'],
  ['Google sign-in is not configured', 'Prijava preko Google-a nije podešena'],
  ['Google sign-in was cancelled', 'Prijava preko Google-a je otkazana'],
  ['Sign-in timed out', 'Vreme za prijavu je isteklo'],
  ['Sign-in response did not match this request', 'Odgovor na prijavu ne odgovara ovom zahtevu'],
  ['Session expired — please sign in again', 'Sesija je istekla, prijavite se ponovo'],
  ['Google token request failed', 'Google nije izdao pristup'],
  ['Google Calendar refused the event', 'Google kalendar je odbio akciju'],
  ['Sign in with Google first', 'Prvo se prijavite preko Google-a'],
  ['Event not found', 'Akcija nije pronađena'],
  ['Only web links can be opened', 'Mogu da se otvore samo veb linkovi'],
  ['Could not load the hikes', 'Akcije nisu mogle da se učitaju'],
];
const trErr = (msg) => {
  msg = String(msg);
  const hit = lang === 'sr' && ERRORS_SR.find(([en]) => msg.startsWith(en));
  return hit ? hit[1] + msg.slice(hit[0].length) : msg;
};

// Everything shown comes from third-party sites: escape it all.
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const webUrl = (u) => (/^https?:\/\//i.test(u || '') ? u : '');

// Serbian Cyrillic → Latin, diacritics dropped, so "kosmaj" finds "КОСМАЈ" and "suvobor" finds "Šuvobor"
const CYR = { а: 'a', б: 'b', в: 'v', г: 'g', д: 'd', ђ: 'dj', е: 'e', ж: 'z', з: 'z', и: 'i', ј: 'j', к: 'k', л: 'l', љ: 'lj', м: 'm', н: 'n', њ: 'nj', о: 'o', п: 'p', р: 'r', с: 's', т: 't', ћ: 'c', у: 'u', ф: 'f', х: 'h', ц: 'c', ч: 'c', џ: 'dz', ш: 's' };
const norm = (s) => String(s || '').toLowerCase().replace(/[а-шђјљњћџ]/g, (c) => CYR[c] ?? c).replace(/đ/g, 'dj').normalize('NFD').replace(/[̀-ͯ]/g, '');

const day = (iso) => new Date(iso + 'T00:00:00');
const iso = (dt) => `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, '0')}-${String(dt.getDate()).padStart(2, '0')}`;
const addDays = (dt, n) => new Date(dt.getFullYear(), dt.getMonth(), dt.getDate() + n);
const nights = (e) => Math.round((day(e.end) - day(e.start)) / 864e5);
const fmt = (dt, opts) => dt.toLocaleDateString(lang === 'sr' ? 'sr-Latn' : 'en-GB', opts);
const regionNamesEn = new Intl.DisplayNames(['en'], { type: 'region' });
const regionNamesSr = new Intl.DisplayNames(['sr-Latn'], { type: 'region' });
const countryName = (code, names = lang === 'sr' ? regionNamesSr : regionNamesEn) => {
  try {
    return names.of(code);
  } catch {
    return code;
  }
};

function ago(secs) {
  const m = Math.round(Math.abs(secs) / 60);
  if (m < 1) return t('justNow');
  const s = m < 60 ? `${m} min` : `${Math.round(m / 60)} h`;
  return secs >= 0 ? t('ago', s) : t('in', s);
}

const BLAZE = '<svg viewBox="0 0 30 30" aria-hidden="true"><circle class="ring" cx="15" cy="15" r="12"/><circle class="dot" cx="15" cy="15" r="5.5"/></svg>';

function visible() {
  const q = norm(f.q).trim();
  return state.events.filter((e) => {
    if (f.tab === 'saved' && !e.fav) return false;
    if (f.source && e.source !== f.source && e.organizer !== f.source) return false;
    if (f.country && e.country !== f.country) return false;
    if (f.from && e.end < f.from) return false;
    if (f.to && e.start > f.to) return false;
    if (f.len !== 'any') {
      const n = nights(e);
      if (f.len === '3' ? n < 3 : n !== Number(f.len)) return false;
    }
    if (q && !norm(`${e.title} ${e.place} ${countryName(e.country, regionNamesEn)} ${countryName(e.country, regionNamesSr)} ${e.organizer ?? ''} ${e.source}`).includes(q)) return false;
    return true;
  });
}

function lengthLabel(e) {
  const n = nights(e);
  if (n === 0) return t('dayHike');
  return t('span', n + 1, n, fmt(day(e.end), { weekday: 'short', day: 'numeric', month: 'short' }));
}

function row(e) {
  const start = day(e.start);
  const n = nights(e);
  const img = webUrl(e.image);
  const photo = webUrl(e.photo?.src);
  const scene = photo || img; // phones hide the thumbnail, so the club's photo stands in there
  const credit = photo && webUrl(e.photo.page);
  const where = [e.place, e.country !== 'RS' && countryName(e.country)].filter(Boolean).join(', ');
  const meta = [
    where && `<button type="button" class="pin" data-map title="${t('onMap')}">${esc(where)}</button>`,
    orgName(e)
      ? `<button type="button" class="pin" data-org aria-haspopup="menu" aria-label="${esc(t('orgLabel', orgName(e)))}">${esc(e.organizer || e.source)}</button>`
      : `<span>${esc(e.organizer || e.source)}</span>`,
    e.time && `<span>${esc(t('starts', e.time))}</span>`,
    `<span class="len">${esc(lengthLabel(e))}</span>`,
    e.price && `<span>${esc(e.price)}</span>`,
    e.new && `<span class="new">${t('new')}</span>`,
  ].filter(Boolean).join('');
  const cal = e.calendar
    ? `<button class="btn quiet" type="button" data-open="${esc(webUrl(e.calendar))}">${t('openCal')}</button>`
    : `<button class="btn quiet" type="button" data-cal>${t('addCal')}</button>`;
  return `<article class="hike" data-id="${esc(e.id)}">
    <div class="stamp" title="${esc(fmt(start, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }))}">
      <span class="day">${start.getDate()}</span><span class="wd">${esc(fmt(start, { weekday: 'short' }))}</span>
      <span class="span" aria-hidden="true">${'<i></i>'.repeat(Math.min(n + 1, 8))}</span>
    </div>
    ${img ? `<img class="thumb" src="${esc(img)}" alt="" title="${t('images')}" loading="lazy" referrerpolicy="no-referrer">` : `<div class="thumb" title="${t('images')}"></div>`}
    ${scene ? `<img class="scene${photo ? '' : ' own'}" src="${esc(scene)}" alt="" loading="lazy" referrerpolicy="no-referrer">` : ''}
    ${credit ? `<a class="credit" href="#" data-open="${esc(credit)}">${t('photo')}</a>` : ''}
    <div class="body">
      <h3><a href="#" data-open="${esc(webUrl(e.url))}">${esc(e.title)}</a></h3>
      <p class="meta">${meta}</p>
      <div class="actions">${cal}</div>
    </div>
    <button class="save" type="button" data-save aria-pressed="${e.fav}" aria-label="${t(e.fav ? 'unsaveLabel' : 'saveLabel')}" title="${t(e.fav ? 'savedTitle' : 'saveTitle')}">${BLAZE}</button>
  </article>`;
}

function empty() {
  if (f.tab === 'saved' && !state.events.some((e) => e.fav)) {
    return `<div class="empty"><h2>${t('emptySavedH')}</h2><p>${t('emptySavedP')}</p></div>`;
  }
  if (!state.events.length) {
    return state.syncing
      ? `<div class="empty"><h2>${t('loadingH')}</h2><p>${t('loadingP')}</p></div>`
      : `<div class="empty"><h2>${t('noneH')}</h2><p>${t('noneP')}</p><button class="btn" type="button" data-sync>${t('check')}</button></div>`;
  }
  return `<div class="empty"><h2>${t('noMatchH')}</h2><p>${t('noMatchP')}</p><button class="btn" type="button" data-clear>${t('clear')}</button></div>`;
}

function renderList() {
  const evs = visible();
  if (!evs.length) {
    $('#list').innerHTML = empty();
    return;
  }
  const counts = {};
  for (const e of evs) counts[e.start.slice(0, 7)] = (counts[e.start.slice(0, 7)] || 0) + 1;
  let html = '';
  let month = '';
  for (const e of evs) {
    const key = e.start.slice(0, 7);
    if (key !== month) {
      month = key;
      const n = counts[key];
      const title = fmt(day(e.start), { month: 'long', year: 'numeric' }).replace(/\.$/, ''); // sr: "decembar 2026."
      html += `<h2 class="month">${esc(title[0].toUpperCase() + title.slice(1))}<small>${t('hikes', n)}</small></h2>`;
    }
    html += row(e);
  }
  $('#list').innerHTML = html;
}

function renderChrome() {
  const now = Date.now() / 1000;
  $('#sync-status').innerHTML = state.syncing
    ? t('syncing')
    : state.last_sync
      ? `${esc(t('updated', ago(now - state.last_sync)))}<br>${esc(t('nextCheck', ago(now - state.next_sync)))}`
      : t('never');
  $('#sync-btn').disabled = state.syncing;

  const u = state.user;
  const pic = webUrl(u?.picture);
  $('#account').innerHTML = u
    ? `${pic ? `<img src="${esc(pic)}" alt="" referrerpolicy="no-referrer">` : ''}<span class="who">${esc(u.name)}<small>${esc(u.email)}</small></span><button class="btn ghost" type="button" id="signout">${t('signOut')}</button>`
    : state.google_ready
      ? `<button class="btn light" type="button" id="signin">${t('signIn')}</button>`
      : state.web
        ? `<a class="btn light" href="download.html">${t('getApp')}</a>`
        : '';

  const saved = state.events.filter((e) => e.fav).length;
  $('#saved-count').textContent = saved ? `(${saved})` : '';

  const names = [...new Set(state.events.map((e) => e.organizer || e.source))].sort((a, b) => a.localeCompare(b));
  $('#source').innerHTML = `<option value="">${t('allClubs')}</option>` + names.map((n) => `<option${n === f.source ? ' selected' : ''}>${esc(n)}</option>`).join('');

  const byCountry = {};
  for (const e of state.events) byCountry[e.country] = (byCountry[e.country] || 0) + 1;
  $('#country').innerHTML = `<option value="">${t('allCountries')}</option>` + Object.entries(byCountry)
    .sort((a, b) => b[1] - a[1] || countryName(a[0]).localeCompare(countryName(b[0])))
    .map(([c, n]) => `<option value="${esc(c)}"${c === f.country ? ' selected' : ''}>${esc(countryName(c))} (${n})</option>`)
    .join('');
  const places = [...new Set(state.events.map((e) => e.place).filter(Boolean))].sort((a, b) => a.localeCompare(b));
  $('#places').innerHTML = places.map((p) => `<option value="${esc(p)}">`).join('');

  const bySource = {};
  for (const s of state.sources || []) {
    const t = (bySource[s.name] ||= { count: 0, errors: [] });
    t.count += s.count;
    if (s.error) t.errors.push(s.error);
  }
  $('#source-list').innerHTML = Object.entries(bySource)
    .map(([name, s]) => `<li><span>${esc(name)}${s.errors.length && !s.count ? `<br><span class="err">${esc(trErr(s.errors[0]))}</span>` : ''}</span><span>${s.count}</span></li>`)
    .join('');
}

function render() {
  renderChrome();
  renderList();
}

let toastTimer;
function toast(html, ms = 4200) {
  const t = $('#toast');
  t.innerHTML = html;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), ms);
}
const fail = (err) => toast(esc(trErr(err)));

async function toggleSave(btn, e) {
  e.fav = !e.fav;
  render();
  const again = document.querySelector(`.hike[data-id="${CSS.escape(e.id)}"] .save`);
  if (e.fav && again) again.classList.add('stamped');
  try {
    await invoke('toggle_favorite', { id: e.id });
    toast(t(e.fav ? 'savedToast' : 'removedToast'));
  } catch (err) {
    e.fav = !e.fav;
    render();
    fail(err);
  }
}

// Without Google sign-in (the website, or a build without a Google key) Google Calendar opens
// with the hike filled in, and the user saves it there.
const calendarLink = (e) =>
  'https://calendar.google.com/calendar/render?' +
  new URLSearchParams({
    action: 'TEMPLATE',
    text: e.title,
    dates: `${e.start}/${iso(addDays(day(e.end), 1))}`.replaceAll('-', ''), // all-day; the end date is exclusive
    location: [e.place, countryName(e.country)].filter(Boolean).join(', '),
    details: [e.organizer || e.source, webUrl(e.url)].filter(Boolean).join('\n'),
  });

async function addToCalendar(btn, e) {
  if (!state.google_ready) return invoke('open_url', { url: calendarLink(e) }).catch(fail);
  if (!state.user) {
    toast(t('signInFirst'));
    return signIn();
  }
  btn.disabled = true;
  btn.textContent = t('adding');
  try {
    e.calendar = await invoke('add_to_calendar', { id: e.id });
    render();
    toast(t('added'));
  } catch (err) {
    btn.disabled = false;
    btn.textContent = t('addCal');
    fail(err);
  }
}

async function signIn() {
  if (!state.google_ready) return toast(t('notSetUp'), 7000);
  const btn = $('#signin');
  if (btn) {
    btn.disabled = true;
    btn.textContent = t('finishInBrowser');
  }
  try {
    state = await invoke('google_sign_in');
    render();
    toast(esc(t('signedInAs', state.user?.email)));
  } catch (err) {
    render();
    fail(err);
  }
}

function setRange(from, to) {
  f.from = from;
  f.to = to;
  $('#from').value = from;
  $('#to').value = to;
  render();
}

function clearFilters() {
  Object.assign(f, { q: '', from: '', to: '', len: 'any', source: '', country: '' });
  $('#q').value = $('#from').value = $('#to').value = '';
  document.querySelectorAll('#length .chip').forEach((c) => c.setAttribute('aria-pressed', String(c.dataset.len === 'any')));
  render();
}

function applyLang() {
  root.lang = lang;
  document.querySelectorAll('[data-i18n]').forEach((el) => (el.textContent = t(el.dataset.i18n)));
  document.querySelectorAll('[data-i18n-aria]').forEach((el) => {
    el.setAttribute('aria-label', t(el.dataset.i18nAria));
    if (el.title) el.title = t(el.dataset.i18nAria);
  });
  document.querySelectorAll('[data-lang]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.lang === lang)));
  invoke('set_language', { lang }).catch(() => {}); // reminders and the Google sign-in page use it
}

function setTheme(theme, remember) {
  root.dataset.theme = theme;
  document.querySelectorAll('[data-theme-pick]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.themePick === theme)));
  if (!remember) return;
  localStorage.setItem('theme', theme);
  // the native title bar follows on Windows; Android has none, so the call just fails there
  Promise.resolve().then(() => window.__TAURI__.window.getCurrentWindow().setTheme(theme === 'light' ? 'light' : 'dark')).catch(() => {});
}

// The club behind a hike. najave-akcija lists many clubs; elsewhere the source is the club, and its organizer
// field may name a guide instead. A hike with only a guide (a person) gets no link.
const orgName = (e) => e.org_site && (e.id.startsWith('najave:') ? e.organizer : e.source);
const KNOWN_INSTAGRAM = { hikingtourserbia: 'hikingtourserbia', srbijazamlade: 'srbijazamlade_', sumprirode: 'sumprirode_' };
const google = (q) => `https://www.google.com/search?q=${encodeURIComponent(q)}`;

function orgLinks(e) {
  const name = orgName(e);
  const site = webUrl(e.org_site);
  const onInstagram = /^https:\/\/(www\.)?instagram\.com\//i.test(site);
  const handle = KNOWN_INSTAGRAM[norm(name).replace(/[^a-z0-9]/g, '')];
  return {
    name,
    web: onInstagram ? google(name) : site,
    ig: onInstagram ? site : handle ? `https://www.instagram.com/${handle}/` : google(`${name} site:instagram.com`),
  };
}

function closeMenu() {
  const m = $('#org-menu');
  if (m.hidden) return;
  m.hidden = true;
  m.opener?.focus();
}

function openOrgMenu(btn, e) {
  const { name, web, ig } = orgLinks(e);
  const m = $('#org-menu');
  const item = (label, url) =>
    `<button type="button" role="menuitem" data-go="${esc(url)}">${esc(label)}${url.startsWith('https://www.google.com/') ? `<small>${t('viaGoogle')}</small>` : ''}</button>`;
  m.innerHTML = `<p>${esc(name)}</p>${item(t('website'), web)}${item('Instagram', ig)}`;
  m.opener = btn;
  m.hidden = false;
  const r = btn.getBoundingClientRect();
  m.style.left = `${Math.max(8, Math.min(r.left, innerWidth - m.offsetWidth - 8))}px`;
  m.style.top = `${r.bottom + m.offsetHeight + 6 < innerHeight ? r.bottom + 6 : r.top - m.offsetHeight - 6}px`;
  m.querySelector('[role=menuitem]').focus();
}

// A click on the thumbnail, or on the visible part of the background photo, searches Google Images for the place.
function searchImages(ev) {
  const row = ev.target.closest('.hike');
  const e = row && state.events.find((x) => x.id === row.dataset.id);
  if (!e) return;
  const scene = row.querySelector('.scene');
  const r = scene && getComputedStyle(scene).display !== 'none' && scene.getBoundingClientRect();
  const onScene = r && ev.clientX > r.left + r.width * 0.4 && ev.clientY >= r.top && ev.clientY <= r.bottom;
  if (!ev.target.closest('.thumb') && !onScene) return;
  const where = e.query || e.place || e.title;
  const country = e.country && e.country !== 'RS' ? countryName(e.country, regionNamesSr) : '';
  const q = norm(where).includes(norm(country)) ? where : `${where} ${country}`;
  invoke('open_url', { url: `https://www.google.com/search?tbm=isch&q=${encodeURIComponent(q)}` }).catch(fail);
}

function wire() {
  $('.lang').addEventListener('click', (ev) => {
    const l = ev.target.closest('[data-lang]')?.dataset.lang;
    if (!l || l === lang) return;
    lang = l;
    localStorage.setItem('lang', l);
    applyLang();
    render();
  });
  $('.themes').addEventListener('click', (ev) => {
    const theme = ev.target.closest('[data-theme-pick]')?.dataset.themePick;
    if (theme) setTheme(theme, true);
  });
  // until the user picks a theme, follow the system
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (m) => localStorage.getItem('theme') || setTheme(m.matches ? 'dark' : 'light', false));
  $('#q').addEventListener('input', (ev) => { f.q = ev.target.value; renderList(); });
  $('#from').addEventListener('change', (ev) => { f.from = ev.target.value; renderList(); });
  $('#to').addEventListener('change', (ev) => { f.to = ev.target.value; renderList(); });
  $('#source').addEventListener('change', (ev) => { f.source = ev.target.value; renderList(); });
  $('#country').addEventListener('change', (ev) => { f.country = ev.target.value; renderList(); });
  $('#clear').addEventListener('click', clearFilters);
  $('#length').addEventListener('click', (ev) => {
    const chip = ev.target.closest('.chip');
    if (!chip) return;
    f.len = chip.dataset.len;
    document.querySelectorAll('#length .chip').forEach((c) => c.setAttribute('aria-pressed', String(c === chip)));
    renderList();
  });
  $('#quick-dates').addEventListener('click', (ev) => {
    const range = ev.target.closest('.chip')?.dataset.range;
    const today = new Date();
    if (range === 'weekend') {
      const dow = today.getDay();
      const sat = dow === 0 ? addDays(today, -1) : addDays(today, 6 - dow);
      setRange(iso(dow === 0 || dow === 6 ? today : sat), iso(addDays(sat, 1)));
    } else if (range === 'next30') {
      setRange(iso(today), iso(addDays(today, 30)));
    }
  });
  for (const tab of ['upcoming', 'saved']) {
    $(`#tab-${tab}`).addEventListener('click', () => {
      f.tab = tab;
      $('#tab-upcoming').setAttribute('aria-selected', String(tab === 'upcoming'));
      $('#tab-saved').setAttribute('aria-selected', String(tab === 'saved'));
      renderList();
    });
  }
  const sync = () => invoke('sync_now').catch(fail);
  $('#sync-btn').addEventListener('click', sync);
  $('#account').addEventListener('click', async (ev) => {
    if (ev.target.id === 'signin') signIn();
    if (ev.target.id === 'signout') {
      state = await invoke('google_sign_out').catch((err) => (fail(err), state));
      render();
    }
  });
  $('#list').addEventListener('click', (ev) => {
    const target = ev.target.closest('[data-save],[data-cal],[data-open],[data-sync],[data-clear],[data-map],[data-org]');
    if (!target) return searchImages(ev);
    ev.preventDefault();
    if (target.dataset.sync !== undefined) return sync();
    if (target.dataset.clear !== undefined) return clearFilters();
    if (target.dataset.open !== undefined) return target.dataset.open && invoke('open_url', { url: target.dataset.open }).catch(fail);
    if (target.dataset.map !== undefined) {
      return invoke('open_url', { url: `https://www.google.com/maps/search/?api=1&query=${encodeURIComponent(target.textContent)}` }).catch(fail);
    }
    const id = target.closest('.hike')?.dataset.id;
    const e = state.events.find((x) => x.id === id);
    if (!e) return;
    if (target.dataset.org !== undefined) return openOrgMenu(target, e);
    if (target.dataset.save !== undefined) toggleSave(target, e);
    else addToCalendar(target, e);
  });
  $('#org-menu').addEventListener('click', (ev) => {
    const url = ev.target.closest('[data-go]')?.dataset.go;
    if (!url) return;
    closeMenu();
    invoke('open_url', { url }).catch(fail);
  });
  document.addEventListener('click', (ev) => !ev.target.closest('#org-menu,[data-org]') && closeMenu());
  document.addEventListener('keydown', (ev) => ev.key === 'Escape' && closeMenu());
  addEventListener('scroll', closeMenu, { passive: true });
  addEventListener('resize', closeMenu);
  // collapse filters by default on phones
  if (matchMedia('(max-width: 760px)').matches) $('#filters').open = false;
}

async function start() {
  wire();
  applyLang();
  setTheme(root.dataset.theme, !!localStorage.getItem('theme'));
  await window.__TAURI__.event.listen('state-changed', (ev) => {
    state = ev.payload;
    render();
  });
  state = await invoke('get_state');
  render();
  setInterval(renderChrome, 60_000);
}

start().catch((err) => fail(err));
