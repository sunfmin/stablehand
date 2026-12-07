//! Time as stablehand says and reads it: seconds since the Unix epoch, UTC
//! RFC 3339 (`2026-11-24T08:30:00Z`), and calendar dates (`2027-01-31`) as
//! days since 1970-01-01. The one home of the calendar. No clock here: the
//! caller hands in `now`.
//!
//! Flux holds its rules: a month is 1 to 12, its days 28 to 31, a day of it
//! within them, an hour, minute and second within theirs, and a date of the
//! years 0 to 9999 a count of days no sum here can overflow.

/// The days of month `m`, 28 to 31: February's 29 in a leap year.
#[flux_rs::sig(fn(m: i64{1 <= m && m <= 12}, leap: bool) -> i64{v: 28 <= v && v <= 31})]
fn days_in(m: i64, leap: bool) -> i64 {
    match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days from 1970-01-01 to the civil date, proleptic Gregorian (Howard
/// Hinnant's days_from_civil, its year shifted by one era so no division
/// here meets a negative number).
#[flux_rs::sig(
    fn(y: i64{0 <= y && y <= 9999}, m: i64{1 <= m && m <= 12}, d: i64{1 <= d && d <= 31})
        -> i64{v: -800_000 <= v && v <= 3_000_000}
)]
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    // The year counted from March, one era (400 years) on.
    let ym = if m <= 2 { y + 399 } else { y + 400 };
    let (era, yoe) = (ym / 400, ym % 400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era - 1) * 146_097 + doe - 719_468
}

/// The digit at `b[i]`, if it is one.
#[flux_rs::sig(fn(b: &[u8], i: usize) -> Option<i64{v: 0 <= v && v <= 9}>)]
fn digit(b: &[u8], i: usize) -> Option<i64> {
    match b.get(i) {
        Some(&c @ b'0'..=b'9') => Some((c - b'0') as i64),
        _ => None,
    }
}

/// The two digits at `b[i..i + 2]`, if they are.
#[flux_rs::sig(fn(b: &[u8], i: usize) -> Option<i64{v: 0 <= v && v <= 99}>)]
fn two(b: &[u8], i: usize) -> Option<i64> {
    Some(digit(b, i)? * 10 + digit(b, i.saturating_add(1))?)
}

/// Whether `b[i]` is `c`.
fn is(b: &[u8], i: usize, c: u8) -> bool {
    b.get(i) == Some(&c)
}

/// The calendar date `YYYY-MM-DD` that `b` starts with, as days since
/// 1970-01-01, if it is a real day.
#[flux_rs::sig(fn(b: &[u8]) -> Option<i64{v: -800_000 <= v && v <= 3_000_000}>)]
fn date(b: &[u8]) -> Option<i64> {
    if !is(b, 4, b'-') || !is(b, 7, b'-') {
        return None;
    }
    let y = two(b, 0)? * 100 + two(b, 2)?;
    let m @ 1..=12 = two(b, 5)? else {
        return None;
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let d = two(b, 8)?;
    if d < 1 || d > days_in(m, leap) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// A calendar date `YYYY-MM-DD` as days since 1970-01-01 (before it,
/// negative), if it is a real day.
pub fn day(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 {
        return None;
    }
    date(b)
}

/// `secs` after the Unix epoch as UTC RFC 3339 (`2026-11-24T08:30:00Z`).
pub fn utc(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Howard Hinnant's civil_from_days, for days since 0000-03-01.
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe.saturating_sub(365 * yoe + yoe / 4 - yoe / 100);
    let mp = doy.saturating_mul(5).saturating_add(2) / 153;
    let d = doy.saturating_sub(mp.saturating_mul(153).saturating_add(2) / 5);
    let d = d.saturating_add(1);
    let (m, march) = if mp < 10 { (mp + 3, 0) } else { (mp - 9, 1) };
    let y = yoe + era * 400 + march;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

/// Seconds from `now` until `at`: none where `at` is not said, or past.
#[flux_rs::sig(fn(at: Option<u64>, now: u64) -> Option<u64{v: 0 < v}>)]
pub fn until(at: Option<u64>, now: u64) -> Option<u64> {
    match at {
        Some(at) if at > now => Some(at - now),
        _ => None,
    }
}

/// `secs` as a person reads a span, in its two largest units, a zero
/// second one left out, and seconds only under a minute: `6d 6h`,
/// `4h 12m`, `12m`, `45s`.
pub fn span(secs: u64) -> String {
    let (big, b, small, s) = if secs >= 86_400 {
        (86_400, "d", 3_600, "h")
    } else if secs >= 3_600 {
        (3_600, "h", 60, "m")
    } else if secs >= 60 {
        return format!("{}m", secs / 60);
    } else {
        return format!("{secs}s");
    };
    match secs % big / small {
        0 => format!("{}{b}", secs / big),
        n => format!("{}{b} {n}{s}", secs / big),
    }
}

/// The offset from UTC, in seconds, that `b` holds from `i` to its end: `Z`,
/// or `±HH:MM`; none where it holds anything else.
#[flux_rs::sig(fn(b: &[u8], i: usize) -> Option<i64{v: -400_000 <= v && v <= 400_000}>)]
fn offset(b: &[u8], i: usize) -> Option<i64> {
    let left = b.len().saturating_sub(i);
    if left == 1 && (is(b, i, b'Z') || is(b, i, b'z')) {
        return Some(0);
    }
    if left != 6 || !is(b, i.saturating_add(3), b':') {
        return None;
    }
    let (h, m) = (two(b, i.saturating_add(1))?, two(b, i.saturating_add(4))?);
    match b.get(i) {
        Some(b'+') => Some(h * 3_600 + m * 60),
        Some(b'-') => Some(-(h * 3_600 + m * 60)),
        _ => None,
    }
}

/// An RFC 3339 time (`2026-11-24T10:30:00Z`, `2026-11-24T10:30:00.029137+00:00`)
/// as seconds since the Unix epoch, a fraction dropped; none where it is no
/// such time or is before 1970.
pub fn parse(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 20 || !(is(b, 10, b'T') || is(b, 10, b't') || is(b, 10, b' ')) {
        return None;
    }
    if !is(b, 13, b':') || !is(b, 16, b':') {
        return None;
    }
    let days = date(b)?;
    let (h @ 0..=23, mi @ 0..=59, sec @ 0..=59) = (two(b, 11)?, two(b, 14)?, two(b, 17)?) else {
        return None;
    };
    let mut i = 19;
    if is(b, i, b'.') {
        i += 1;
        let digits = i;
        while digit(b, i).is_some() {
            i = i.saturating_add(1);
        }
        if i == digits {
            return None;
        }
    }
    let secs = days * 86_400 + h * 3_600 + mi * 60 + sec - offset(b, i)?;
    u64::try_from(secs).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_says_the_calendar_time() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_825_599), "2000-02-29T11:59:59Z");
        assert_eq!(utc(1_795_516_200), "2026-11-24T10:30:00Z");
        assert_eq!(utc(4_107_542_399), "2100-02-28T23:59:59Z");
        assert_eq!(utc(4_107_542_400), "2100-03-01T00:00:00Z");
    }

    #[test]
    fn a_day_counts_from_1970() {
        assert_eq!(day("1970-01-01"), Some(0));
        assert_eq!(day("1969-12-31"), Some(-1));
        assert_eq!(day("2000-03-01"), Some(11_017));
        assert_eq!(day("2026-11-24"), Some(1_795_516_200 / 86_400));
        assert_eq!(day("2026-11-24T10:30:00Z"), None);
        assert_eq!(day("2026-04-30").map(|d| d + 1), day("2026-05-01"));
        assert_eq!(day("2026-04-31"), None);
    }

    #[test]
    fn span_says_its_two_largest_units() {
        assert_eq!(span(6 * 86_400 + 6 * 3_600 + 59), "6d 6h");
        assert_eq!(span(4 * 3_600 + 12 * 60 + 5), "4h 12m");
        assert_eq!(span(12 * 60 + 30), "12m");
        assert_eq!(span(2 * 86_400), "2d");
        assert_eq!(span(3_600 + 30), "1h");
        assert_eq!(span(45), "45s");
        assert_eq!(span(0), "0s");
        assert_eq!(until(Some(100), 40), Some(60));
        assert_eq!(until(Some(40), 40), None);
        assert_eq!(until(None, 40), None);
    }

    #[test]
    fn parse_reads_what_utc_writes_and_what_engines_answer() {
        for secs in [0, 951_825_599, 1_795_516_200, 4_107_542_399] {
            assert_eq!(parse(&utc(secs)), Some(secs));
        }
        // claude-code's own form: micros and an offset.
        assert_eq!(
            parse("2026-11-24T10:30:00.029137+00:00"),
            Some(1_795_516_200)
        );
        assert_eq!(parse("2026-11-24T19:30:00+09:00"), Some(1_795_516_200));
        assert_eq!(parse("2026-11-24T05:00:00-05:30"), Some(1_795_516_200));
        assert_eq!(parse("2026-11-24T16:00:00+05:30"), Some(1_795_516_200));
        for bad in [
            "",
            "2026-11-24",
            "2026-11-24T10:30:00",
            "2026-11-24T10:30:00.Z",
            "2026-11-24T24:00:00Z",
            "2026-02-29T10:30:00Z",
            "2026-11-24T10:30:00+0900",
            "2026-11-24T10:30:00X",
            "2026-11-24X10:30:00Z",
            "2026-11-24T10:30:00X09:00",
            "2026-11-24T10-30:00Z",
            "2026-11-24T19:30:00+09X00",
            "2100-02-29T00:00:00Z",
            "2026-11x24T10:30:00Z",
            "2026x11-24T10:30:00Z",
            "2026-11-24T10:30-00Z",
            "1969-12-31T23:59:59Z",
            "2026-1a-24T10:30:00Z",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
