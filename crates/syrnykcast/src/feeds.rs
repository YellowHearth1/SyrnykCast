//! RSS and Atom feeds of broadcasts.

use crate::app::{App, AppError};
use crate::settings::SiteSettings;
use quick_xml::escape::escape;

/// Items in a feed.
const FEED_ITEMS: u32 = 50;

/// One broadcast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedItem {
    /// Id.
    pub id: String,
    /// Title.
    pub title: String,
    /// Game.
    pub game: String,
    /// Start, Unix milliseconds.
    pub started_at: i64,
}

fn civil_from_ms(ms: i64) -> (i64, i64, i64, i64, i64, i64, i64) {
    let seconds = ms.div_euclid(1_000);
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // Howard Hinnant's civil-from-days algorithm.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let weekday = (days + 4).rem_euclid(7);
    (
        year,
        month,
        day,
        rest / 3_600,
        rest / 60 % 60,
        rest % 60,
        weekday,
    )
}

/// Formats a time as RFC 3339 in UTC.
#[must_use]
pub fn rfc3339(ms: i64) -> String {
    let (year, month, day, hour, minute, second, _) = civil_from_ms(ms);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Formats a time as RFC 2822 in UTC.
#[must_use]
pub fn rfc2822(ms: i64) -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (year, month, day, hour, minute, second, weekday) = civil_from_ms(ms);
    let weekday = DAYS[usize::try_from(weekday).unwrap_or(0) % 7];
    let month = MONTHS[usize::try_from(month - 1).unwrap_or(0) % 12];
    format!("{weekday}, {day:02} {month} {year} {hour:02}:{minute:02}:{second:02} +0000")
}

fn item_title(item: &FeedItem) -> String {
    if item.game.is_empty() {
        item.title.clone()
    } else {
        format!("{} — {}", item.title, item.game)
    }
}

/// Builds an RSS 2.0 document.
#[must_use]
pub fn rss(site: &SiteSettings, base: &str, items: &[FeedItem]) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\"><channel><title>{}</title><link>{}/</link><description>{}</description><language>uk</language>",
        escape(site.site_name.as_str()),
        escape(base),
        escape(site.tagline.as_str()),
    );
    for item in items {
        out.push_str(&format!(
            "<item><title>{}</title><link>{base}/</link><guid isPermaLink=\"false\">{}</guid><pubDate>{}</pubDate></item>",
            escape(item_title(item).as_str()),
            escape(item.id.as_str()),
            rfc2822(item.started_at),
            base = escape(base),
        ));
    }
    out.push_str("</channel></rss>\n");
    out
}

/// Builds an Atom document.
#[must_use]
pub fn atom(site: &SiteSettings, base: &str, items: &[FeedItem], now_ms: i64) -> String {
    let updated = items.first().map_or(now_ms, |item| item.started_at);
    let safe_base = escape(base);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\" xml:lang=\"uk\"><title>{}</title><id>{safe_base}/</id><link href=\"{safe_base}/\"/><link rel=\"self\" href=\"{safe_base}/feed.atom\"/><updated>{}</updated><author><name>{}</name></author>",
        escape(site.site_name.as_str()),
        rfc3339(updated),
        escape(site.site_name.as_str()),
    );
    for item in items {
        out.push_str(&format!(
            "<entry><title>{}</title><id>{safe_base}/stream/{}</id><link href=\"{safe_base}/\"/><updated>{}</updated></entry>",
            escape(item_title(item).as_str()),
            escape(item.id.as_str()),
            rfc3339(item.started_at),
        ));
    }
    out.push_str("</feed>\n");
    out
}

/// How long the announced broadcast takes up in a calendar: the owner names only its beginning.
const CALENDAR_HOURS: u32 = 2;

/// Adds one line of a calendar (RFC 5545): the text escaped, and cut into pieces of at most 75
/// bytes, as the format asks, never inside a letter.
fn calendar_line(out: &mut String, name: &str, text: &str) {
    let mut length = name.len() + 1;
    out.push_str(name);
    out.push(':');
    let mut put = |piece: &str| {
        for letter in piece.chars() {
            if length + letter.len_utf8() > 75 {
                out.push_str("\r\n ");
                length = 1;
            }
            out.push(letter);
            length += letter.len_utf8();
        }
    };
    for letter in text.chars() {
        match letter {
            '\\' => put("\\\\"),
            ';' => put("\\;"),
            ',' => put("\\,"),
            '\n' => put("\\n"),
            letter if letter.is_control() => {}
            letter => put(letter.encode_utf8(&mut [0; 4])),
        }
    }
    out.push_str("\r\n");
}

/// The announced broadcast as a calendar a phone can subscribe to; without an announced time it is
/// empty, and the next one appears there by itself.
#[must_use]
pub fn calendar(site: &SiteSettings, base: &str, now_ms: i64) -> String {
    let moment = |ms: i64| rfc3339(ms).replace(['-', ':'], "");
    let mut out = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//SyrnykCast//UK\r\nCALSCALE:GREGORIAN\r\n\
         METHOD:PUBLISH\r\nREFRESH-INTERVAL;VALUE=DURATION:PT1H\r\nX-PUBLISHED-TTL:PT1H\r\n",
    );
    calendar_line(&mut out, "X-WR-CALNAME", &site.site_name);
    if let Some(start) = site.next_stream_at_ms {
        let host = base.split("://").last().unwrap_or(base);
        out.push_str("BEGIN:VEVENT\r\n");
        // One lasting name: a moved broadcast moves in the calendar and does not double.
        calendar_line(&mut out, "UID", &format!("next-stream@{host}"));
        calendar_line(&mut out, "DTSTAMP", &moment(now_ms));
        calendar_line(&mut out, "DTSTART", &moment(start));
        calendar_line(&mut out, "DURATION", &format!("PT{CALENDAR_HOURS}H"));
        calendar_line(&mut out, "SUMMARY", &site.site_name);
        if !site.next_stream_note.is_empty() {
            calendar_line(&mut out, "DESCRIPTION", &site.next_stream_note);
        }
        // An address is not text: its commas and semicolons stay as they are.
        out.push_str(&format!("URL:{base}/\r\nEND:VEVENT\r\n"));
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

/// Recent broadcasts, newest first.
pub async fn recent_streams(app: &App) -> Result<Vec<FeedItem>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT id, title, game, started_at FROM streams ORDER BY started_at DESC LIMIT ?1",
            )?;
            let rows = statement.query_map([FEED_ITEMS], |row| {
                Ok(FeedItem {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    game: row.get(2)?,
                    started_at: row.get(3)?,
                })
            })?;
            rows.collect()
        })
        .await?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use quick_xml::Reader;
    use quick_xml::events::Event;

    fn items() -> Vec<FeedItem> {
        vec![FeedItem {
            id: "1".into(),
            title: "Етер <наживо> & чат".into(),
            game: "Hitman: Codename 47".into(),
            started_at: 1_794_996_433_000,
        }]
    }

    fn assert_well_formed(xml: &str) {
        let mut reader = Reader::from_str(xml);
        while reader.read_event().unwrap() != Event::Eof {}
    }

    #[test]
    fn dates_match_the_date_command() {
        // date -u -d @1794996433 +'%FT%TZ' and +'%a, %d %b %Y %T +0000'.
        assert_eq!(rfc3339(1_794_996_433_000), "2026-11-18T10:07:13Z");
        assert_eq!(
            rfc2822(1_794_996_433_000),
            "Wed, 18 Nov 2026 10:07:13 +0000"
        );
    }

    #[test]
    fn the_next_broadcast_goes_into_a_calendar() {
        let mut site = SiteSettings {
            site_name: "Кава; код, ігри".into(),
            next_stream_note:
                "Перший рядок\nдругий \\ третій, і ще довгий хвіст, щоб рядок не вміщався".into(),
            next_stream_at_ms: Some(1_794_996_433_000),
            ..SiteSettings::default()
        };
        let text = calendar(&site, "https://a.ua", 0);
        assert!(text.lines().all(|line| line.len() <= 75), "{text}");
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
        // Joined again, the way a calendar reads them.
        let whole = text.replace("\r\n ", "");
        for line in [
            "DTSTART:20261118T100713Z",
            "DTSTAMP:19700101T000000Z",
            "SUMMARY:Кава\\; код\\, ігри",
            "DESCRIPTION:Перший рядок\\nдругий \\\\ третій\\, і ще довгий хвіст\\, щоб рядок не вміщався",
            "URL:https://a.ua/",
        ] {
            assert!(
                whole.contains(&format!("\r\n{line}\r\n")),
                "{line}: {whole}"
            );
        }
        let host = "a.ua";
        assert!(whole.contains(&format!("\r\nUID:next-stream@{host}\r\n")));
        site.next_stream_at_ms = None;
        assert!(!calendar(&site, "https://a.ua", 0).contains("VEVENT"));
    }

    #[test]
    fn feeds_are_well_formed_and_escape_titles() {
        let site = SiteSettings {
            site_name: "Канал & <друзі>".into(),
            ..SiteSettings::default()
        };
        for xml in [
            rss(&site, "https://a.ua", &items()),
            atom(&site, "https://a.ua", &items(), 0),
        ] {
            assert_well_formed(&xml);
            assert!(xml.contains("&lt;наживо&gt;"));
            assert!(!xml.contains("<наживо>"));
        }
    }
}
