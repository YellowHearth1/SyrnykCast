//! Kyiv time without a time-zone library (a feature for Ukrainian streamers).
//!
//! The rule comes from the system's own time-zone database, the last line of
//! `/usr/share/zoneinfo/Europe/Kyiv`, for example `EET-2EEST,M3.5.0/3,M10.5.0/4`: two hours ahead of
//! UTC, and three in summer. The Verkhovna Rada voted to stop changing the clocks in 2024, but the
//! law had not come into force when this was written; if it does, the system's update changes that
//! line to plain `EET-2` and this code follows without a change. Ukraine changes the clocks on the
//! same days as the European Union, so a summer rule is read as the EU one. Without the file, the EU
//! rule is used.

/// Seconds in a day.
const DAY_S: i64 = 86_400;

/// The rule for Kyiv time now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KyivRule {
    /// Offset from UTC in winter, seconds.
    pub standard_s: i64,
    /// Whether the clocks go forward an hour in summer.
    pub summer_time: bool,
}

impl Default for KyivRule {
    fn default() -> Self {
        Self {
            standard_s: 2 * 3_600,
            summer_time: true,
        }
    }
}

/// Reads the rule from the last line of a TZif file; `None` when it is not there.
#[must_use]
pub fn rule_from_tzif(bytes: &[u8]) -> Option<KyivRule> {
    if !bytes.starts_with(b"TZif") {
        return None;
    }
    let text = std::str::from_utf8(bytes.get(bytes.len().saturating_sub(80)..)?).ok()?;
    let footer = text.trim_end_matches('\n').rsplit('\n').next()?.trim();
    rule_from_posix(footer)
}

/// Reads a POSIX TZ string such as `EET-2EEST,M3.5.0/3,M10.5.0/4` or `EET-2`.
#[must_use]
pub fn rule_from_posix(text: &str) -> Option<KyivRule> {
    let name_end = text.find(|c: char| c == '+' || c == '-' || c.is_ascii_digit())?;
    if name_end < 3 {
        return None;
    }
    let rest = &text[name_end..];
    let number_end = rest
        .find(|c: char| !(c == '+' || c == '-' || c.is_ascii_digit() || c == ':'))
        .unwrap_or(rest.len());
    let (sign, hours) = match rest[..number_end].split(':').next()? {
        number if number.starts_with('-') => (1, &number[1..]),
        number if number.starts_with('+') => (-1, &number[1..]),
        number => (-1, number),
    };
    // POSIX counts west of Greenwich as positive, so «-2» means two hours ahead of UTC.
    let hours: i64 = hours.parse().ok()?;
    Some(KyivRule {
        standard_s: sign * hours * 3_600,
        summer_time: number_end < rest.len(),
    })
}

/// Days since 1970-01-01 of a calendar date.
#[must_use]
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The calendar date of days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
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
    (year, month, day)
}

/// Unix seconds of the last Sunday of a month at 01:00 UTC, when the EU changes the clocks.
fn last_sunday_one_utc(year: i64, month: i64) -> i64 {
    let first_next = if month == 12 {
        days_from_civil(year + 1, 1, 1)
    } else {
        days_from_civil(year, month + 1, 1)
    };
    let last_day = first_next - 1;
    // 1970-01-01 was a Thursday: (days + 4) % 7 gives 0 for Sunday.
    let weekday = (last_day + 4).rem_euclid(7);
    (last_day - weekday) * DAY_S + 3_600
}

/// Offset of Kyiv time from UTC at `unix_s`, seconds.
#[must_use]
pub fn offset_at(rule: KyivRule, unix_s: i64) -> i64 {
    if !rule.summer_time {
        return rule.standard_s;
    }
    let (year, _, _) = civil_from_days(unix_s.div_euclid(DAY_S));
    let summer = (last_sunday_one_utc(year, 3)..last_sunday_one_utc(year, 10)).contains(&unix_s);
    rule.standard_s + if summer { 3_600 } else { 0 }
}

/// Kyiv local date and time at `unix_s`: (year, month, day, hour, minute).
#[must_use]
pub fn local(rule: KyivRule, unix_s: i64) -> (i64, i64, i64, i64, i64) {
    let local = unix_s + offset_at(rule, unix_s);
    let (year, month, day) = civil_from_days(local.div_euclid(DAY_S));
    let second_of_day = local.rem_euclid(DAY_S);
    (
        year,
        month,
        day,
        second_of_day / 3_600,
        second_of_day / 60 % 60,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_is_read_from_the_zone_files_last_line() {
        let mut file = b"TZif2\0\0\0 binary data \n".to_vec();
        file.extend_from_slice(b"\nEET-2EEST,M3.5.0/3,M10.5.0/4\n");
        assert_eq!(rule_from_tzif(&file), Some(KyivRule::default()));
        assert_eq!(
            rule_from_posix("EET-2"),
            Some(KyivRule {
                standard_s: 7_200,
                summer_time: false
            })
        );
        assert_eq!(rule_from_tzif(b"not a zone file"), None);
        assert_eq!(rule_from_posix("-2"), None);
    }

    #[test]
    fn kyiv_is_three_hours_ahead_in_summer_and_two_in_winter() {
        let rule = KyivRule::default();
        // 2026-07-01 06:00 UTC is 09:00 in Kyiv.
        assert_eq!(local(rule, 1_782_885_600), (2026, 7, 1, 9, 0));
        // 2026-01-15 07:00 UTC is 09:00 in Kyiv.
        assert_eq!(local(rule, 1_768_460_400), (2026, 1, 15, 9, 0));
        // The clocks go forward on 2026-03-29 at 01:00 UTC.
        assert_eq!(offset_at(rule, 1_774_745_999), 7_200);
        assert_eq!(offset_at(rule, 1_774_746_000), 10_800);
        // And back on 2026-10-25 at 01:00 UTC.
        assert_eq!(offset_at(rule, 1_792_890_000), 7_200);
        let fixed = KyivRule {
            standard_s: 7_200,
            summer_time: false,
        };
        assert_eq!(offset_at(fixed, 1_782_885_600), 7_200);
    }

    #[test]
    fn calendar_dates_round_trip() {
        for days in [-1, 0, 59, 365, 11_016, 20_636, 25_000] {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
    }
}
