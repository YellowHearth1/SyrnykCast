//! Whether the server's computer knows the right time.
//!
//! A home computer with a worn-out battery on its board, another system beside that keeps the clock
//! in local time, or a system that does not take the time from the internet shows the wrong hour, and
//! nothing says so: right codes of the second factor do not fit, a timeout ends at the wrong moment
//! and the schedule is off. Every answer on the web carries the time, so the daily question about a
//! new version ([`crate::releases`]) compares the clock too, without one more request.

use crate::app::App;
use reqwest::header::{DATE, HeaderMap};
use serde::Serialize;
use std::error::Error;
use std::sync::{Mutex, PoisonError};
use syrnyk_core::kyiv_time::days_from_civil;

/// A code of the second factor fits within half a minute, so a clock further off is wrong. The
/// answer itself may take a few seconds to come.
const WRONG_FROM_S: i64 = 30;

/// How far the clock was from the right time when it was last compared; `None` before that.
#[derive(Debug, Default)]
pub struct Clock(Mutex<Option<Reading>>);

/// One comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Reading {
    /// Seconds the clock is ahead, negative when it is behind. `None` when it is so far off that
    /// the certificates of other sites do not fit its date.
    pub off_s: Option<i64>,
}

impl Reading {
    /// Whether the clock has to be set.
    #[must_use]
    pub fn is_wrong(self) -> bool {
        self.off_s
            .is_none_or(|off| !(-WRONG_FROM_S..=WRONG_FROM_S).contains(&off))
    }

    /// What is wrong with the clock, for the owner.
    fn words(self) -> String {
        let Some(off) = self.off_s else {
            return "показує зовсім не той час".to_owned();
        };
        let way = if off < 0 {
            "відстає"
        } else {
            "поспішає"
        };
        let minutes = off.unsigned_abs() / 60;
        let (days, hours) = (minutes / 1440, minutes / 60);
        let length = match minutes {
            0 => format!("{} с", off.unsigned_abs()),
            1..60 => format!("{minutes} хв"),
            60..2880 => format!("{hours} год {} хв", minutes % 60),
            _ => format!("{days} дн."),
        };
        format!("{way} на {length}")
    }
}

/// Compares the clock with the time in another server's answer.
pub fn compare(app: &App, answer: &HeaderMap) {
    let date = answer.get(DATE).and_then(|value| value.to_str().ok());
    if let Some(right_s) = date.and_then(unix_seconds) {
        let off_s = syrnyk_bridge::now_ms().div_euclid(1_000) - right_s;
        note(app, Reading { off_s: Some(off_s) });
    }
}

/// A request that failed because the other site's certificate is not valid on the clock's date
/// says the same: GitHub does not let its certificates run out.
pub fn blame(app: &App, error: &reqwest::Error) {
    if certificate_does_not_fit_the_date(error) {
        note(app, Reading { off_s: None });
    }
}

fn note(app: &App, reading: Reading) {
    if reading.is_wrong() {
        tracing::warn!(
            off_s = reading.off_s,
            "the computer's clock shows the wrong time: turn on time from the internet"
        );
    }
    let mut last = app
        .health
        .clock
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    *last = Some(reading);
}

/// The last comparison, if there was one.
#[must_use]
pub fn last(app: &App) -> Option<Reading> {
    *app.health
        .clock
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Whether the clock is known to be wrong.
#[must_use]
pub fn is_wrong(app: &App) -> bool {
    last(app).is_some_and(Reading::is_wrong)
}

/// Added to «the code does not fit» when the server's own clock is to blame; empty otherwise.
#[must_use]
pub fn why_codes_do_not_fit(app: &App) -> String {
    last(app).filter(|reading| reading.is_wrong()).map_or_else(String::new, |reading| {
        format!(
            " Годинник комп'ютера сервера {}, тож і правильні коди не підходять: увімкніть на ньому час з інтернету.",
            reading.words()
        )
    })
}

fn certificate_does_not_fit_the_date(error: &(dyn Error + 'static)) -> bool {
    let mut next = Some(error);
    while let Some(error) = next {
        let text = error.to_string();
        if text.contains("certificate not valid yet") || text.contains("certificate expired") {
            return true;
        }
        next = error.source();
    }
    false
}

/// `Sat, 02 Jan 2027 08:49:37 GMT`, the one way servers write the time, as Unix seconds.
fn unix_seconds(date: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut words = date.strip_suffix(" GMT")?.split(' ').skip(1);
    let day: i64 = words.next()?.parse().ok()?;
    let name = words.next()?;
    let month = i64::try_from(MONTHS.iter().position(|month| *month == name)?).ok()? + 1;
    let year: i64 = words.next()?.parse().ok()?;
    let mut time = words.next()?.split(':').map(str::parse::<i64>);
    let mut part = |most: i64| time.next()?.ok().filter(|part| (0..=most).contains(part));
    let (hours, minutes, seconds) = (part(23)?, part(59)?, part(60)?);
    if !(1..=31).contains(&day) || !(1970..=9999).contains(&year) {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hours * 3_600 + minutes * 60 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_of_an_answer_is_read() {
        assert_eq!(
            unix_seconds("Sun, 06 Nov 1994 08:49:37 GMT"),
            Some(784_111_777)
        );
        assert_eq!(unix_seconds("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        for odd in [
            "",
            "Sun, 06 Nov 1994 08:49:37",
            "Sunday, 06-Nov-94 08:49:37 GMT",
            "Sun, 06 Nov 1994 25:49:37 GMT",
            "Sun, 99 Nov 1994 08:49:37 GMT",
            "Sun, 06 Nov 99999999999 08:49:37 GMT",
        ] {
            assert_eq!(unix_seconds(odd), None, "{odd}");
        }
    }

    #[test]
    fn the_owner_reads_how_far_the_clock_is_off() {
        for (off, wrong, words) in [
            (-30, false, "відстає на 30 с"),
            (45, true, "поспішає на 45 с"),
            (-7_500, true, "відстає на 2 год 5 хв"),
            (200, true, "поспішає на 3 хв"),
            (-400 * 86_400, true, "відстає на 400 дн."),
        ] {
            let reading = Reading { off_s: Some(off) };
            assert_eq!(
                (reading.is_wrong(), reading.words().as_str()),
                (wrong, words)
            );
        }
        assert!(Reading { off_s: None }.is_wrong());
    }

    #[test]
    fn a_certificate_from_the_future_or_the_past_blames_the_clock() {
        #[derive(Debug, thiserror::Error)]
        #[error("error sending request")]
        struct Outer(#[source] std::io::Error);
        let failed = |why: &str| Outer(std::io::Error::other(why.to_owned()));
        assert!(certificate_does_not_fit_the_date(&failed(
            "invalid peer certificate: certificate not valid yet: verification time 1577836800 (UNIX)"
        )));
        assert!(certificate_does_not_fit_the_date(&failed(
            "invalid peer certificate: certificate expired: verification time 2208988800 (UNIX)"
        )));
        assert!(!certificate_does_not_fit_the_date(&failed(
            "invalid peer certificate: UnknownIssuer"
        )));
    }
}
