use std::time::{SystemTime, UNIX_EPOCH};

use crate::i18n::{self, trf, trn};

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
    let number = if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    };
    let separator = i18n::current().decimal_separator();
    format!("{} {unit}", number.replace('.', separator))
}

/// An exact byte count with thousands grouped the way the UI language writes them ("1,234,567" / "1 234 567").
pub fn grouped_number(n: u64) -> String {
    let digits = n.to_string();
    let separator = i18n::current().group_separator();
    let mut out = String::with_capacity(digits.len() * 2);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(separator);
        }
        out.push(digit);
    }
    out
}

/// "1.18 MB (1,234,567 bytes)" like the Size line of Nautilus' properties.
pub fn size_with_bytes(bytes: u64) -> String {
    let exact = trn(
        bytes,
        "{count} byte",
        "{count} bytes",
        &[("count", &grouped_number(bytes))],
    );
    if bytes < 1024 {
        return exact;
    }
    format!("{} ({exact})", human_size(bytes))
}

/// A rough time left: the two largest units, seconds only under ten minutes.
pub fn human_duration(d: std::time::Duration) -> String {
    let secs = d.as_secs();
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    match (h, m) {
        (0, 0) => trf("{s} s", &[("s", &s.to_string())]),
        (0, m) if m < 10 => trf("{m} min {s} s", &[("m", &m.to_string()), ("s", &s.to_string())]),
        (0, m) => trf("{m} min", &[("m", &m.to_string())]),
        (h, m) => trf("{h} h {m} min", &[("h", &h.to_string()), ("m", &m.to_string())]),
    }
}

/// "YYYY-MM-DD HH:MM" in the local time zone (the C library's, so `TZ` and `/etc/localtime` apply).
pub fn human_mtime(t: SystemTime) -> String {
    local_secs(t).map_or_else(String::new, ymdhm_text)
}

/// Seconds since the epoch shifted into the local time zone, so whole days of it are local calendar days.
pub fn local_secs(t: SystemTime) -> Option<i64> {
    let total = t.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(total + local_offset(total))
}

/// (year, month 1-12, day, hour, minute) of seconds from [`local_secs`].
pub fn calendar(local: i64) -> (i32, u32, u32, u32, u32) {
    epoch_to_ymdhm(local)
}

pub fn ymdhm_text(secs: i64) -> String {
    let (y, mo, d, h, mi) = epoch_to_ymdhm(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

/// Seconds east of UTC at the moment `secs`, daylight saving included; 0 when the C library cannot tell.
fn local_offset(secs: i64) -> i64 {
    let time: libc::time_t = secs;
    // SAFETY: an all-zero `tm` is a valid value of the plain C struct, which localtime_r fills in.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers come from live locals; localtime_r is the reentrant variant and keeps no reference.
    let filled = unsafe { libc::localtime_r(&raw const time, &raw mut tm) };
    if filled.is_null() { 0 } else { tm.tm_gmtoff }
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
        return crate::i18n::tr("Folder").to_owned();
    }
    match mime {
        Some(m) => crate::mime_names::description(m).map_or_else(|| m.to_owned(), |d| d.to_string()),
        None => crate::i18n::tr("File").to_owned(),
    }
}

/// The readable type and the MIME type after it in brackets, for Properties.
pub fn kind_detail(mime: Option<&str>, is_dir: bool) -> String {
    match mime.filter(|_| !is_dir) {
        Some(m) => match crate::mime_names::description(m) {
            Some(name) => format!("{name} ({m})"),
            None => m.to_owned(),
        },
        None => kind_text(mime, is_dir),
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

/// `name` on one line of at most `max` characters: what is left out is in the middle, so the extension stays.
pub fn short_name(name: &str, max: usize) -> String {
    const GAP: &str = "...";
    let name = display_name(name);
    let count = name.chars().count();
    if count <= max {
        return name.into_owned();
    }
    let kept = max.saturating_sub(GAP.len());
    let end = kept / 3;
    let head = name.chars().take(kept - end);
    head.chain(GAP.chars()).chain(name.chars().skip(count - end)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_is_cut_in_the_middle() {
        assert_eq!(short_name("notes.txt", 9), "notes.txt");
        assert_eq!(short_name("a\nb", 9), "a\u{FFFD}b");
        let short = short_name("zażółć gęślą jaźń.txt", 15);
        assert_eq!(short, "zażółć g....txt");
        assert_eq!(short.chars().count(), 15);
    }

    #[test]
    fn durations_keep_the_two_largest_units() {
        use std::time::Duration;
        assert_eq!(human_duration(Duration::from_secs(42)), "42 s");
        assert_eq!(human_duration(Duration::from_secs(185)), "3 min 5 s");
        assert_eq!(human_duration(Duration::from_mins(25)), "25 min");
        assert_eq!(human_duration(Duration::from_secs(3 * 3600 + 120 + 7)), "3 h 2 min");
        i18n::set_language(i18n::Language::Polish);
        let polish = human_duration(Duration::from_secs(3 * 3600 + 120 + 7));
        i18n::set_language(i18n::Language::English);
        assert_eq!(polish, "3 godz. 2 min");
    }

    #[test]
    fn size_formats_round_correctly() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1024), "1.00 KB");
        assert_eq!(human_size(1024 * 1024), "1.00 MB");
    }

    #[test]
    fn polish_sizes_use_a_decimal_comma_and_spaced_thousands() {
        i18n::set_language(i18n::Language::Polish);
        assert_eq!(human_size(1536), "1,50 KB");
        assert_eq!(grouped_number(1_234_567), "1 234 567");
        assert_eq!(size_with_bytes(1_234_567), "1,18 MB (1 234 567 bajtów)");
        assert_eq!(size_with_bytes(3), "3 bajty");
        i18n::set_language(i18n::Language::English);
        assert_eq!(grouped_number(1_234_567), "1,234,567");
        assert_eq!(grouped_number(999), "999");
        assert_eq!(size_with_bytes(1_234_567), "1.18 MB (1,234,567 bytes)");
        assert_eq!(size_with_bytes(1), "1 byte");
    }

    #[test]
    fn mtime_unix_epoch() {
        assert_eq!(ymdhm_text(0), "1970-01-01 00:00");
        assert_eq!(ymdhm_text(951_825_600), "2000-02-29 12:00");
    }

    #[test]
    fn mtime_is_shifted_by_the_local_offset() {
        let at = 1_700_000_000;
        let offset = local_offset(at);
        assert!(offset.abs() <= 14 * 3600, "{offset}");
        assert_eq!(
            human_mtime(UNIX_EPOCH + std::time::Duration::from_secs(at as u64)),
            ymdhm_text(at + offset)
        );
    }
}
