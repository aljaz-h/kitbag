//! Tiny UTC date formatting (no time-zone database needed).

use std::time::{SystemTime, UNIX_EPOCH};

/// Days since 1970-01-01 -> (year, month, day). Howard Hinnant's civil-from-days algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn parts(unix: u64) -> (i64, u32, u32, u32, u32, u32) {
    let (y, m, d) = civil_from_days((unix / 86_400) as i64);
    let rem = unix % 86_400;
    (y, m, d, (rem / 3600) as u32, ((rem % 3600) / 60) as u32, (rem % 60) as u32)
}

pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn today_iso() -> String {
    let (y, m, d, ..) = parts(now_unix());
    format!("{y:04}-{m:02}-{d:02}")
}

/// "2026-12-02 09:41:07 UTC"
pub fn display(unix: u64) -> String {
    let (y, m, d, h, mi, s) = parts(unix);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC")
}

/// "20261202-094107", safe in file names.
pub fn file_stamp(unix: u64) -> String {
    let (y, m, d, h, mi, s) = parts(unix);
    format!("{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        assert_eq!(display(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(display(1_000_000_000), "2001-09-09 01:46:40 UTC");
        assert_eq!(file_stamp(1_796_200_000), "20261202-082640");
        // leap day
        assert_eq!(display(1_709_164_800), "2024-02-29 00:00:00 UTC");
    }
}
