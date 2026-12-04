//! Calendar helpers. Dates are integer `YYYYMMDD`, matching the Stooq archive.

/// `20261127` -> `202611`.
#[inline]
pub fn month_of(date: i32) -> i32 {
    date / 100
}

/// `20261127` -> `2026`.
#[inline]
pub fn year_of(date: i32) -> i32 {
    date / 10_000
}

/// True when `a` and `b` fall in different calendar months.
#[inline]
pub fn month_changed(prev: i32, next: i32) -> bool {
    month_of(prev) != month_of(next)
}

/// `20261127` -> `2026-11-27`.
pub fn iso(date: i32) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        year_of(date),
        (date / 100) % 100,
        date % 100
    )
}

/// `2026-11-27` -> `20261127`.
pub fn parse_iso(s: &str) -> Option<i32> {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: i32 = s[5..7].parse().ok()?;
    let d: i32 = s[8..10].parse().ok()?;
    Some(y * 10_000 + m * 100 + d)
}

/// Add one calendar day to `YYYYMMDD`.
pub fn next_day(date: i32) -> i32 {
    let mut y = year_of(date);
    let mut m = ((date / 100) % 100).clamp(1, 12);
    let mut d = (date % 100).max(1);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let dim = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if leap => 29,
        _ => 28,
    };
    if d >= dim {
        d = 1;
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    } else {
        d += 1;
    }
    y * 10_000 + m * 100 + d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_day_rolls_month_year_leap() {
        assert_eq!(next_day(20241130), 20241201);
        assert_eq!(next_day(20241231), 20250101);
        assert_eq!(next_day(20240228), 20240229);
        assert_eq!(next_day(20240229), 20240301);
        assert_eq!(next_day(20230228), 20230301);
    }

    #[test]
    fn month_and_year() {
        assert_eq!(month_of(20261127), 202611);
        assert_eq!(year_of(20261127), 2026);
        assert!(month_changed(20260131, 20260201));
        assert!(!month_changed(20260201, 20260228));
    }

    #[test]
    fn iso_round_trip() {
        assert_eq!(iso(20261127), "2026-11-27");
        assert_eq!(parse_iso("2026-11-27"), Some(20261127));
        assert_eq!(parse_iso("2026/11/27"), None);
    }
}
