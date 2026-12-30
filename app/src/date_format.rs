//! How the list, the grid captions and the details pane write a date: short and relative to today like Nautilus'
//! default ("Today 10:21", "Yesterday 10:21", "22 Dec", "22 Dec 2025") or in full ("2026-12-22 10:21").
//! Properties always gives the full date.

use std::time::SystemTime;

use crate::{
    format_util::{calendar, local_secs, ymdhm_text},
    i18n::{tr, trf},
};

const DAY_SECS: i64 = 86_400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateFormat {
    #[default]
    Short,
    Full,
}

impl DateFormat {
    pub const ALL: [Self; 2] = [Self::Short, Self::Full];

    pub fn label(self) -> &'static str {
        match self {
            Self::Short => tr("Short (Today 10:21, 22 Dec)"),
            Self::Full => tr("Full (2026-12-22 10:21)"),
        }
    }

    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|f| *f == self).map_or(0, |i| i as u8)
    }

    pub fn text(self, t: SystemTime) -> String {
        let Some(local) = local_secs(t) else {
            return String::new();
        };
        match self {
            Self::Full => ymdhm_text(local),
            Self::Short => local_secs(SystemTime::now()).map_or_else(|| ymdhm_text(local), |now| short(local, now)),
        }
    }
}

fn month_abbreviation(month: u32) -> &'static str {
    match month {
        1 => tr("Jan"),
        2 => tr("Feb"),
        3 => tr("Mar"),
        4 => tr("Apr"),
        5 => tr("May"),
        6 => tr("Jun"),
        7 => tr("Jul"),
        8 => tr("Aug"),
        9 => tr("Sep"),
        10 => tr("Oct"),
        11 => tr("Nov"),
        _ => tr("Dec"),
    }
}

/// `local` relative to `now`, both from `local_secs`; a date in the future is written in full.
fn short(local: i64, now: i64) -> String {
    let (day, today) = (local.div_euclid(DAY_SECS), now.div_euclid(DAY_SECS));
    let (year, month, date, hour, minute) = calendar(local);
    let time = format!("{hour:02}:{minute:02}");
    if day > today {
        return ymdhm_text(local);
    }
    if day == today {
        return trf("Today {time}", &[("time", &time)]);
    }
    if day + 1 == today {
        return trf("Yesterday {time}", &[("time", &time)]);
    }
    let month = month_abbreviation(month);
    if year == calendar(now).0 {
        format!("{date} {month}")
    } else {
        format!("{date} {month} {year}")
    }
}

#[cfg(test)]
mod tests {
    use super::{DAY_SECS, DateFormat, short};

    /// 2026-12-23 10:21 as seconds of the local calendar.
    const NOW: i64 = 1_798_021_260;

    #[test]
    fn short_dates_name_today_and_yesterday_and_leave_out_the_current_year() {
        assert_eq!(short(NOW, NOW), "Today 10:21");
        assert_eq!(short(NOW - DAY_SECS, NOW), "Yesterday 10:21");
        assert_eq!(short(NOW - 10 * 3600 - 22 * 60, NOW), "Yesterday 23:59");
        assert_eq!(short(NOW - 3 * DAY_SECS, NOW), "20 Dec");
        assert_eq!(short(NOW - 400 * DAY_SECS, NOW), "18 Nov 2025");
        assert_eq!(
            short(NOW + DAY_SECS, NOW),
            super::ymdhm_text(NOW + DAY_SECS),
            "the future in full"
        );
    }

    #[test]
    fn a_known_day_reads_with_its_month() {
        // 2025-03-05 12:00 UTC, a year before the reference day
        assert_eq!(short(1_741_176_000, 1_741_176_000 + 400 * DAY_SECS), "5 Mar 2025");
    }

    #[test]
    fn the_index_round_trips() {
        for format in DateFormat::ALL {
            assert_eq!(DateFormat::from_index(format.index()), format);
        }
        assert_eq!(DateFormat::from_index(9), DateFormat::Short);
    }
}
