//! Finds event dates in free text written by Serbian clubs: "12. 12. 2026.", "26. i 27.12.2026",
//! "11. – 16.02.2027.", "14-15. decembar", "Nedelja, 13. decembar 2026.", "5 Dec", Cyrillic months.

use chrono::{Datelike, Duration, NaiveDate};
use regex::Regex;
use std::sync::LazyLock;

const SEP: &str = r"\s*(?:-|–|—|\bi\b|\bdo\b)\s*";

static RANGE_NUM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b(\d{{1,2}})\.?\s?(?:(\d{{1,2}})\.?\s?)?(?:(\d{{4}})\.?)?{SEP}(\d{{1,2}})\.\s?(\d{{1,2}})\.?(?:\s?(\d{{4}}))?"
    ))
    .unwrap()
});
static RANGE_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b(\d{{1,2}})\.?\s*(?:(\p{{L}}{{3,}})\.?\s*)?{SEP}(\d{{1,2}})\.?\s*(\p{{L}}{{3,}})\.?,?\s*(\d{{4}})?"
    ))
    .unwrap()
});
static SINGLE_NUM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d{1,2})\.\s?(\d{1,2})\.(?:\s?(\d{4}))?").unwrap());
static SINGLE_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(\d{1,2})\.?\s*(\p{L}{3,})\.?,?\s*(\d{4})?").unwrap());

const MONTHS: [(&str, u32); 26] = [
    ("jan", 1), ("feb", 2), ("mar", 3), ("apr", 4), ("maj", 5), ("may", 5), ("jun", 6),
    ("jul", 7), ("avg", 8), ("aug", 8), ("sep", 9), ("okt", 10), ("oct", 10), ("nov", 11),
    ("dec", 12), ("јан", 1), ("феб", 2), ("мар", 3), ("апр", 4), ("мај", 5), ("јун", 6),
    ("јул", 7), ("авг", 8), ("сеп", 9), ("окт", 10), ("нов", 11),
];

fn month_of(word: &str) -> Option<u32> {
    let w = word.to_lowercase();
    if w.chars().count() > 9 {
        return None;
    }
    if w.starts_with("дец") {
        return Some(12);
    }
    MONTHS.iter().find(|(p, _)| w.starts_with(p)).map(|(_, m)| *m)
}

/// A date without a year is the next occurrence, allowing one week of lag behind `reference`.
fn resolve(y: Option<i32>, m: u32, d: u32, reference: NaiveDate) -> Option<NaiveDate> {
    if let Some(y) = y {
        return (2000..2100).contains(&y).then(|| NaiveDate::from_ymd_opt(y, m, d)).flatten();
    }
    let this_year = NaiveDate::from_ymd_opt(reference.year(), m, d)?;
    if this_year < reference - Duration::days(7) {
        NaiveDate::from_ymd_opt(reference.year() + 1, m, d)
    } else {
        Some(this_year)
    }
}

fn range(
    d1: u32, m1: Option<u32>, y1: Option<i32>, d2: u32, m2: u32, y2: Option<i32>, reference: NaiveDate,
) -> Option<(NaiveDate, NaiveDate)> {
    let end = resolve(y2, m2, d2, reference)?;
    let m1 = m1.unwrap_or(m2);
    let y1 = y1.unwrap_or(if m1 > m2 { end.year() - 1 } else { end.year() });
    let start = NaiveDate::from_ymd_opt(y1, m1, d1)?;
    (start <= end && end - start <= Duration::days(45)).then_some((start, end))
}

type Hit = (usize, usize, NaiveDate, NaiveDate);

fn hits(text: &str, reference: NaiveDate) -> Vec<Hit> {
    let num = |c: &regex::Captures, i| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let year = |c: &regex::Captures, i| c.get(i).and_then(|m| m.as_str().parse::<i32>().ok());
    let mut out = Vec::new();
    let mut push = |m: regex::Match, r: Option<(NaiveDate, NaiveDate)>| {
        if let Some((s, e)) = r {
            out.push((m.start(), m.len(), s, e));
        }
    };
    for c in RANGE_NUM.captures_iter(text) {
        let r = range(num(&c, 1).unwrap(), num(&c, 2), year(&c, 3), num(&c, 4).unwrap(), num(&c, 5).unwrap(), year(&c, 6), reference);
        push(c.get(0).unwrap(), r);
    }
    for c in RANGE_WORD.captures_iter(text) {
        let m1 = match c.get(2) {
            Some(w) => match month_of(w.as_str()) {
                Some(m) => Some(m),
                None => continue,
            },
            None => None,
        };
        let r = month_of(&c[4]).and_then(|m2| range(num(&c, 1).unwrap(), m1, None, num(&c, 3).unwrap(), m2, year(&c, 5), reference));
        push(c.get(0).unwrap(), r);
    }
    for c in SINGLE_NUM.captures_iter(text) {
        let r = resolve(year(&c, 3), num(&c, 2).unwrap(), num(&c, 1).unwrap(), reference).map(|d| (d, d));
        push(c.get(0).unwrap(), r);
    }
    for c in SINGLE_WORD.captures_iter(text) {
        let r = month_of(&c[2]).and_then(|m| resolve(year(&c, 3), m, num(&c, 1).unwrap(), reference)).map(|d| (d, d));
        push(c.get(0).unwrap(), r);
    }
    // earliest first; at the same position the longest (most complete) match wins
    out.sort_by_key(|&(pos, len, ..)| (pos, std::cmp::Reverse(len)));
    out
}

/// Non-overlapping date mentions in reading order.
pub fn mentions(text: &str, reference: NaiveDate) -> Vec<(NaiveDate, NaiveDate)> {
    let mut taken_until = 0;
    hits(text, reference)
        .into_iter()
        .filter(|&(pos, len, ..)| {
            let free = pos >= taken_until;
            if free {
                taken_until = pos + len;
            }
            free
        })
        .map(|(_, _, s, e)| (s, e))
        .collect()
}

/// First date (or date range) mentioned in `text`.
pub fn find(text: &str, reference: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    mentions(text, reference).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    #[allow(non_snake_case)]
    fn REF() -> NaiveDate {
        d(2026, 11, 30)
    }

    #[track_caller]
    fn check(text: &str, start: NaiveDate, end: NaiveDate) {
        assert_eq!(find(text, REF()), Some((start, end)), "{text}");
    }

    #[test]
    fn numeric_single() {
        check("КОСМАЈ-576м 5. 12. 2026. Veroljub", d(2026, 12, 5), d(2026, 12, 5));
        check("Datum 09.12.2026. Pogledaj više", d(2026, 12, 9), d(2026, 12, 9));
        check("alt 05.12.2026 5 Dec", d(2026, 12, 5), d(2026, 12, 5));
    }

    #[test]
    fn numeric_ranges() {
        check("ЗЛАТИБОР 5. 12.  - 6. 12. 2026.", d(2026, 12, 5), d(2026, 12, 6));
        check("PK Železničar Niš 26. i 27.12.2026, za svoje", d(2026, 12, 26), d(2026, 12, 27));
        check("Sretenje na Karavankama 11. – 16.02.2027.", d(2027, 2, 11), d(2027, 2, 16));
        check("01.12 - 14.12.2026", d(2026, 12, 1), d(2026, 12, 14));
        check("Nova godina 30.12. - 2.1.2027.", d(2026, 12, 30), d(2027, 1, 2));
    }

    #[test]
    fn month_names() {
        check("📅 Nedelja, 13. decembar 2026. 📍 Sićevo", d(2026, 12, 13), d(2026, 12, 13));
        check("Rajac 26–27. septembar 2027.", d(2027, 9, 26), d(2027, 9, 27));
        check("vikend 14-15. decembra", d(2026, 12, 14), d(2026, 12, 15));
        check("Maljenski marš 19 Dec 4 / 10", d(2026, 12, 19), d(2026, 12, 19));
        check("поход 7. јануара", d(2027, 1, 7), d(2027, 1, 7));
        check("30. novembar - 2. decembar", d(2026, 11, 30), d(2026, 12, 2));
    }

    #[test]
    fn year_inference_rolls_forward() {
        check("10. januar", d(2027, 1, 10), d(2027, 1, 10));
        check("25.11.", d(2026, 11, 25), d(2026, 11, 25)); // within a week of lag: same year
    }

    #[test]
    fn ignores_non_dates() {
        for t in ["Veliki Šturac 1132mnv", "Okupljanje: 07:30 kod DIS-a", "Vodič 064/1234567", "version 1.22.1", "6 / 10", "10 km, 15 min"] {
            assert_eq!(find(t, REF()), None, "{t}");
        }
    }

    #[test]
    fn counts_mentions() {
        assert_eq!(mentions("Tura 5. 12.  - 6. 12. 2026. i 1. novembra", REF()).len(), 2);
    }
}
