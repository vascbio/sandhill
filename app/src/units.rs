//! One way to write how long something took and how big a file is (Juanjose,
//! 2026-11-26; `docs/design/look-refresh-plan.md`, Text, step 21): every
//! duration as "0.4s", "41s", "1m 56s", "2h 03m"; every size as "214 B",
//! "4.1 KB", "18.7 MB". Shown with fixed-width digits wherever they sit
//! in a column or change in place.

/// How long something took: "0.4s" and "4.2s" under ten seconds, "41s"
/// under a minute, "1m 56s" under an hour, "2h 03m" under a day, else
/// "3d 04h".
pub fn duration(ms: i64) -> String {
    let ms = ms.max(0);
    if ms < 9_950 {
        return format!("{:.1}s", ms as f64 / 1000.0);
    }
    // Rounded to the second, so 59.6 s reads 1m 00s, not 60s.
    let s = ms / 1000 + i64::from(ms % 1000 >= 500);
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else if s < 86_400 {
        format!("{}h {:02}m", s / 3600, s % 3600 / 60)
    } else {
        format!("{}d {:02}h", s / 86_400, s % 86_400 / 3600)
    }
}

/// How big a file is, in 1024s: "214 B", "4.1 KB", "18.7 MB", "214 MB",
/// "1.2 GB": one decimal under 100, whole numbers from 100.
pub fn file_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value < 99.95 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn sizes_use_one_format(bytes in prop_oneof![
            any::<u64>(),
            (1_023_488..1_024_000_u64),
            (1_023_488..1_024_000_u64).prop_map(|kb_edge| kb_edge * 1024),
        ]) {
            let shown = file_size(bytes);
            let (value, unit) = shown.split_once(' ').unwrap();
            let number: f64 = value.parse().unwrap();
            match unit {
                "B" => {
                    prop_assert_eq!(value.parse::<u64>().unwrap(), bytes);
                    prop_assert!(bytes < 1000);
                }
                "KB" | "MB" | "GB" | "TB" => {
                    prop_assert!(number >= 1.0 && (number < 1000.0 || unit == "TB"), "{shown}");
                    let decimals = value.split_once('.').map_or(0, |(_, fraction)| fraction.len());
                    prop_assert_eq!(decimals, usize::from(number < 100.0), "{}", shown);
                }
                _ => prop_assert!(false, "unexpected unit: {shown}"),
            }
        }

        #[test]
        fn durations_use_one_format(ms in prop_oneof![
            any::<i64>(),
            (0..90_000_i64),
            (9_950..10_000_i64),
        ]) {
            let shown = duration(ms);
            let ms = ms.max(0) as u64;
            let seconds = (ms + 500) / 1000;
            let expected = match (ms, seconds) {
                (0..9_950, _) => format!("{:.1}s", ms as f64 / 1000.0),
                (_, 0..60) => format!("{seconds}s"),
                (_, 60..3600) => format!("{}m {:02}s", seconds / 60, seconds % 60),
                (_, 3600..86_400) => format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60),
                _ => format!("{}d {:02}h", seconds / 86_400, seconds / 3600 % 24),
            };
            prop_assert_eq!(shown, expected);
        }
    }

    #[test]
    fn the_largest_duration_can_be_printed() {
        assert_eq!(duration(i64::MAX), "106751991167d 07h");
    }

    #[test]
    fn one_format_for_durations() {
        assert_eq!(duration(0), "0.0s");
        assert_eq!(duration(400), "0.4s");
        assert_eq!(duration(4_240), "4.2s");
        assert_eq!(duration(9_949), "9.9s");
        assert_eq!(duration(9_950), "10s");
        assert_eq!(duration(9_999), "10s");
        assert_eq!(duration(41_000), "41s");
        assert_eq!(duration(59_600), "1m 00s");
        assert_eq!(duration(116_000), "1m 56s");
        assert_eq!(duration(65_000), "1m 05s");
        assert_eq!(duration(7_380_000), "2h 03m");
        assert_eq!(duration(3 * 86_400_000 + 4 * 3_600_000), "3d 04h");
        assert_eq!(duration(-5), "0.0s");
    }

    #[test]
    fn one_format_for_file_sizes() {
        assert_eq!(file_size(0), "0 B");
        assert_eq!(file_size(214), "214 B");
        assert_eq!(file_size(999), "999 B");
        assert_eq!(file_size(1000), "1.0 KB");
        assert_eq!(file_size(1_023_487), "999 KB");
        assert_eq!(file_size(1_023_488), "1.0 MB");
        assert_eq!(file_size(1_023_999), "1.0 MB");
        assert_eq!(file_size(4 * 1024 + 100), "4.1 KB");
        assert_eq!(file_size((18.7 * 1024.0 * 1024.0) as u64), "18.7 MB");
        assert_eq!(file_size(214 * 1024 * 1024), "214 MB");
        assert_eq!(file_size((1.2 * 1024.0 * 1024.0 * 1024.0) as u64), "1.2 GB");
    }
}
