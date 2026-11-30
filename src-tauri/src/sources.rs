//! Every place events come from, and how each one is read.

use crate::dates;
use chrono::{Local, NaiveDate};
use reqwest::{Client, Url};
use scraper::{ElementRef, Html, Node, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Event {
    pub id: String,
    pub title: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub time: Option<String>,
    pub place: String,
    /// ISO 3166 alpha-2 code ("RS", "BA"…); inferred from the title when the source does not say
    #[serde(default)]
    pub country: String,
    pub url: String,
    pub image: Option<String>,
    pub source: String,
    pub organizer: Option<String>,
    pub price: Option<String>,
    /// the organizing club's website, or its page on najave-akcija.com or Instagram when it has none
    #[serde(default)]
    pub org_site: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SourceStatus {
    pub id: String,
    pub name: String,
    pub count: usize,
    pub error: Option<String>,
}

enum Kind {
    /// "The Events Calendar" WordPress plugin REST API
    Tribe,
    /// WordPress custom post type; dates are parsed from the post text
    Wp(&'static str),
    /// najave-akcija.com JSON API
    Najave,
    /// Any listing page made of cards with a heading and a date
    Html,
    /// Instagram Graph API business discovery; `base` is the username
    Instagram,
}

struct Source {
    id: &'static str,
    name: &'static str,
    base: &'static str,
    kind: Kind,
}

const SOURCES: &[Source] = &[
    Source { id: "najave", name: "Najave akcija", base: "https://najave-akcija.com", kind: Kind::Najave },
    Source { id: "pdpancic", name: "PD Josif Pančić", base: "https://www.pdpancic.rs", kind: Kind::Tribe },
    Source { id: "pkradnicki", name: "PK Radnički", base: "https://www.pk-radnicki.rs", kind: Kind::Tribe },
    Source { id: "zeleznicar", name: "PK Železničar Niš", base: "https://pkzeleznicarnis.rs", kind: Kind::Wp("akcije") },
    Source { id: "montanaro", name: "Montanaro", base: "https://montanaro.rs", kind: Kind::Wp("avantura") },
    Source { id: "montanaro-dogadjaji", name: "Montanaro", base: "https://montanaro.rs/dogadaji/", kind: Kind::Html },
    Source { id: "ludeture", name: "Lude ture", base: "https://www.ludeture.com/", kind: Kind::Html },
    Source { id: "pobeda", name: "PSK Pobeda", base: "https://www.pskpobeda.rs/view/akcije", kind: Kind::Html },
    Source { id: "ig-hikingtourserbia", name: "Hiking Tour Serbia", base: "hikingtourserbia", kind: Kind::Instagram },
    Source { id: "ig-srbijazamlade", name: "Srbija za mlade", base: "srbijazamlade_", kind: Kind::Instagram },
    Source { id: "ig-sumprirode", name: "Šum prirode", base: "sumprirode_", kind: Kind::Instagram },
];

/// Instagram Graph API credentials, baked in at build time (see README).
pub const IG_USER_ID: Option<&str> = option_env!("IG_USER_ID");
pub const IG_ACCESS_TOKEN: Option<&str> = option_env!("IG_ACCESS_TOKEN");

pub fn client() -> Client {
    Client::builder()
        .user_agent("Mozilla/5.0 (compatible; G-Adventures/0.1; +events reader)")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("http client")
}

/// Fetches every source concurrently. Upcoming events only.
pub async fn fetch_all(client: &Client) -> (Vec<Event>, Vec<SourceStatus>) {
    let today = Local::now().date_naive();
    let tasks: Vec<_> = SOURCES
        .iter()
        .map(|s| {
            let client = client.clone();
            tauri::async_runtime::spawn(async move { (s, fetch(&client, s, today).await) })
        })
        .collect();
    let (mut events, mut status) = (Vec::new(), Vec::new());
    for t in tasks {
        let Ok((s, res)) = t.await else { continue };
        let (count, error) = match res {
            Ok(mut evs) => {
                evs.retain(|e| e.end >= today);
                let site = match s.kind {
                    Kind::Najave => None, // set per organization while fetching
                    Kind::Instagram => Some(format!("https://www.instagram.com/{}/", s.base)),
                    _ => Url::parse(s.base).ok().map(|u| format!("{}://{}/", u.scheme(), u.host_str().unwrap_or_default())),
                };
                for e in evs.iter_mut().filter(|e| e.org_site.is_none()) {
                    e.org_site.clone_from(&site);
                }
                let n = evs.len();
                events.extend(evs);
                (n, None)
            }
            Err(e) => (0, Some(e)),
        };
        status.push(SourceStatus { id: s.id.into(), name: s.name.into(), count, error });
    }
    events.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    events.dedup_by(|a, b| a.id == b.id);
    (events, status)
}

async fn fetch(client: &Client, s: &Source, today: NaiveDate) -> Result<Vec<Event>, String> {
    match s.kind {
        Kind::Tribe => {
            let url = format!("{}/wp-json/tribe/events/v1/events?per_page=50&start_date={today}", s.base);
            Ok(parse_tribe(&get_json(client, &url).await?, s))
        }
        Kind::Wp(post_type) => {
            let url = format!("{}/wp-json/wp/v2/{post_type}?per_page=30&_embed=wp:featuredmedia", s.base);
            Ok(parse_wp(&get_json(client, &url).await?, s))
        }
        Kind::Najave => {
            let mut out = Vec::new();
            let mut slugs = HashMap::new(); // event id → organization
            for page in 1..=10 {
                let url = format!("{}/api/activities?page={page}&limit=50", s.base);
                let v = get_json(client, &url).await?;
                for a in v["activities"].as_array().into_iter().flatten() {
                    if let (Some(id), Some(slug)) = (a["_id"].as_str(), str_of(&a["organization"]["slug"])) {
                        slugs.insert(format!("{}:{id}", s.id), slug);
                    }
                }
                out.extend(parse_najave(&v, s));
                if v["hasMore"] != Value::Bool(true) {
                    break;
                }
            }
            // the organization's own website when it lists one, else its page here; one request per organization
            let mut sites: HashMap<String, String> = HashMap::new();
            for slug in slugs.values() {
                if sites.contains_key(slug) {
                    continue;
                }
                let own = get_json(client, &format!("{}/api/organizations/{slug}", s.base))
                    .await
                    .ok()
                    .and_then(|o| str_of(&o["website"]))
                    .map(|w| if w.starts_with("http") { w } else { format!("https://{w}") });
                sites.insert(slug.clone(), own.unwrap_or_else(|| format!("{}/organizations/{slug}", s.base)));
            }
            for e in &mut out {
                e.org_site = slugs.get(&e.id).and_then(|slug| sites.get(slug)).cloned();
            }
            Ok(out)
        }
        Kind::Html => {
            let html = get(client, s.base).await?.text().await.map_err(|e| e.to_string())?;
            Ok(parse_cards(&html, s.base, today, s))
        }
        Kind::Instagram => {
            let (Some(user), Some(token)) = (IG_USER_ID, IG_ACCESS_TOKEN) else {
                return Err("Instagram not configured (IG_USER_ID / IG_ACCESS_TOKEN)".into());
            };
            let fields = format!(
                "business_discovery.username({}){{media.limit(30){{caption,timestamp,permalink,media_url,thumbnail_url}}}}",
                s.base
            );
            let mut url = Url::parse(&format!("https://graph.facebook.com/{user}")).unwrap();
            url.query_pairs_mut().append_pair("fields", &fields).append_pair("access_token", token);
            Ok(parse_instagram(&get_json(client, url.as_str()).await?, s))
        }
    }
}

async fn get(client: &Client, url: &str) -> Result<reqwest::Response, String> {
    client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        // drop the query: it may hold an access token
        .map_err(|e| e.without_url().to_string())
}

async fn get_json(client: &Client, url: &str) -> Result<Value, String> {
    get(client, url).await?.json().await.map_err(|e| format!("bad JSON: {}", e.without_url()))
}

fn str_of(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// Decodes entities and strips tags from a WordPress "rendered" field.
fn plain(html: &str) -> String {
    let frag = Html::parse_fragment(html);
    collapse(&frag.root_element().text().collect::<Vec<_>>().join(" "))
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn ymd(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()
}

fn parse_tribe(v: &Value, s: &Source) -> Vec<Event> {
    let Some(list) = v["events"].as_array() else { return vec![] };
    list.iter()
        .filter_map(|e| {
            let start_s = e["start_date"].as_str()?;
            let start = ymd(start_s)?;
            let end = e["end_date"].as_str().and_then(ymd).unwrap_or(start).max(start);
            let all_day = e["all_day"].as_bool().unwrap_or(false);
            let venue = &e["venue"];
            let title = plain(e["title"].as_str()?);
            let venue_text = str_of(&venue["city"]).or_else(|| str_of(&venue["venue"])).unwrap_or_default();
            // some clubs put the guide ("Vodič: name, phone") where the venue belongs
            let is_guide = venue_text.to_lowercase().starts_with("vodi");
            Some(Event {
                id: format!("{}:{}", s.id, e["id"]),
                country: country_of(&title),
                title,
                start,
                end,
                time: (!all_day).then(|| start_s.get(11..16)).flatten().filter(|t| *t != "00:00").map(String::from),
                place: if is_guide { String::new() } else { venue_text.clone() },
                url: str_of(&e["url"]).unwrap_or_else(|| s.base.into()),
                image: str_of(&e["image"]["url"]),
                source: s.name.into(),
                organizer: is_guide.then_some(venue_text),
                price: str_of(&e["cost"]),
                org_site: None,
            })
        })
        .collect()
}

fn parse_wp(v: &Value, s: &Source) -> Vec<Event> {
    let Some(list) = v.as_array() else { return vec![] };
    list.iter()
        .filter_map(|p| {
            let title = plain(p["title"]["rendered"].as_str()?);
            let body = plain(p["content"]["rendered"].as_str().unwrap_or_default());
            let published = p["date"].as_str().and_then(ymd)?;
            let (start, end) = dates::find(&format!("{title} {body}"), published)?;
            Some(Event {
                id: format!("{}:{}", s.id, p["id"]),
                country: country_of(&title),
                title,
                start,
                end,
                time: None,
                place: String::new(),
                url: str_of(&p["link"]).unwrap_or_else(|| s.base.into()),
                image: str_of(&p["_embedded"]["wp:featuredmedia"][0]["source_url"]),
                source: s.name.into(),
                organizer: None,
                price: None,
                org_site: None,
            })
        })
        .collect()
}

fn parse_najave(v: &Value, s: &Source) -> Vec<Event> {
    let Some(list) = v["activities"].as_array() else { return vec![] };
    list.iter()
        .filter_map(|a| {
            let start = a["startDate"].as_str().and_then(ymd)?;
            let end = a["endDate"].as_str().and_then(ymd).unwrap_or(start).max(start);
            let loc = &a["destinationLocation"];
            let place = str_of(&loc["name"]).unwrap_or_default();
            let title = collapse(a["name"].as_str()?);
            // the code is consistent; the API's country names mix languages and scripts
            let country = str_of(&loc["countryCode"])
                .filter(|c| c.len() == 2)
                .map(|c| c.to_uppercase())
                .unwrap_or_else(|| country_of(&format!("{title} {place}")));
            let price = a["price"]["value"].as_f64().filter(|v| *v > 0.0).map(|v| {
                format!("{v} {}", a["price"]["currency"].as_str().unwrap_or_default()).trim().to_string()
            });
            Some(Event {
                id: format!("{}:{}", s.id, a["_id"].as_str()?),
                title,
                country,
                start,
                end,
                time: None,
                place,
                url: format!("{}/activities/{}", s.base, a["slug"].as_str()?),
                image: str_of(&a["images"][0]["thumbnailUrl"]),
                source: s.name.into(),
                organizer: str_of(&a["organizationName"])
                    .or_else(|| str_of(&a["organization"]["name"]))
                    .or_else(|| str_of(&a["guide"]["fullName"])),
                price,
                org_site: None,
            })
        })
        .collect()
}

fn parse_instagram(v: &Value, s: &Source) -> Vec<Event> {
    let Some(list) = v["business_discovery"]["media"]["data"].as_array() else { return vec![] };
    list.iter()
        .filter_map(|m| {
            let caption = m["caption"].as_str()?;
            let posted = m["timestamp"].as_str().and_then(ymd)?;
            let (start, end) = dates::find(caption, posted)?;
            let first_line = caption.lines().map(str::trim).find(|l| !l.is_empty())?;
            Some(Event {
                id: format!("{}:{}", s.id, m["permalink"].as_str()?),
                title: first_line.chars().take(110).collect(),
                country: country_of(first_line),
                start,
                end,
                time: None,
                place: String::new(),
                url: m["permalink"].as_str()?.into(),
                image: str_of(&m["thumbnail_url"]).or_else(|| str_of(&m["media_url"])),
                source: s.name.into(),
                organizer: Some(format!("@{}", s.base)),
                price: None,
                org_site: None,
            })
        })
        .collect()
}

/// Word stems (Latin, Cyrillic, English) that place a hike abroad. Checked in order.
const COUNTRIES: &[(&str, &[&str])] = &[
    ("MK", &["makedonij", "македониј", "macedonia"]),
    ("ME", &["crna gora", "crnoj gori", "црна гора", "montenegro", "durmitor", "komovi"]),
    ("BA", &["bosn", "босн", "jahorin", "republika srpska", "hercegovin"]),
    ("BG", &["bugarsk", "бугарск", "bulgaria"]),
    ("HR", &["hrvatsk", "хрватск", "croatia", "zagreb"]),
    ("SI", &["slovenij", "словениј", "slovenia", "julijsk", "triglav"]),
    ("AT", &["austrij", "аустриј", "austria"]),
    ("IT", &["italij", "италиј", "italy"]),
    ("GR", &["grčk", "грчк", "greece"]),
    ("RO", &["rumunij", "румуниј", "romania"]),
    ("AL", &["albanij", "албаниј", "albania"]),
    ("PT", &["portugal", "(por)", "madeir"]),
    ("ET", &["etiopij", "етиопиј", "ethiopia"]),
];

/// Country code of a hike, judged from its title; Serbian clubs default to Serbia.
pub fn country_of(text: &str) -> String {
    let t = text.to_lowercase();
    COUNTRIES
        .iter()
        .find(|(_, stems)| stems.iter().any(|s| t.contains(s)))
        .map_or("RS", |(code, _)| code)
        .to_string()
}

const LABELS: &[&str] = &[
    "lokacija", "datum", "vreme", "polazak", "kondicija", "spretnost", "cena", "opis", "kontakt",
    "prijava", "vodič", "vodiči", "trajanje", "težina", "mesto", "pogledaj više", "opširnije",
];

fn is_title(t: &str) -> bool {
    let n = t.chars().count();
    (4..=200).contains(&n) && t.chars().any(char::is_alphabetic) && !LABELS.contains(&t.to_lowercase().as_str())
}

/// Text of an element including image alt text (cards often keep the full date there).
fn card_text(el: ElementRef) -> String {
    let mut s = String::new();
    for n in el.descendants() {
        match n.value() {
            Node::Text(t) => {
                let in_code = n.parent().and_then(|p| p.value().as_element()).is_some_and(|e| matches!(e.name(), "script" | "style"));
                if !in_code {
                    s.push_str(t);
                    s.push(' ');
                }
            }
            Node::Element(e) if e.name() == "img" => {
                s.push_str(e.attr("alt").unwrap_or_default());
                s.push(' ');
            }
            _ => {}
        }
    }
    collapse(&s)
}

fn usable_link(href: &str) -> bool {
    !["mailto:", "tel:", "javascript:", "#"].iter().any(|p| href.starts_with(p))
        && !["forms.gle", "facebook.com", "instagram.com", "wa.me", "viber"].iter().any(|d| href.contains(d))
}

/// Finds cards — the smallest element holding one title heading and one or two dates.
fn parse_cards(html: &str, page: &str, today: NaiveDate, s: &Source) -> Vec<Event> {
    let doc = Html::parse_document(html);
    let base = Url::parse(page).ok();
    let abs = |href: &str| base.as_ref().and_then(|b| b.join(href).ok()).map(String::from);
    let heading = Selector::parse("h1,h2,h3,h4,h5").unwrap();
    let link = Selector::parse("a[href]").unwrap();
    let img = Selector::parse("img").unwrap();

    let mut best: HashMap<String, (usize, Event)> = HashMap::new();
    for el in doc.root_element().descendants().filter_map(ElementRef::wrap) {
        if !matches!(el.value().name(), "div" | "article" | "li" | "a" | "section" | "tr") {
            continue;
        }
        let text = card_text(el);
        if text.len() > 1500 {
            continue;
        }
        let found = dates::mentions(&text, today);
        // more than two dates means this element spans several cards
        let ([first] | [first, _]) = found.as_slice() else { continue };
        let Some(title) = el.select(&heading).map(|h| collapse(&h.text().collect::<String>())).find(|t| is_title(t)) else {
            continue;
        };
        if best.get(&title).is_some_and(|(len, _)| *len <= text.len()) {
            continue;
        }
        let own_href = (el.value().name() == "a").then(|| el.value().attr("href")).flatten();
        let parent_href = el.ancestors().take(3).filter_map(ElementRef::wrap).find(|a| a.value().name() == "a").and_then(|a| a.value().attr("href"));
        let href = own_href
            .or_else(|| el.select(&link).filter_map(|a| a.value().attr("href")).find(|h| usable_link(h)))
            .or(parent_href)
            .filter(|h| usable_link(h));
        // the card's picture often sits one level up, beside the text block
        let image = std::iter::once(el)
            .chain(el.parent().and_then(ElementRef::wrap))
            .find_map(|scope| {
                scope
                    .select(&img)
                    .filter_map(|i| i.value().attr("src").or(i.value().attr("data-src")))
                    .find(|src| !src.starts_with("data:") && !src.ends_with(".svg"))
            })
            .and_then(abs);
        let url = href.and_then(abs).unwrap_or_else(|| page.into());
        let event = Event {
            id: format!("{}:{}:{}", s.id, url, first.0),
            title: title.clone(),
            country: country_of(&title),
            start: first.0,
            end: first.1,
            time: None,
            place: String::new(),
            url,
            image,
            source: s.name.into(),
            organizer: None,
            price: None,
            org_site: None,
        };
        best.insert(title, (text.len(), event));
    }
    best.into_values().map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src() -> &'static Source {
        &SOURCES[0]
    }
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()
    }

    #[test]
    fn cards_from_listing() {
        // shapes copied from pskpobeda.rs and ludeture.com
        let html = r#"<html><body><section><h2>Plan akcija</h2>
        <div class='member'><div class='pic'><img src='../assets/img/akcije/Suvobor/1.JPG' alt='Suvobor'></div>
          <div class='member-info'><span><h4>Suvobor</h4><hr><i> 12. 12. 2026.</i><br><i> Dušan Janković </i></span>
          <p>Lepa tura.</p><a href='akcije_detalji.php?id=10875'><button>Opširnije...</button></a></div></div>
        <div class='member'><div class='member-info'><span><h4>ЗЛАТИБОР, Невоља-1354м</h4><i> 5. 12.  - 6. 12. 2026.</i></span>
          <a href='akcije_detalji.php?id=10870'>Opširnije...</a></div></div>
        <div role="listitem"><a href="/destinacije/tura-iznenadenja-13"><img alt="05.12.2026" src="https://cdn.example/x.jpg">
          <div><div>Slobodno</div><h3>Tura iznenađenja</h3></div><div><div>5 Dec</div><div>6</div><div>/</div><div>10</div></div></a>
          <a href="https://forms.gle/abc">Prijavi se</a></div>
        <div><h3>Datum</h3><p>09.12.2026.</p></div>
        </section></body></html>"#;
        let mut evs = parse_cards(html, "https://www.pskpobeda.rs/view/akcije", today(), src());
        evs.sort_by_key(|e| (e.start, e.title.clone()));
        let got: Vec<_> = evs.iter().map(|e| (e.title.as_str(), e.start.to_string(), e.end.to_string(), e.url.as_str())).collect();
        assert_eq!(
            got,
            vec![
                ("Tura iznenađenja", "2026-12-05".into(), "2026-12-05".into(), "https://www.pskpobeda.rs/destinacije/tura-iznenadenja-13"),
                ("ЗЛАТИБОР, Невоља-1354м", "2026-12-05".into(), "2026-12-06".into(), "https://www.pskpobeda.rs/view/akcije_detalji.php?id=10870"),
                ("Suvobor", "2026-12-12".into(), "2026-12-12".into(), "https://www.pskpobeda.rs/view/akcije_detalji.php?id=10875"),
            ]
        );
        assert_eq!(evs[2].image.as_deref(), Some("https://www.pskpobeda.rs/assets/img/akcije/Suvobor/1.JPG"));
    }

    #[test]
    fn najave_activity() {
        let v: Value = serde_json::from_str(r#"{"activities":[{"_id":"a1","name":" Jahorina  i Romanija","startDate":"2026-12-05T00:00:00.000Z",
            "endDate":"2026-12-06T00:00:00.000Z","slug":"jahorina","price":{"value":11000,"currency":"RSD"},
            "destinationLocation":{"name":"Jahorina","country":"Bosna i Hercegovina","countryCode":"ba"},"organizationName":"",
            "guide":{"fullName":"Petar P"},"images":[{"thumbnailUrl":"https://img/t.jpg"}]}],"hasMore":false}"#).unwrap();
        let e = &parse_najave(&v, src())[0];
        assert_eq!((e.title.as_str(), e.place.as_str(), e.price.as_deref()), ("Jahorina i Romanija", "Jahorina", Some("11000 RSD")));
        assert_eq!(e.country, "BA");
        assert_eq!((e.end - e.start).num_days(), 1);
        assert_eq!(e.organizer.as_deref(), Some("Petar P"));
        assert_eq!(e.url, "https://najave-akcija.com/activities/jahorina");
    }

    #[test]
    fn tribe_event() {
        let v: Value = serde_json::from_str(r#"{"events":[{"id":7,"title":"Romanija &#8211; skijanje","start_date":"2027-02-12 15:00:00",
            "end_date":"2027-02-16 00:00:00","all_day":false,"url":"https://x/e","image":{"url":"https://x/i.jpg"},
            "venue":{"venue":"Vodič: Ana"},"cost":""}]}"#).unwrap();
        let e = &parse_tribe(&v, src())[0];
        assert_eq!((e.title.as_str(), e.time.as_deref(), e.place.as_str()), ("Romanija – skijanje", Some("15:00"), ""));
        assert_eq!(e.organizer.as_deref(), Some("Vodič: Ana"));
        assert_eq!(e.price, None);
    }

    #[test]
    fn countries_from_titles() {
        for (title, country) in [
            ("Šar planina, Ljuboten 2498m (Makedonija)", "MK"),
            ("MADEIRA (POR) Pico Ruivo 1862m", "PT"),
            ("Romanija i Jahorina – planinarenje i skijanje", "BA"),
            ("ЗЛАТИБОР, Невоља-1354м", "RS"),
            ("Svrljiški Dolomiti", "RS"),
            ("Kamena gora i Crna Kamenica", "RS"),
        ] {
            assert_eq!(country_of(title), country, "{title}");
        }
    }

    /// Hits the real sites: `cargo test live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live() {
        let (events, status) = tauri::async_runtime::block_on(fetch_all(&client()));
        for s in &status {
            println!("{:<22} {:>3}  {}", s.name, s.count, s.error.as_deref().unwrap_or(""));
        }
        for e in events.iter().take(40) {
            println!("{} → {}  {:<55.55} | {:.20} | {:.15} | {}", e.start, e.end, e.title, e.place, e.country, e.source);
        }
        assert!(events.len() > 10);
    }
}
