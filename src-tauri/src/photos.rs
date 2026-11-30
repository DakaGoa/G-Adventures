//! A landscape photo of each hike's place, from Serbian Wikipedia (the article's lead photo) or,
//! for smaller places without an article, Wikimedia Commons. Free to use with attribution, no key needed.

use crate::sources::Event;
use regex::Regex;
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Photo {
    pub src: String,
    /// the file's page, which names the author and license
    pub page: String,
}

/// Wikimedia allows clients without contact details in the User-Agent 10 requests a minute.
pub const PACE: Duration = Duration::from_millis(6500);
const UA: &str = "G-Adventures/0.1 (hiking events app)";
/// Bump when the matching below changes, so photos found by the old rules are looked up again.
pub const RULES: u32 = 2;

/// What to search for, best first: the place, then the title.
pub fn queries(e: &Event) -> Vec<String> {
    let place = Some(e.place.as_str()).filter(|p| !p.to_lowercase().starts_with("vodi"));
    let mut out: Vec<String> = Vec::new();
    for q in place.into_iter().chain([e.title.as_str()]).filter_map(place_part) {
        if !out.contains(&q) {
            out.push(q);
        }
    }
    out
}

static SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s[-–—|]\s|[,:(|/]|[-–]\s*\d").unwrap());

/// Words that name the kind of outing, not where it goes.
const OUTING: &[&str] = &[
    "nocni", "zimski", "letnji", "jesenji", "prolecni", "uspon", "tura", "akcija", "pohod", "setnja", "izlet", "planinarenje",
    "treking", "trekking", "hike", "hiking", "iznenadjenja", "na", "i", "u", "za", "sa", "do", "po",
];

/// The first part that names a place: "Rtanj, zimski uspon…" → "Rtanj"; "КОСМАЈ-576м" → "КОСМАЈ";
/// "MADEIRA (POR) Pico…" → "MADEIRA"; "Noćni uspon - SUVA PLANINA (TREM 1810m)" → "SUVA PLANINA".
fn place_part(s: &str) -> Option<String> {
    SPLIT
        .split(s)
        .map(|p| {
            p.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c.is_whitespace())
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_string()
        })
        .find(|p| p.chars().filter(|c| c.is_alphabetic()).count() >= 3 && !norm(p).split(' ').all(|w| OUTING.contains(&w)))
}

/// Lowercase Latin without diacritics, so "Ртањ", "Rtanj" and "RTANJ" compare equal.
fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars() {
        let t = match c {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'ђ' | 'đ' => "dj", 'е' => "e", 'ж' | 'ž' | 'з' => "z",
            'и' => "i", 'ј' => "j", 'к' => "k", 'л' => "l", 'љ' => "lj", 'м' => "m", 'н' => "n", 'њ' => "nj", 'о' => "o",
            'п' => "p", 'р' => "r", 'с' | 'ш' | 'š' => "s", 'т' => "t", 'ћ' | 'ć' | 'ч' | 'č' | 'ц' => "c", 'у' => "u",
            'ф' => "f", 'х' => "h", 'џ' => "dz",
            c if c.is_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => " ",
        };
        out.push_str(t);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Photos only: maps, flags and coats of arms are SVG or PNG.
fn is_jpeg(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".jpg") || n.ends_with(".jpeg")
}

/// Lead images that show a building or a facility instead of the landscape ("Kefalonia_airport_02.jpg",
/// "Дом_културе_у_Жагубици.JPG", "Banja_Vrujci.jpg" for Suvobor), unless the place itself is one (Ovčar Banja).
const NOT_LANDSCAPE: &[&str] = &["airport", "aerodrom", "industrij", "kulture", "hotel", "kempinski", "banja", "stadion", "stadium"];

fn is_landscape(file: &str, q: &str) -> bool {
    let f = norm(file);
    is_jpeg(file) && !NOT_LANDSCAPE.iter().any(|w| f.contains(w) && !q.contains(w))
}

/// "Рудник (планина)": the article about the mountain, among others of the same name
const MOUNTAIN: &[&str] = &["planina", "vrh", "planinski venac", "masiv"];

fn file_page(host: &str, name: &str) -> String {
    let name = name.trim_start_matches("File:").replace(' ', "_");
    Url::parse(&format!("https://{host}/wiki/File:{name}")).map(String::from).unwrap_or_default()
}

/// The search result that is this place: the mountain of that name ("Рудник (планина)", not the mine "Рудник"),
/// then the same name, then a name inside the query ("Hike & wine Fruška gora" → "Фрушка гора"), then the query
/// inside a longer name. Any other bracketed title is another thing with the same name ("Мадеира (река)", the river).
/// When the place has its own article but no usable photo, there is no photo: another article shows something else
/// (Iceland is "Исланд", whose lead image is the flag; "Monomoscoy Island, Massachusetts" is not it).
fn pick_wiki(v: &Value, q: &str) -> Option<Photo> {
    let q = norm(q);
    let rank = |title: &str| -> Option<u8> {
        if let Some((name, kind)) = title.strip_suffix(')').and_then(|t| t.rsplit_once(" (")) {
            return (MOUNTAIN.contains(&norm(kind).as_str()) && norm(name) == q).then_some(0);
        }
        if title.contains('(') {
            return None;
        }
        let t = norm(title);
        if t == q {
            Some(1)
        } else if t.len() >= 4 && q.contains(&t) {
            Some(2)
        } else if t.len() >= 4 && t.contains(&q) {
            Some(3)
        } else {
            None
        }
    };
    let mut pages: Vec<&Value> = v["query"]["pages"].as_array()?.iter().collect();
    pages.sort_by_key(|p| p["index"].as_i64());
    let ranked: Vec<(u8, &Value)> = pages.into_iter().filter_map(|p| Some((rank(p["title"].as_str()?)?, p))).collect();
    let own_article = ranked.iter().any(|(r, _)| *r <= 1);
    ranked
        .into_iter()
        .filter(|(r, p)| (!own_article || *r <= 1) && p["pageimage"].as_str().is_some_and(|f| is_landscape(f, &q)))
        .min_by_key(|(r, _)| *r)
        .and_then(|(_, p)| {
            Some(Photo { src: p["thumbnail"]["source"].as_str()?.into(), page: file_page("sr.wikipedia.org", p["pageimage"].as_str()?) })
        })
}

/// A Commons file whose name mentions the place.
fn pick_commons(v: &Value, q: &str) -> Option<Photo> {
    let q = norm(q);
    let mut pages: Vec<&Value> = v["query"]["pages"].as_array()?.iter().collect();
    pages.sort_by_key(|p| p["index"].as_i64());
    pages.into_iter().find_map(|p| {
        let title = p["title"].as_str()?;
        (is_landscape(title, &q) && norm(title).contains(&q)).then_some(())?;
        Some(Photo { src: p["imageinfo"][0]["thumburl"].as_str()?.into(), page: file_page("commons.wikimedia.org", title) })
    })
}

async fn get(client: &Client, host: &str, params: &[(&str, &str)]) -> Result<Value, String> {
    for _ in 0..2 {
        let res = client
            .get(format!("https://{host}/w/api.php"))
            .header(reqwest::header::USER_AGENT, UA)
            .query(&[("action", "query"), ("format", "json"), ("formatversion", "2"), ("generator", "search"), ("gsrlimit", "5")])
            .query(params)
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if res.status() == StatusCode::TOO_MANY_REQUESTS {
            let wait = res.headers().get("retry-after").and_then(|h| h.to_str().ok()?.parse().ok()).unwrap_or(5u64).min(60);
            tokio::time::sleep(Duration::from_secs(wait)).await;
            continue;
        }
        return res.error_for_status().map_err(|e| e.without_url().to_string())?.json().await.map_err(|e| e.to_string());
    }
    Err("Wikimedia rate limit".into())
}

/// `Ok(None)` means nothing fits (remembered); `Err` means try again later.
pub async fn lookup(client: &Client, q: &str) -> Result<Option<Photo>, String> {
    let v = get(client, "sr.wikipedia.org", &[("gsrsearch", q), ("prop", "pageimages"), ("piprop", "thumbnail|name"), ("pithumbsize", "960")]).await?;
    if let Some(p) = pick_wiki(&v, q) {
        return Ok(Some(p));
    }
    // a single word ("Island") matches too many unrelated files on Commons
    if !q.contains(' ') {
        return Ok(None);
    }
    tokio::time::sleep(PACE).await;
    let search = format!("{q} filetype:bitmap");
    let v = get(client, "commons.wikimedia.org", &[("gsrsearch", &search), ("gsrnamespace", "6"), ("prop", "imageinfo"), ("iiprop", "url"), ("iiurlwidth", "960")]).await?;
    Ok(pick_commons(&v, q))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(title: &str, place: &str) -> Event {
        serde_json::from_value(json!({"id":"x","title":title,"start":"2026-12-05","end":"2026-12-05","time":null,"place":place,
            "url":"","image":null,"source":"s","organizer":null,"price":null})).unwrap()
    }

    #[test]
    fn queries_from_place_and_title() {
        assert_eq!(queries(&ev("Rtanj, zimski uspon stazom Sitna stena", "")), ["Rtanj"]);
        assert_eq!(queries(&ev("КОСМАЈ-576м", "")), ["КОСМАЈ"]);
        assert_eq!(queries(&ev("MADEIRA (POR) Pico Ruivo 1862m", "")), ["MADEIRA"]);
        assert_eq!(queries(&ev("101. Metohija za mlade | Slava", "")), ["Metohija za mlade"]);
        assert_eq!(queries(&ev("ROCK AND GORA (Kamena gora,Sveti bor)", "Kamena gora")), ["Kamena gora", "ROCK AND GORA"]);
        assert_eq!(queries(&ev("Romanija – skijanje", "Vodič: Ana")), ["Romanija"]);
        assert_eq!(queries(&ev("HODOČATEŽJE", "Terme Čatež, Sveti vid")), ["Terme Čatež", "HODOČATEŽJE"]);
        // the kind of outing is not a place: a night ascent of Suva planina is not Rtanj's "Noćni uspon" photo
        assert_eq!(queries(&ev("Noćni uspon - SUVA PLANINA (TREM 1810m) | 15/16. avgust", "Noćni uspon")), ["SUVA PLANINA"]);
        assert_eq!(queries(&ev("Uspon na Ararat", "")), ["Uspon na Ararat"]);
        assert!(queries(&ev("Akcija iznenađenja", "")).is_empty());
    }

    #[test]
    fn picks_the_article_about_the_place() {
        let page = |i: i64, title: &str, img: Option<&str>| {
            json!({"index": i, "title": title, "pageimage": img, "thumbnail": img.map(|f| json!({"source": format!("https://thumb/{f}")}))})
        };
        let v = json!({"query": {"pages": [
            page(1, "КК Ртањ", None), page(2, "Ртањ", Some("Planina_Rtanj_Srbija.jpg")), page(3, "ФК Ртањ", Some("Grb.jpg"))]}});
        assert_eq!(pick_wiki(&v, "Rtanj").unwrap().src, "https://thumb/Planina_Rtanj_Srbija.jpg");
        // flags and maps are not photos; an unrelated article is not the place
        let v = json!({"query": {"pages": [page(1, "Исланд", Some("Flag_of_Iceland.svg")), page(2, "Метође", Some("Relief_map.png")), page(3, "Брдо", Some("Hill.jpg"))]}});
        assert_eq!(pick_wiki(&v, "Island"), None);
        // an exact name beats a longer one that ranked higher in the search
        let v = json!({"query": {"pages": [page(1, "Мала хидроелектрана Овчар Бања", Some("Dam.jpg")), page(2, "Овчар Бања", Some("Ovcar.jpg"))]}});
        let p = pick_wiki(&v, "Ovčar banja").unwrap();
        assert_eq!((p.src.as_str(), p.page.as_str()), ("https://thumb/Ovcar.jpg", "https://sr.wikipedia.org/wiki/File:Ovcar.jpg"));
        // a namesake: the island's lead image is a map, the river's photo is not Madeira
        let v = json!({"query": {"pages": [page(1, "Мадеира", Some("Madeira_map.svg")), page(2, "Мадеира (река)", Some("Rio_Madeira.jpg"))]}});
        assert_eq!(pick_wiki(&v, "MADEIRA"), None);
        // the place inside a longer query
        let v = json!({"query": {"pages": [page(1, "Фрушка гора", Some("Fruska.jpg"))]}});
        assert!(pick_wiki(&v, "HIKE & WINE FRUŠKA GORA vol.").is_some());
        // Iceland's own article has only its flag; an island in Massachusetts is not Iceland
        let v = json!({"query": {"pages": [page(1, "Исланд", Some("Flag_of_Iceland.svg")), page(4, "Monomoscoy Island, Massachusetts", Some("Monomoscoy_Island,_Mashpee_MA.jpg"))]}});
        assert_eq!(pick_wiki(&v, "Island"), None);
        // the mountain, not the mine of the same name
        let v = json!({"query": {"pages": [page(1, "Рудник", Some("Rudnik_Rembas_Vodna2.JPG")), page(3, "Рудник (планина)", Some("Rudnik-javor.jpg"))]}});
        assert_eq!(pick_wiki(&v, "Rudnik").unwrap().src, "https://thumb/Rudnik-javor.jpg");
        // lead images of an airport, a spa or a culture house are not the landscape
        let v = json!({"query": {"pages": [page(1, "Кефалонија", Some("GR_Kefalonia.PNG")), page(5, "Аеродром Кефалонија", Some("Kefalonia_airport_02.jpg"))]}});
        assert_eq!(pick_wiki(&v, "Kefalonija"), None);
        let v = json!({"query": {"pages": [page(1, "Сувобор", Some("Banja_Vrujci.jpg"))]}});
        assert_eq!(pick_wiki(&v, "Suvobor"), None);
        let v = json!({"query": {"pages": [page(1, "Хомоље", Some("Дом_културе_у_Жагубици.JPG"))]}});
        assert_eq!(pick_wiki(&v, "Homolje"), None);
        // …unless the place is one
        let v = json!({"query": {"pages": [page(1, "Овчар Бања", Some("Ovčar_Banja_41.jpg"))]}});
        assert!(pick_wiki(&v, "Ovčar banja").is_some());
    }

    #[test]
    fn commons_file_must_name_the_place() {
        let v = json!({"query": {"pages": [
            {"index": 1, "title": "File:Amanita betulae.png", "imageinfo": [{"thumburl": "https://t/a.png"}]},
            {"index": 2, "title": "File:Lukin kamen 02.jpg", "imageinfo": [{"thumburl": "https://t/l.jpg"}]}]}});
        assert_eq!(pick_commons(&v, "Lukin kamen").unwrap().src, "https://t/l.jpg");
        assert_eq!(pick_commons(&v, "Taorska vrela"), None);
    }
}

/// `cargo test --lib live_photos -- --ignored --nocapture` looks up real places and prints what each gets.
#[cfg(test)]
#[test]
#[ignore]
fn live_photos() {
    let places = std::env::var("PLACES").unwrap_or_else(|_| "Rtanj,Rudnik,Island".into());
    let client = crate::sources::client();
    for q in places.split(',') {
        let found = tauri::async_runtime::block_on(lookup(&client, q));
        println!("{q:24} {:?}", found.map(|p| p.map(|p| p.page)));
        std::thread::sleep(PACE);
    }
}
