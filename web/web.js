// The website runs the app's own screen (ui/app.js), which talks to the Rust core through window.__TAURI__.
// In a browser there is no Rust core, so this stands in for it:
// - the hikes come from data.json, which a GitHub Action rebuilds every 8 hours with the app's Rust code;
// - saved hikes, reminders and "New" are kept in this browser (localStorage).
// Must load before prefs.js and app.js.
(() => {
  const read = (key, fallback) => {
    try {
      return JSON.parse(localStorage.getItem(key)) ?? fallback;
    } catch {
      return fallback;
    }
  };
  const write = (key, value) => localStorage.setItem(key, JSON.stringify(value));
  const isoDay = (offset = 0) => {
    const d = new Date();
    d.setDate(d.getDate() + offset);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  };

  let data = { events: [], sources: [], last_sync: null };
  let loading = null;
  const listeners = [];

  function view() {
    const favs = read('favorites', {});
    const fresh = new Set(read('seen', {}).new || []);
    const today = isoDay();
    const listed = new Set(data.events.map((e) => e.id));
    // saved hikes stay even after their club takes the announcement down, until they are over
    const events = [...data.events, ...Object.values(favs).filter((e) => !listed.has(e.id))]
      .filter((e) => e.end >= today)
      .map((e) => ({ ...e, fav: e.id in favs, new: fresh.has(e.id), calendar: null }))
      .sort((a, b) => (a.start === b.start ? (a.title < b.title ? -1 : 1) : a.start < b.start ? -1 : 1));
    const now = Date.now() / 1000;
    return {
      events,
      last_sync: data.last_sync,
      // shortcut: the scheduled build can start late; the next check is shown as at least 5 minutes away
      next_sync: data.next_sync && Math.max(data.next_sync, now + 300),
      syncing: !!loading,
      sources: data.sources,
      user: null,
      google_ready: false,
      web: true,
    };
  }

  const emit = () => listeners.forEach((cb) => cb({ payload: view() }));

  // "New" works like the app's: hikes that were not in the list this browser saw before the latest update
  function markNew() {
    const ids = data.events.map((e) => e.id);
    const seen = read('seen', null);
    if (!seen) write('seen', { at: data.last_sync, ids, new: [] });
    else if (seen.at !== data.last_sync) {
      const before = new Set(seen.ids);
      write('seen', { at: data.last_sync, ids, new: ids.filter((id) => !before.has(id)) });
    }
  }

  function load() {
    if (loading) return loading;
    loading = (async () => {
      try {
        const res = await fetch('data.json', { cache: 'no-cache' });
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        data = await res.json();
        markNew();
        // saved copies follow the latest details from the club
        const favs = read('favorites', {});
        for (const e of data.events) if (favs[e.id]) favs[e.id] = e;
        write('favorites', favs);
        remind();
      } catch (err) {
        throw `Could not load the hikes (${err.message || err})`;
      } finally {
        loading = null;
        emit();
      }
    })();
    emit(); // shows "Checking…" while it loads
    return loading;
  }

  // Like the Windows app: a notification for each saved hike that starts today or tomorrow, while the page is open.
  function remind() {
    if (!('Notification' in window) || Notification.permission !== 'granted') return;
    const done = new Set(read('notified', []));
    const sr = localStorage.getItem('lang') === 'sr' || document.documentElement.lang === 'sr';
    for (const e of Object.values(read('favorites', {}))) {
      const today = e.start === isoDay();
      if (done.has(e.id) || !(today || e.start === isoDay(1))) continue;
      const when = sr ? (today ? 'Danas' : 'Sutra') : today ? 'Today' : 'Tomorrow';
      try {
        new Notification(`${when}: ${e.title}`, { body: [e.time, e.place, e.source].filter(Boolean).join(' · ') });
        done.add(e.id);
      } catch {
        // Android browsers show notifications only through a service worker; the app on the phone does that instead
      }
    }
    write('notified', [...done]);
  }

  const commands = {
    get_state() {
      if (!data.last_sync && !loading) load().catch(() => {});
      return view();
    },
    sync_now: () => load(),
    toggle_favorite({ id }) {
      const favs = read('favorites', {});
      const saved = !(id in favs);
      if (saved) {
        const e = data.events.find((x) => x.id === id);
        if (!e) throw 'Event not found';
        favs[id] = e;
        if ('Notification' in window && Notification.permission === 'default') Notification.requestPermission().then(remind);
      } else delete favs[id];
      write('favorites', favs);
      write('notified', read('notified', []).filter((x) => x !== id));
      remind();
      return saved;
    },
    set_language() {},
    open_url({ url }) {
      if (!/^https?:\/\//i.test(url)) throw 'Only web links can be opened';
      window.open(url, '_blank', 'noopener');
    },
    google_sign_in() {
      throw 'Google sign-in is not configured';
    },
    google_sign_out: () => view(),
    add_to_calendar() {
      throw 'Google sign-in is not configured';
    },
  };

  window.__TAURI__ = {
    core: {
      // runs the command at once, so a link opens inside the click that asked for it
      async invoke(cmd, args) {
        if (!commands[cmd]) throw `Unknown command ${cmd}`;
        return commands[cmd](args || {});
      },
    },
    event: {
      async listen(name, cb) {
        if (name === 'state-changed') listeners.push(cb);
        return () => {};
      },
    },
    window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
  };
  setInterval(remind, 15 * 60 * 1000);
})();
