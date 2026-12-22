//! Speed and time left of a transfer, from the byte counts its progress reports carry.

use std::time::{Duration, Instant};

/// Samples closer together than this are folded into the next one: per-file reports of small files come in bursts
/// that would make the speed jump.
const MIN_INTERVAL: Duration = Duration::from_millis(250);
/// Weight of the newest interval in the moving average.
const SMOOTHING: f64 = 0.3;

/// A moving average of bytes per second; time spent paused is not counted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RateMeter {
    last: Option<(Instant, u64)>,
    bytes_per_second: Option<f64>,
}

impl RateMeter {
    pub fn sample(&mut self, at: Instant, bytes_done: u64) {
        let Some((since, bytes_then)) = self.last else {
            self.last = Some((at, bytes_done));
            return;
        };
        let elapsed = at.saturating_duration_since(since);
        if elapsed < MIN_INTERVAL {
            return;
        }
        let rate = bytes_done.saturating_sub(bytes_then) as f64 / elapsed.as_secs_f64();
        self.bytes_per_second = Some(match self.bytes_per_second {
            Some(old) => old + SMOOTHING * (rate - old),
            None => rate,
        });
        self.last = Some((at, bytes_done));
    }

    /// Forgets the time of the last sample, so a pause does not count as a slow interval.
    pub fn pause(&mut self) {
        self.last = None;
    }

    pub fn bytes_per_second(&self) -> Option<f64> {
        self.bytes_per_second
    }

    /// Time to move `remaining` bytes at the current speed; `None` until there is a speed, or when it is zero.
    pub fn time_left(&self, remaining: u64) -> Option<Duration> {
        let rate = self.bytes_per_second.filter(|r| *r > 0.0)?;
        Duration::try_from_secs_f64(remaining as f64 / rate).ok()
    }

    /// A meter that already measured `bytes_per_second`, for previews of the progress dialog.
    pub fn with_speed(bytes_per_second: f64) -> Self {
        Self {
            last: None,
            bytes_per_second: Some(bytes_per_second),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1_000_000;

    #[test]
    fn a_steady_transfer_gives_its_speed_and_time_left() {
        let start = Instant::now();
        let mut meter = RateMeter::default();
        assert_eq!(meter.bytes_per_second(), None);
        for second in 0..=4 {
            meter.sample(start + Duration::from_secs(second), second * 10 * MB);
        }
        let speed = meter.bytes_per_second().unwrap();
        assert!((speed - 10.0 * MB as f64).abs() < 1.0, "{speed}");
        assert_eq!(meter.time_left(50 * MB), Some(Duration::from_secs(5)));
    }

    #[test]
    fn bursts_closer_than_the_interval_are_folded_together() {
        let start = Instant::now();
        let mut meter = RateMeter::default();
        meter.sample(start, 0);
        meter.sample(start + Duration::from_millis(10), 5 * MB);
        assert_eq!(meter.bytes_per_second(), None);
        meter.sample(start + Duration::from_secs(1), 5 * MB);
        let speed = meter.bytes_per_second().unwrap();
        assert!((speed - 5.0 * MB as f64).abs() < 1.0, "{speed}");
    }

    #[test]
    fn a_pause_is_not_a_slow_interval_and_the_speed_moves_smoothly() {
        let start = Instant::now();
        let mut meter = RateMeter::default();
        meter.sample(start, 0);
        meter.sample(start + Duration::from_secs(1), 10 * MB);
        meter.pause();
        meter.sample(start + Duration::from_secs(60), 10 * MB);
        meter.sample(start + Duration::from_secs(61), 20 * MB);
        let speed = meter.bytes_per_second().unwrap();
        assert!((speed - 10.0 * MB as f64).abs() < 1.0, "{speed}");
        meter.sample(start + Duration::from_secs(62), 20 * MB);
        let slowed = meter.bytes_per_second().unwrap();
        assert!((slowed - 7.0 * MB as f64).abs() < 1.0, "{slowed}");
        assert_eq!(RateMeter::default().time_left(MB), None);
        assert_eq!(RateMeter::with_speed(0.0).time_left(MB), None);
    }
}
