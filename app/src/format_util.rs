use std::time::{SystemTime, UNIX_EPOCH};

pub fn human_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    let unit = UNITS.get(i).copied().unwrap_or("B");
    if v >= 100.0 {
        format!("{v:.0} {unit}")
    } else if v >= 10.0 {
        format!("{v:.1} {unit}")
    } else {
        format!("{v:.2} {unit}")
    }
}

/// A rough time left: the two largest units, seconds only under ten minutes.
pub fn human_duration(d: std::time::Duration) -> String {
    let secs = d.as_secs();
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    match (h, m) {
        (0, 0) => format!("{s} s"),
        (0, m) if m < 10 => format!("{m} min {s} s"),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Minimal "YYYY-MM-DD HH:MM" formatter - no chrono dep.
/// Good enough for MVP; replace with `time` crate later if locale matters.
pub fn human_mtime(t: SystemTime) -> String {
    let Ok(dur) = t.duration_since(UNIX_EPOCH) else {
        return String::new();
    };
    let total = dur.as_secs() as i64;
    let (y, mo, d, h, mi) = epoch_to_ymdhm(total);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

// Convert a UNIX timestamp to (year, month, day, hour, minute) in UTC.
// Algorithm: Howard Hinnant's days_from_civil (public domain).
fn epoch_to_ymdhm(secs: i64) -> (i32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let day_secs = secs.rem_euclid(86_400) as u32;
    let h = day_secs / 3600;
    let m = (day_secs % 3600) / 60;

    let z = days + 719_468; // shift epoch to 0000-03-01
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y_proleptic = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y_proleptic + i64::from(month <= 2)) as i32;
    (year, month, day, h, m)
}

pub fn kind_text(mime: Option<&str>, is_dir: bool) -> String {
    if is_dir {
        return "Folder".to_string();
    }
    match mime {
        Some(m) => m.to_string(),
        None => "File".to_string(),
    }
}

/// Control characters (newline, tab, ...) in file names would wrap or break the single-line cells.
pub fn display_name(name: &str) -> std::borrow::Cow<'_, str> {
    if name.chars().any(char::is_control) {
        std::borrow::Cow::Owned(
            name.chars()
                .map(|c| if c.is_control() { '\u{FFFD}' } else { c })
                .collect(),
        )
    } else {
        std::borrow::Cow::Borrowed(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_keep_the_two_largest_units() {
        use std::time::Duration;
        assert_eq!(human_duration(Duration::from_secs(42)), "42 s");
        assert_eq!(human_duration(Duration::from_secs(185)), "3 min 5 s");
        assert_eq!(human_duration(Duration::from_mins(25)), "25 min");
        assert_eq!(human_duration(Duration::from_secs(3 * 3600 + 120 + 7)), "3 h 2 min");
    }

    #[test]
    fn size_formats_round_correctly() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1024), "1.00 KB");
        assert_eq!(human_size(1024 * 1024), "1.00 MB");
    }

    #[test]
    fn mtime_unix_epoch() {
        assert_eq!(human_mtime(UNIX_EPOCH), "1970-01-01 00:00");
    }
}
