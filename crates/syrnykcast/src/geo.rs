//! Where a visitor is, from a local copy of DB-IP's free country database (В-659, В-664).
//!
//! The site downloads DB-IP's «IP to Country Lite» once a month (licence CC BY 4.0: pages that show
//! a result link to db-ip.com). That download is the only outside request here and carries nothing
//! about visitors. Only the ranges of refused countries are kept in memory, so the server cannot
//! tell where anyone else comes from, and nothing about visitors is written anywhere.
//!
//! A refused visitor gets a random pass code in a cookie of this site. The owner or an admin may
//! add that code to «Дозволені» (`country_allowlist`); with it the visitor passes the country
//! refusal. The site stores only the codes an admin added.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
use rusqlite::OptionalExtension;
use serde::Serialize;

use crate::app::App;

/// Where DB-IP publishes the monthly files, checked on 5 December 2026.
pub const DBIP_BASE: &str = "https://download.db-ip.com/free/";
/// Cookie that carries the pass code of a refused visitor.
pub const PASS_COOKIE: &str = "sc_country_pass";
/// How long the pass code is kept by the browser (browsers cap cookies at about 400 days).
pub const PASS_MAX_AGE_SECONDS: i64 = 400 * 24 * 60 * 60;
/// A copy older than this is replaced. DB-IP publishes a new one on the first day of a month.
const MAX_AGE: Duration = Duration::from_secs(32 * 24 * 60 * 60);
/// Wait before the first download: a starting site answers at once, and short runs (a quick look
/// at the settings, tests) fetch nothing.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);
/// How often the server looks at the age of its copy, and retries after a failed download.
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// Time allowed for one download; the file is about 4.5 MB.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// Largest compressed download accepted.
const MAX_DOWNLOAD_BYTES: usize = 64 * 1024 * 1024;
/// Largest uncompressed file read; the real one has about 30 MB.
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Letters of a pass code: Crockford's base 32, without I, L, O and U, which are easy to misread.
const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Letters in a pass code, shown in groups of four.
const CODE_LENGTH: usize = 12;

/// Why the country database could not be read or updated.
#[derive(Debug, thiserror::Error)]
pub enum GeoError {
    /// Reading or writing the file failed.
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
    /// The download failed.
    #[error("download: {0}")]
    Http(#[from] reqwest::Error),
    /// DB-IP answered with an error status.
    #[error("DB-IP answered {0}")]
    Status(u16),
    /// The download is larger than any real copy.
    #[error("the download is too large")]
    TooLarge,
    /// The file has no address ranges.
    #[error("the file has no address ranges")]
    Empty,
    /// A background thread stopped.
    #[error("a background task failed")]
    Task,
}

/// Address ranges of refused countries, sorted by their first address.
#[derive(Debug, Default)]
pub struct CountryRanges {
    v4: Vec<(u32, u32, [u8; 2])>,
    v6: Vec<(u128, u128, [u8; 2])>,
    /// Ranges of every country in the file, kept or not.
    rows: usize,
}

impl CountryRanges {
    /// Reads DB-IP's CSV (`first,last,country` per line) and keeps the ranges of `keep`.
    ///
    /// # Errors
    /// Fails when the text cannot be read or holds no address range at all.
    pub fn parse(reader: impl BufRead, keep: &[String]) -> Result<Self, GeoError> {
        let keep: Vec<[u8; 2]> = keep.iter().filter_map(|code| country_code(code)).collect();
        let mut ranges = Self::default();
        for line in reader.lines() {
            let line = line?;
            let mut fields = line.split(',').map(|field| field.trim().trim_matches('"'));
            let (Some(first), Some(last), Some(country)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let (Ok(first), Ok(last)) = (first.parse::<IpAddr>(), last.parse::<IpAddr>()) else {
                continue;
            };
            ranges.rows += 1;
            let Some(country) = country_code(country).filter(|code| keep.contains(code)) else {
                continue;
            };
            match (first, last) {
                (IpAddr::V4(first), IpAddr::V4(last)) if first <= last => {
                    ranges.v4.push((first.into(), last.into(), country));
                }
                (IpAddr::V6(first), IpAddr::V6(last)) if first <= last => {
                    ranges.v6.push((first.into(), last.into(), country));
                }
                _ => {}
            }
        }
        if ranges.rows == 0 {
            return Err(GeoError::Empty);
        }
        ranges.v4.sort_unstable();
        ranges.v6.sort_unstable();
        Ok(ranges)
    }

    /// The refused country this address belongs to, if any.
    #[must_use]
    pub fn country(&self, ip: IpAddr) -> Option<[u8; 2]> {
        match ip.to_canonical() {
            IpAddr::V4(ip) => find(&self.v4, u32::from(ip)),
            IpAddr::V6(ip) => find(&self.v6, u128::from(ip)),
        }
    }

    /// Ranges kept in memory.
    #[must_use]
    pub fn kept(&self) -> usize {
        self.v4.len() + self.v6.len()
    }
}

fn find<T: Ord + Copy>(ranges: &[(T, T, [u8; 2])], ip: T) -> Option<[u8; 2]> {
    let after = ranges.partition_point(|(first, _, _)| *first <= ip);
    let (_, last, country) = ranges.get(after.checked_sub(1)?)?;
    (ip <= *last).then_some(*country)
}

/// A two-letter country code in capitals, or `None` for anything else.
#[must_use]
pub fn country_code(text: &str) -> Option<[u8; 2]> {
    match text.trim().as_bytes() {
        [first, second] if first.is_ascii_alphabetic() && second.is_ascii_alphabetic() => {
            Some([first.to_ascii_uppercase(), second.to_ascii_uppercase()])
        }
        _ => None,
    }
}

/// How the copy of the database stands, for the studio's check.
#[derive(Debug, Clone, Default, Serialize)]
pub struct GeoStatus {
    /// When the copy in use was written, Unix milliseconds.
    pub updated_at: Option<i64>,
    /// Ranges of every country in that copy.
    pub rows: usize,
    /// Ranges of refused countries kept in memory.
    pub kept: usize,
    /// The last failure, if the last attempt failed.
    pub error: Option<String>,
}

/// The loaded ranges and how they were obtained.
#[derive(Debug, Default)]
pub struct GeoState {
    ranges: RwLock<Option<Arc<CountryRanges>>>,
    status: Mutex<GeoStatus>,
}

impl GeoState {
    /// The refused country of this address, when the database is loaded and names one.
    #[must_use]
    pub fn country(&self, ip: IpAddr) -> Option<[u8; 2]> {
        self.ranges
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|ranges| ranges.country(ip))
    }

    /// How the copy of the database stands.
    #[must_use]
    pub fn status(&self) -> GeoStatus {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn install(&self, ranges: CountryRanges, written: SystemTime) {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        *status = GeoStatus {
            updated_at: unix_ms(written),
            rows: ranges.rows,
            kept: ranges.kept(),
            error: None,
        };
        *self.ranges.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(ranges));
    }

    fn record_error(&self, error: &GeoError) {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .error = Some(error.to_string());
    }
}

fn unix_ms(time: SystemTime) -> Option<i64> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

/// Where the copy of the database is kept.
#[must_use]
pub fn database_path(data_dir: &Path) -> PathBuf {
    data_dir.join("geo").join("dbip-country-lite.csv.gz")
}

fn parse_gzip(reader: impl Read, keep: &[String]) -> Result<CountryRanges, GeoError> {
    CountryRanges::parse(
        BufReader::new(GzDecoder::new(reader).take(MAX_FILE_BYTES)),
        keep,
    )
}

/// Reads the copy on disk into memory.
///
/// # Errors
/// Fails when there is no copy or it cannot be read.
pub async fn load(app: &App) -> Result<(), GeoError> {
    let path = database_path(&app.config.data_dir);
    let keep = app.config.geo.blocked.clone();
    let (ranges, written) = tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(&path)?;
        let written = file.metadata()?.modified()?;
        Ok::<_, GeoError>((parse_gzip(file, &keep)?, written))
    })
    .await
    .map_err(|_| GeoError::Task)??;
    app.geo.install(ranges, written);
    Ok(())
}

/// Downloads this month's copy from DB-IP (last month's in the first days of a month, before the
/// new one is out), checks that it reads, replaces the copy on disk and loads it.
///
/// # Errors
/// Fails when neither file could be downloaded and read; the old copy then stays in use.
pub async fn download(app: &App) -> Result<(), GeoError> {
    let result = download_inner(app).await;
    if let Err(error) = &result {
        app.geo.record_error(error);
    }
    result
}

async fn download_inner(app: &App) -> Result<(), GeoError> {
    let (year, month) = year_month(SystemTime::now());
    let previous = if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    };
    let mut failure = GeoError::Empty;
    for (year, month) in [(year, month), previous] {
        let url = format!(
            "{}dbip-country-lite-{year:04}-{month:02}.csv.gz",
            app.endpoints.dbip
        );
        match fetch(app, &url).await {
            Ok(bytes) => return store(app, bytes).await,
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

async fn fetch(app: &App, url: &str) -> Result<Vec<u8>, GeoError> {
    let mut response = app.http.get(url).timeout(DOWNLOAD_TIMEOUT).send().await?;
    if !response.status().is_success() {
        return Err(GeoError::Status(response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > MAX_DOWNLOAD_BYTES {
            return Err(GeoError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn store(app: &App, bytes: Vec<u8>) -> Result<(), GeoError> {
    let path = database_path(&app.config.data_dir);
    let keep = app.config.geo.blocked.clone();
    let suffix = crate::crypto::random_id().map_err(|_| GeoError::Task)?;
    let (ranges, written) = tokio::task::spawn_blocking(move || {
        let ranges = parse_gzip(bytes.as_slice(), &keep)?;
        let folder = path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(folder)?;
        let partial = folder.join(format!(".download-{suffix}"));
        let mut file = std::fs::File::create(&partial)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&partial, &path)?;
        Ok::<_, GeoError>((ranges, SystemTime::now()))
    })
    .await
    .map_err(|_| GeoError::Task)??;
    app.geo.install(ranges, written);
    Ok(())
}

/// Year and month in UTC.
fn year_month(time: SystemTime) -> (i64, u32) {
    let days = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() / 86_400);
    // Howard Hinnant's civil-from-days, for days since 1970-01-01.
    let z = i64::try_from(days).unwrap_or(0) + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, u32::try_from(month).unwrap_or(1))
}

fn copy_is_old(app: &App) -> bool {
    std::fs::metadata(database_path(&app.config.data_dir))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|written| SystemTime::now().duration_since(written).ok())
        .is_none_or(|age| age > MAX_AGE)
}

/// Loads the copy on disk and keeps it fresh for as long as the server runs.
pub async fn run(app: Arc<App>) {
    if app.config.geo.blocked.is_empty() {
        return;
    }
    match load(&app).await {
        Ok(()) => {}
        Err(GeoError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(%error, "the country database could not be read");
            app.geo.record_error(&error);
        }
    }
    if !app.config.geo.update_database {
        return;
    }
    tokio::time::sleep(FIRST_CHECK_DELAY).await;
    let mut tick = tokio::time::interval(CHECK_INTERVAL);
    loop {
        tick.tick().await;
        if copy_is_old(&app)
            && let Err(error) = download(&app).await
        {
            tracing::warn!(%error, "the country database could not be updated");
        }
    }
}

/// A new random pass code, shown as `XXXX-XXXX-XXXX`.
///
/// # Errors
/// Fails when the system has no randomness to give.
pub fn new_pass_code() -> Result<String, getrandom::Error> {
    let mut bytes = [0_u8; CODE_LENGTH];
    getrandom::fill(&mut bytes)?;
    // 256 is a multiple of 32, so every letter is equally likely.
    let letters: String = bytes
        .iter()
        .map(|byte| char::from(CODE_ALPHABET[usize::from(byte % 32)]))
        .collect();
    Ok(format_code(&letters))
}

fn format_code(letters: &str) -> String {
    letters
        .as_bytes()
        .chunks(4)
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// A pass code as typed or pasted by a person — any case, with or without dashes and spaces, with
/// O, I and L for 0, 1 and 1 — in its shown form, or `None` when it is not a pass code.
#[must_use]
pub fn clean_code(text: &str) -> Option<String> {
    let letters: String = text
        .chars()
        .filter(|letter| !matches!(letter, '-' | ' ' | '\t'))
        .map(|letter| match letter.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect();
    let valid = letters.len() == CODE_LENGTH
        && letters
            .bytes()
            .all(|letter| CODE_ALPHABET.contains(&letter));
    valid.then(|| format_code(&letters))
}

/// Whether the owner or an admin added this pass code to «Дозволені».
///
/// # Errors
/// Fails when the database cannot be read.
pub async fn is_allowed(app: &App, code: &str) -> Result<bool, crate::db::DbError> {
    let code = code.to_owned();
    app.db
        .run(move |db| {
            db.query_row(
                "SELECT 1 FROM country_allowlist WHERE code = ?1",
                [code],
                |_| Ok(()),
            )
            .optional()
        })
        .await
        .map(|found| found.is_some())
}

/// Names of a refused country on its refusal page, in English and Ukrainian (В-662).
#[must_use]
pub fn country_names(country: [u8; 2]) -> (String, String) {
    match &country {
        b"RU" => ("muscovy".to_owned(), "московія".to_owned()),
        b"IR" => ("Iran".to_owned(), "Іран".to_owned()),
        other => {
            let code = String::from_utf8_lossy(other).into_owned();
            (code.clone(), code)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const SAMPLE: &str = "0.0.0.0,0.255.255.255,ZZ\n\
        198.51.100.0,198.51.100.255,UA\n\
        203.0.113.0,203.0.113.127,RU\n\
        \"203.0.113.128\",\"203.0.113.255\",\"ru\"\n\
        2001:db8:1::,2001:db8:1:ffff:ffff:ffff:ffff:ffff,RU\n\
        not,a,range\n";

    fn ranges() -> CountryRanges {
        CountryRanges::parse(SAMPLE.as_bytes(), &["RU".to_owned()]).unwrap()
    }

    #[test]
    fn only_refused_countries_are_kept_and_found() {
        let ranges = ranges();
        assert_eq!(ranges.rows, 5);
        assert_eq!(ranges.kept(), 3);
        for ip in [
            "203.0.113.0",
            "203.0.113.200",
            "203.0.113.255",
            "2001:db8:1::5",
        ] {
            assert_eq!(ranges.country(ip.parse().unwrap()), Some(*b"RU"), "{ip}");
        }
        // Another country, an address between ranges and one past the last range.
        for ip in [
            "198.51.100.7",
            "192.0.2.1",
            "2001:db8:2::1",
            "255.255.255.255",
        ] {
            assert_eq!(ranges.country(ip.parse().unwrap()), None, "{ip}");
        }
    }

    #[test]
    fn an_ipv4_address_written_as_ipv6_is_found() {
        assert_eq!(
            ranges().country("::ffff:203.0.113.9".parse().unwrap()),
            Some(*b"RU")
        );
    }

    #[test]
    fn a_file_without_ranges_is_refused() {
        assert!(matches!(
            CountryRanges::parse("<html>error</html>\n".as_bytes(), &["RU".to_owned()]),
            Err(GeoError::Empty)
        ));
    }

    #[test]
    fn pass_codes_are_random_and_survive_retyping() {
        let code = new_pass_code().unwrap();
        assert_eq!(code.len(), 14);
        assert_ne!(code, new_pass_code().unwrap());
        assert_eq!(clean_code(&code).as_deref(), Some(code.as_str()));
        let retyped = code.to_lowercase().replace('-', " ");
        assert_eq!(clean_code(&retyped).as_deref(), Some(code.as_str()));
        assert_eq!(
            clean_code("oil0-abcd-efgh").as_deref(),
            Some("0110-ABCD-EFGH")
        );
        for bad in [
            "",
            "ABCD-EFGH",
            "ABCD-EFGH-JKMN-P",
            "ABCD-EFGH-JKM<",
            "ABCD-EFGH-JKMU",
        ] {
            assert_eq!(clean_code(bad), None, "{bad}");
        }
    }

    #[test]
    fn months_are_counted_in_utc() {
        let at = |seconds: u64| UNIX_EPOCH + Duration::from_secs(seconds);
        assert_eq!(year_month(at(0)), (1970, 1));
        // 2026-12-05T12:00:00Z and 2024-02-29T23:59:59Z.
        assert_eq!(year_month(at(1_796_472_000)), (2026, 12));
        assert_eq!(year_month(at(1_709_251_199)), (2024, 2));
    }
}
