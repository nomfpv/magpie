//! German wall-clock time without a time zone database.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn year_of(t: i64) -> i64 {
    let z = t.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153;
    yoe + era * 400 + i64::from(mp >= 10)
}

/// Seconds that Berlin is ahead of UTC: summer time from the last Sunday in March to the last in October, 01:00 UTC.
fn offset(t: i64) -> i64 {
    let y = year_of(t);
    let last_sunday = |m| {
        let d = days(y, m, 31);
        d - (d + 4).rem_euclid(7)
    };
    if t >= last_sunday(3) * 86_400 + 3600 && t < last_sunday(10) * 86_400 + 3600 { 7200 } else { 3600 }
}

pub fn hour(t: i64) -> u32 {
    ((t + offset(t)).rem_euclid(86_400) / 3600) as u32
}

/// Number of the local day.
pub fn day(t: i64) -> i64 {
    (t + offset(t)).div_euclid(86_400)
}

fn local(day: i64, secs: i64) -> i64 {
    let t = day * 86_400 + secs;
    t - offset(t - 3600)
}

/// "Heute, 15:20", "Gestern, 09:01" or "20.12.2026".
pub fn parse(s: &str, now: i64) -> Option<i64> {
    let s = s.trim();
    if let Some(d) = date(s) {
        return Some(local(d, 12 * 3600).min(now));
    }
    let (word, clock) = s.split_once(',')?;
    let back = match word.trim() {
        "Heute" => 0,
        "Gestern" => 1,
        _ => return None,
    };
    let (h, m) = clock.trim().split_once(':')?;
    let secs = h.parse::<i64>().ok()? * 3600 + m.get(..2)?.parse::<i64>().ok()? * 60;
    Some(local(day(now) - back, secs).min(now))
}

/// Day number of "21.01.2012".
pub fn date(s: &str) -> Option<i64> {
    let mut p = s.trim().splitn(3, '.');
    let (d, m, y) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.get(..4)?.parse().ok()?);
    ((1..=31).contains(&d) && (1..=12).contains(&m)).then(|| days(y, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn berlin() {
        let t = 1_798_294_865; // 26.12.2026 14:21:05 UTC
        assert_eq!(hour(t), 15);
        assert_eq!(parse("Heute, 15:20", t), Some(1_798_294_800));
        assert_eq!(parse("Gestern, 15:20", t), Some(1_798_294_800 - 86_400));
        assert_eq!(hour(1_783_000_000), 15); // 02.07.2026 13:46 UTC, summer
        assert_eq!(date("01.01.1970"), Some(0));
        assert_eq!(day(t) - date("21.01.2012").unwrap(), 5453);
    }
}
