mod dates;
mod google;
mod photos;
mod sources;

use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};
use sources::{Event, SourceStatus};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

const SYNC_EVERY: i64 = 8 * 3600;

/// Everything the app remembers, saved as one JSON file in the app data folder.
#[derive(Serialize, Deserialize, Default)]
struct Data {
    events: Vec<Event>,
    /// ids that appeared in the latest sync and not in the one before
    new_ids: BTreeSet<String>,
    /// a copy of each saved event, so it stays even if its source drops it
    favorites: BTreeMap<String, Event>,
    /// event id → Google Calendar link, so an event is never added twice
    in_calendar: BTreeMap<String, String>,
    notified: BTreeSet<String>,
    last_sync: Option<i64>,
    sources: Vec<SourceStatus>,
    google: Option<google::Session>,
    /// "en" or "sr", chosen in the UI; used for reminders and the sign-in page
    #[serde(default)]
    lang: String,
    /// search query → photo of the place (None: nothing fits), so each place is looked up once
    #[serde(default)]
    photos: BTreeMap<String, Option<photos::Photo>>,
    /// the `photos::RULES` the photos were found with
    #[serde(default)]
    photo_rules: u32,
}

impl Data {
    fn serbian(&self) -> bool {
        self.lang == "sr"
    }

    /// Photos found with older matching rules are looked up again.
    fn check_photo_rules(&mut self) {
        if self.photo_rules != photos::RULES {
            self.photos.clear();
            self.photo_rules = photos::RULES;
        }
    }
}

/// "Today"/"Tomorrow" heading of a reminder
fn when(serbian: bool, today: bool) -> &'static str {
    match (serbian, today) {
        (false, true) => "Today",
        (false, false) => "Tomorrow",
        (true, true) => "Danas",
        (true, false) => "Sutra",
    }
}

struct App {
    path: PathBuf,
    data: Mutex<Data>,
    syncing: AtomicBool,
    filling: AtomicBool,
    http: reqwest::Client,
}

impl App {
    fn save(&self, data: &Data) {
        let tmp = self.path.with_extension("tmp");
        let res = serde_json::to_vec(data)
            .map_err(std::io::Error::other)
            .and_then(|bytes| std::fs::write(&tmp, bytes))
            .and_then(|_| std::fs::rename(&tmp, &self.path));
        if let Err(e) = res {
            eprintln!("could not save {}: {e}", self.path.display());
        }
    }
}

#[derive(Serialize, Clone)]
struct EventView {
    #[serde(flatten)]
    event: Event,
    fav: bool,
    new: bool,
    calendar: Option<String>,
    photo: Option<photos::Photo>,
    /// the place's name as searched for, also used for the Google Images link
    query: Option<String>,
}

#[derive(Serialize, Clone)]
struct User {
    name: String,
    email: String,
    picture: Option<String>,
}

#[derive(Serialize, Clone)]
struct View {
    events: Vec<EventView>,
    last_sync: Option<i64>,
    next_sync: Option<i64>,
    syncing: bool,
    sources: Vec<SourceStatus>,
    user: Option<User>,
    google_ready: bool,
}

fn view(app: &App) -> View {
    view_of(&app.data.lock().unwrap(), app.syncing.load(Ordering::SeqCst))
}

fn view_of(d: &Data, syncing: bool) -> View {
    let today = Local::now().date_naive();
    let listed: BTreeSet<&str> = d.events.iter().map(|e| e.id.as_str()).collect();
    let saved_only = d.favorites.values().filter(|e| !listed.contains(e.id.as_str()) && e.end >= today);
    let mut events: Vec<EventView> = d
        .events
        .iter()
        .chain(saved_only)
        .map(|e| (e, photos::queries(e)))
        .map(|(e, qs)| EventView {
            event: Event {
                // events cached before countries were tracked as codes
                country: if e.country.len() != 2 { sources::country_of(&e.title) } else { e.country.clone() },
                ..e.clone()
            },
            fav: d.favorites.contains_key(&e.id),
            new: d.new_ids.contains(&e.id),
            calendar: d.in_calendar.get(&e.id).cloned(),
            photo: qs.iter().find_map(|q| d.photos.get(q).cloned().flatten()),
            query: qs.into_iter().next(),
        })
        .collect();
    events.sort_by(|a, b| (a.event.start, &a.event.title).cmp(&(b.event.start, &b.event.title)));
    View {
        events,
        last_sync: d.last_sync,
        next_sync: d.last_sync.map(|t| t + SYNC_EVERY),
        syncing,
        sources: d.sources.clone(),
        user: d.google.as_ref().map(|s| User { name: s.name.clone(), email: s.email.clone(), picture: s.picture.clone() }),
        google_ready: google::CLIENT_ID.is_some(),
    }
}

async fn sync(handle: &AppHandle) {
    let app = handle.state::<App>();
    if app.syncing.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = handle.emit("state-changed", view(&app));
    let (events, status) = sources::fetch_all(&app.http).await;
    {
        let mut d = app.data.lock().unwrap();
        apply_fetch(&mut d, events, status);
        app.save(&d);
    }
    app.syncing.store(false, Ordering::SeqCst);
    let _ = handle.emit("state-changed", view(&app));
    tauri::async_runtime::spawn(fill_photos(handle.clone()));
}

/// Takes in a fresh check of every source.
fn apply_fetch(d: &mut Data, mut events: Vec<Event>, status: Vec<SourceStatus>) {
    // a source that failed this time keeps its previous events instead of vanishing
    for s in status.iter().filter(|s| s.error.is_some()) {
        let prefix = format!("{}:", s.id);
        events.extend(d.events.iter().filter(|e| e.id.starts_with(&prefix)).cloned());
    }
    let before: BTreeSet<&String> = d.events.iter().map(|e| &e.id).collect();
    let new_ids = if before.is_empty() {
        BTreeSet::new()
    } else {
        events.iter().filter(|e| !before.contains(&e.id)).map(|e| e.id.clone()).collect()
    };
    for e in &events {
        if let Some(saved) = d.favorites.get_mut(&e.id) {
            *saved = e.clone();
        }
    }
    events.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    d.events = events;
    d.new_ids = new_ids;
    d.sources = status;
    d.last_sync = Some(Utc::now().timestamp());
}

/// The next place to look up a photo for, soonest hikes first; None when every place has been tried.
fn next_photo_query(d: &Data) -> Option<String> {
    d.events.iter().chain(d.favorites.values()).find_map(|e| {
        let qs = photos::queries(e);
        if qs.iter().any(|q| matches!(d.photos.get(q), Some(Some(_)))) {
            return None;
        }
        qs.into_iter().find(|q| !d.photos.contains_key(q))
    })
}

/// The website's hike list (built by `examples/site_data.rs` every 8 hours): what the app's screen shows,
/// with nothing personal, plus the photo cache so the next run only looks up new places.
/// `previous` is the last published file; a source that fails keeps the hikes it had there.
pub async fn site_data(previous: &[u8]) -> String {
    let mut d = site_cache(previous);
    let http = sources::client();
    let (events, status) = sources::fetch_all(&http).await;
    for s in &status {
        eprintln!("{:<22} {:>3} {}", s.id, s.count, s.error.as_deref().unwrap_or(""));
    }
    apply_fetch(&mut d, events, status);
    while let Some(q) = next_photo_query(&d) {
        let Ok(found) = photos::lookup(&http, &q).await else { break };
        eprintln!("photo {q}: {}", found.as_ref().map_or("none", |p| p.page.as_str()));
        d.photos.insert(q, found);
        tokio::time::sleep(photos::PACE).await;
    }
    site_json(&d)
}

fn site_json(d: &Data) -> String {
    #[derive(Serialize)]
    struct Site<'a> {
        #[serde(flatten)]
        view: View,
        photos: &'a BTreeMap<String, Option<photos::Photo>>,
        photo_rules: u32,
    }
    serde_json::to_string(&Site { view: view_of(d, false), photos: &d.photos, photo_rules: d.photo_rules }).expect("site data is plain JSON")
}

/// What the next run builds on from a published file: its hikes (the extra fields of the view are ignored) and photos.
fn site_cache(previous: &[u8]) -> Data {
    #[derive(Deserialize, Default)]
    struct Previous {
        #[serde(default)]
        events: Vec<Event>,
        #[serde(default)]
        photos: BTreeMap<String, Option<photos::Photo>>,
        #[serde(default)]
        photo_rules: u32,
    }
    let prev: Previous = serde_json::from_slice(previous).unwrap_or_default();
    let mut d = Data { events: prev.events, photos: prev.photos, photo_rules: prev.photo_rules, ..Default::default() };
    d.check_photo_rules();
    d
}

/// Looks up a photo for each place not seen before, soonest hikes first, at Wikimedia's pace.
/// Stops on the first failure (offline, rate limit) and carries on at the next check.
async fn fill_photos(handle: AppHandle) {
    let app = handle.state::<App>();
    if app.filling.swap(true, Ordering::SeqCst) {
        return;
    }
    loop {
        let next = next_photo_query(&app.data.lock().unwrap());
        let Some(q) = next else { break };
        let Ok(found) = photos::lookup(&app.http, &q).await else { break };
        {
            let mut d = app.data.lock().unwrap();
            d.photos.insert(q, found.clone());
            app.save(&d);
        }
        if found.is_some() {
            let _ = handle.emit("state-changed", view(&app));
        }
        tokio::time::sleep(photos::PACE).await;
    }
    app.filling.store(false, Ordering::SeqCst);
}

/// Desktop reminder: one notification for each saved event starting today or tomorrow.
/// (On Android the reminder is scheduled with the system when the event is saved.)
#[cfg(desktop)]
fn remind(handle: &AppHandle) {
    let app = handle.state::<App>();
    let mut d = app.data.lock().unwrap();
    let today = Local::now().date_naive();
    let due: Vec<Event> = d
        .favorites
        .values()
        .filter(|e| (0..=1).contains(&(e.start - today).num_days()) && !d.notified.contains(&e.id))
        .cloned()
        .collect();
    for e in &due {
        let when = when(d.serbian(), e.start == today);
        let _ = handle.notification().builder().title(format!("{when}: {}", e.title)).body(reminder_body(e)).show();
        d.notified.insert(e.id.clone());
    }
    if !due.is_empty() {
        app.save(&d);
    }
}

fn reminder_body(e: &Event) -> String {
    [e.time.as_deref(), Some(e.place.as_str()).filter(|p| !p.is_empty()), Some(e.source.as_str())]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Stable across builds, unlike `DefaultHasher` — needed to cancel a reminder later.
#[cfg(mobile)]
fn notification_id(event_id: &str) -> i32 {
    let h = event_id.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193));
    (h & 0x7fff_ffff) as i32
}

#[cfg(mobile)]
fn schedule_reminder(handle: &AppHandle, e: &Event, serbian: bool) {
    use tauri_plugin_notification::Schedule;
    // the evening before at 18:00, or the morning of the day if that has passed
    let Some(at) = [(e.start - chrono::Duration::days(1), 18), (e.start, 7)]
        .into_iter()
        .filter_map(|(day, hour)| day.and_hms_opt(hour, 0, 0)?.and_local_timezone(Local).single())
        .find(|t| *t > Local::now())
    else {
        return;
    };
    let when = when(serbian, at.date_naive() == e.start);
    let Ok(date) = time::OffsetDateTime::from_unix_timestamp(at.timestamp()) else { return };
    let _ = handle
        .notification()
        .builder()
        .id(notification_id(&e.id))
        .title(format!("{when}: {}", e.title))
        .body(reminder_body(e))
        .schedule(Schedule::At { date, repeating: false, allow_while_idle: true })
        .show();
}

#[tauri::command]
async fn get_state(app: State<'_, App>) -> Result<View, String> {
    Ok(view(&app))
}

#[tauri::command]
async fn sync_now(handle: AppHandle) -> Result<(), String> {
    sync(&handle).await;
    Ok(())
}

#[tauri::command]
async fn toggle_favorite(handle: AppHandle, app: State<'_, App>, id: String) -> Result<bool, String> {
    let (saved, event, serbian) = {
        let mut d = app.data.lock().unwrap();
        let saved = if d.favorites.remove(&id).is_some() {
            false
        } else {
            let e = d.events.iter().find(|e| e.id == id).cloned().ok_or("Event not found")?;
            d.favorites.insert(id.clone(), e);
            true
        };
        d.notified.remove(&id);
        app.save(&d);
        (saved, d.favorites.get(&id).cloned(), d.serbian())
    };
    if saved {
        let n = handle.notification();
        if n.permission_state().is_ok_and(|p| p != tauri_plugin_notification::PermissionState::Granted) {
            let _ = n.request_permission();
        }
    }
    #[cfg(mobile)]
    {
        match &event {
            Some(e) => schedule_reminder(&handle, e, serbian),
            None => {
                let _ = handle.notification().cancel(vec![notification_id(&id)]);
            }
        }
    }
    #[cfg(desktop)]
    {
        let _ = (event, serbian);
        remind(&handle);
    }
    Ok(saved)
}

#[tauri::command]
async fn set_language(app: State<'_, App>, lang: String) -> Result<(), String> {
    let mut d = app.data.lock().unwrap();
    if d.lang != lang && (lang == "en" || lang == "sr") {
        d.lang = lang;
        app.save(&d);
    }
    Ok(())
}

#[tauri::command]
async fn open_url(handle: AppHandle, url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web links can be opened".into());
    }
    handle.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
async fn google_sign_in(handle: AppHandle, app: State<'_, App>) -> Result<View, String> {
    let serbian = app.data.lock().unwrap().serbian();
    let session = google::sign_in(&app.http, serbian, |url| handle.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())).await?;
    {
        let mut d = app.data.lock().unwrap();
        d.google = Some(session);
        app.save(&d);
    }
    if let Some(w) = handle.get_webview_window("main") {
        let _ = w.set_focus();
    }
    Ok(view(&app))
}

#[tauri::command]
async fn google_sign_out(app: State<'_, App>) -> Result<View, String> {
    let session = {
        let mut d = app.data.lock().unwrap();
        let s = d.google.take();
        app.save(&d);
        s
    };
    if let Some(s) = session {
        google::sign_out(&app.http, &s).await;
    }
    Ok(view(&app))
}

#[tauri::command]
async fn add_to_calendar(app: State<'_, App>, id: String) -> Result<String, String> {
    let (mut session, event) = {
        let d = app.data.lock().unwrap();
        if let Some(link) = d.in_calendar.get(&id) {
            return Ok(link.clone());
        }
        let session = d.google.clone().ok_or("Sign in with Google first")?;
        let event = d.events.iter().chain(d.favorites.values()).find(|e| e.id == id).cloned().ok_or("Event not found")?;
        (session, event)
    };
    let link = google::add_to_calendar(&app.http, &mut session, &event).await;
    let mut d = app.data.lock().unwrap();
    d.google = Some(session); // keeps a refreshed token
    if let Ok(link) = &link {
        d.in_calendar.insert(id, link.clone());
    }
    app.save(&d);
    link
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let path = dir.join("data.json");
            let mut data: Data = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            data.check_photo_rules();
            app.manage(App { path, data: Mutex::new(data), syncing: AtomicBool::new(false), filling: AtomicBool::new(false), http: sources::client() });

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let due = handle.state::<App>().data.lock().unwrap().last_sync.is_none_or(|t| Utc::now().timestamp() - t >= SYNC_EVERY);
                    if due {
                        sync(&handle).await;
                    } else {
                        tauri::async_runtime::spawn(fill_photos(handle.clone()));
                    }
                    #[cfg(desktop)]
                    remind(&handle);
                    tokio::time::sleep(std::time::Duration::from_secs(15 * 60)).await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            sync_now,
            toggle_favorite,
            set_language,
            open_url,
            google_sign_in,
            google_sign_out,
            add_to_calendar
        ])
        .run(tauri::generate_context!())
        .expect("error while running G-Adventures");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_site_data_feeds_the_next_run() {
        let e: Event = serde_json::from_value(serde_json::json!({"id":"najave:1","title":"Rtanj","start":"2099-12-05","end":"2099-12-06",
            "time":null,"place":"Rtanj","country":"RS","url":"https://x","image":null,"source":"Najave akcija","organizer":"PK X","price":null})).unwrap();
        let photo = photos::Photo { src: "https://p/rtanj.jpg".into(), page: "https://p/File:Rtanj.jpg".into() };
        let d = Data { events: vec![e.clone()], photos: [("Rtanj".into(), Some(photo.clone())), ("Nowhere".into(), None)].into(), photo_rules: photos::RULES, ..Default::default() };
        let json = site_json(&d);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        // the browser gets what the app's screen gets, without anyone's account
        assert_eq!(v["events"][0]["photo"]["src"], "https://p/rtanj.jpg");
        assert_eq!(v["user"], serde_json::Value::Null);
        let back = site_cache(json.as_bytes());
        assert_eq!(back.events, vec![e]);
        assert_eq!(back.photos, d.photos);
        // photos found with older rules are looked up again; the hikes stay
        let old = json.replace(&format!("\"photo_rules\":{}", photos::RULES), "\"photo_rules\":1");
        let back = site_cache(old.as_bytes());
        assert!(back.photos.is_empty() && back.events.len() == 1);
        // a missing or broken file starts from nothing
        assert!(site_cache(b"").events.is_empty());
    }
}
