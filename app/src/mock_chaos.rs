//! Mock mode delay profile (`--latency MS`, `--fail-rate P`): slow and failing answers so the loading and error states
//! can be seen in the GUI. Only active in mock mode, so the real service is never slowed down or failed on purpose.

use std::{
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
    time::Duration,
};

static LATENCY_MS: AtomicU64 = AtomicU64::new(0);
static FAIL_PER_MILLE: AtomicU32 = AtomicU32::new(0);
static SEQUENCE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

pub fn configure(latency_ms: u64, fail_rate: f64) {
    LATENCY_MS.store(latency_ms, Ordering::Relaxed);
    FAIL_PER_MILLE.store((fail_rate.clamp(0.0, 1.0) * 1000.0).round() as u32, Ordering::Relaxed);
}

/// splitmix64 over an atomic counter: cheap, thread safe and good enough for choosing delays and failures.
fn next() -> u64 {
    let mut z = SEQUENCE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub fn delay_ms(latency: u64, random: u64) -> u64 {
    if latency == 0 {
        return 0;
    }
    latency / 2 + random % (latency + 1)
}

/// Called at the start of every mock service answer: waits the configured latency (with a spread of +-50 %) and fails
/// the configured share of the calls.
pub fn gate(what: &str) -> Result<(), String> {
    if !crate::mock::is_mock() {
        return Ok(());
    }
    let wait = delay_ms(LATENCY_MS.load(Ordering::Relaxed), next());
    if wait > 0 {
        std::thread::sleep(Duration::from_millis(wait));
    }
    let fail = u64::from(FAIL_PER_MILLE.load(Ordering::Relaxed));
    if fail > 0 && next() % 1000 < fail {
        return Err(format!("MOCK: injected failure of {what}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_stays_within_half_to_one_and_a_half_times_the_latency() {
        assert_eq!(delay_ms(0, 12345), 0);
        for random in 0..1000 {
            let ms = delay_ms(200, random);
            assert!((100..=300).contains(&ms), "{ms}");
        }
    }

    #[test]
    fn nothing_is_injected_outside_mock_mode() {
        configure(5000, 1.0);
        let started = std::time::Instant::now();
        gate("listing").unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));
        configure(0, 0.0);
    }
}
