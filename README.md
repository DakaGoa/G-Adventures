# G-Adventures

Upcoming hikes and outdoor actions from Serbian mountaineering clubs and groups, in one list.
Native app for **Windows** and **Android**, built with Rust ([Tauri 2](https://tauri.app)): scraping, date parsing,
sync, Google sign-in, Google Calendar and notifications are in Rust (`src-tauri/src`); the screen is plain HTML/CSS/JS (`ui/`).

**Use it in the browser: https://dakagoa.github.io/G-Adventures/** (downloads: [download page](https://dakagoa.github.io/G-Adventures/download.html)).
The website runs the app's own screen; see [Website](#website) below.

- Checks every source on start and then every 8 hours while the app runs (plus **Check now**)
- Search by place or mountain (Latin or Cyrillic, with or without diacritics), by date range, *This weekend*, *Next 30 days*
- Filter by country (Serbia, Bosnia and Herzegovina, North Macedonia… with counts) and pick a place from suggestions as you type
- Filter by length: day hike, 1 night, 2 nights, 3+ nights; and by club or group
- Save hikes (the red-and-white trail marker); saved hikes stay even if the source removes them
- Reminder for saved hikes: Windows notifies the day before and on the day while the app is open; Android schedules a system notification for 18:00 the evening before
- Sign in with Google, then **Add to Google Calendar** (all-day event in your primary calendar, never added twice). Without
  sign-in (the website, or a build without a Google key) **Add to Google Calendar** opens Google Calendar with the hike filled in
- New hikes since the previous check are marked *New*
- English or Serbian (Latin script), and a light, dark or pure-black (AMOLED) theme; both switches are in the header. Until you
  pick, the app follows the system language and dark mode. Reminders and the Google sign-in page use the chosen language.
- A photo of each hike's place fades in behind its row: the lead photo of the place's Serbian Wikipedia article, or a
  Wikimedia Commons photo for smaller places (*Photo: Wikimedia* opens the author and license). Clicking a hike's picture
  opens a Google Images search for the place.
- Clicking a hike's place opens it in Google Maps. Clicking its club or group offers **Website** or **Instagram**: the club's
  own site (for najave-akcija.com organizers, the site they list there, else their najave-akcija page), and its Instagram
  account where known (the three accounts above), else a Google search of instagram.com for the club.

## Sources

| Source | How it is read |
|---|---|
| najave-akcija.com | its JSON API (also lists events by HikingTourSerbia, Srbija Za Mlade, Montanaro, PSK Pobeda…) |
| pdpancic.rs, pk-radnicki.rs | *The Events Calendar* REST API |
| pkzeleznicarnis.rs (`akcije`), montanaro.rs (`avantura`) | WordPress REST API, dates read from the text |
| montanaro.rs/dogadaji, ludeture.com, pskpobeda.rs/view/akcije | event cards on the page (a heading plus a date) |
| Instagram: hikingtourserbia, srbijazamlade_, sumprirode_ | official Instagram Graph API (needs a token, see below) |

Sources are listed in `src-tauri/src/sources.rs` (`SOURCES`). Dates like `12. 12. 2026.`, `26. i 27.12.2026`,
`11. – 16.02.2027.`, `14-15. decembra`, `5 Dec` and Cyrillic months are understood (`src-tauri/src/dates.rs`).

## Set up Google sign-in and Calendar (once)

1. In [Google Cloud Console](https://console.cloud.google.com/) create a project, then **APIs & Services → Library → Google Calendar API → Enable**.
2. **OAuth consent screen**: External; add the scope `.../auth/calendar.events`; while in *Testing*, add your Google account as a test user.
3. **Credentials → Create credentials → OAuth client ID → Desktop app**. Copy the client ID and secret.
   (Desktop clients use the browser and a `127.0.0.1` redirect; the same client works on Android.)
4. Build with them in the environment:

```powershell
$env:GOOGLE_CLIENT_ID = "1234-abc.apps.googleusercontent.com"
```

```powershell
$env:GOOGLE_CLIENT_SECRET = "GOCSPX-..."
```

Without these the app works: the sign-in button is hidden, and **Add to Google Calendar** opens Google Calendar with the hike
filled in, to save there.

## Set up Instagram (optional)

Instagram does not allow reading other accounts without its API. The app uses **Business Discovery**, which needs:

- your own Instagram **Business or Creator** account, linked to a Facebook Page;
- a Meta app with the Instagram Graph API, and a long-lived access token with `instagram_basic` and `pages_read_engagement`;
- the followed accounts must themselves be Business or Creator accounts.

```powershell
$env:IG_USER_ID = "17841400000000000"
```

```powershell
$env:IG_ACCESS_TOKEN = "EAAG..."
```

Long-lived tokens expire after 60 days; rebuild with a fresh one. Until then the three Instagram sources show
*Instagram not configured* under **Sources**, and most of their events still arrive through najave-akcija.com.

## Build and run

Requirements: Rust, `cargo install tauri-cli --version "^2"`; for Android also the Android SDK + NDK and JDK 17+.

```powershell
cd src-tauri; cargo tauri dev
```

Windows installers (MSI and setup .exe in `src-tauri/target/release/bundle/`):

```powershell
cd src-tauri; cargo tauri build
```

Android APK (connect a phone with USB debugging for `android dev`):

```powershell
$env:NDK_HOME = "$env:LOCALAPPDATA\Android\Sdk\ndk\28.2.13676358"
```

```powershell
cd src-tauri; cargo tauri android build --apk --target aarch64
```

The release APK is unsigned; sign it with your keystore before installing
([Tauri guide](https://tauri.app/distribute/sign/android/)), or use `cargo tauri android dev` to run a debug build on a device.

## Website

`.github/workflows/site.yml` publishes https://dakagoa.github.io/G-Adventures/ with GitHub Pages every 8 hours and on every
change to the app or `web/`:

1. `cargo run --example site_data -- previous.json > data.json` checks every source with the app's Rust code and looks up
   photos of new places. It starts from the published `data.json`, so known places keep their photos and a source that
   fails keeps its hikes.
2. `web/build.sh _site data.json` copies the app's screen (`ui/`), adds `web/web.js`, which stands in for the Rust core in
   the browser, and adds the download page `web/download.html`.

In the browser, saved hikes, reminders and *New* are kept per browser (localStorage). Instagram is read when the repository
has the secrets `IG_USER_ID` and `IG_ACCESS_TOKEN`.

## Tests

```powershell
cd src-tauri; cargo test
```

`cargo test live -- --ignored --nocapture` fetches every real source and prints what was found.

## Limits

- Checks run while the app is open (on Windows, closing the window stops them). Android does not check in the background.
- Website: reminders show only while the page is open, and not in Android browsers (use the app there). GitHub pauses
  scheduled runs after 60 days without commits; turn the *Website* workflow back on under **Actions**.
- The same hike can appear twice when both a club site and najave-akcija.com list it.
- Wikimedia allows apps without contact details 10 requests a minute, so photos are looked up one every 6.5 seconds and
  remembered; the first run takes 10–15 minutes to fill them all, later checks only look up new places. A place can get a
  wrong photo when its name is also something else; no photo is shown when nothing named after the place is found.
- Card-based pages (`Html` sources) are read heuristically; a site redesign can break one source without affecting the others.
- The Google session is stored in the app's data folder (`%APPDATA%\rs.gadventures.events\data.json` on Windows, app-private storage on Android).

## License

Free and open source under the [MIT License](LICENSE). Event details, photos and logos belong to their clubs and
authors; the app links to the source of each one.
