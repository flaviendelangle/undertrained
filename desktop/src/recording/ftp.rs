//! FTP estimates use measured power from the test effort only.
use super::Sample;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct FtpEstimate {
    pub watts: u16,
    /// The best minute of the ramp or the full 20-minute effort, before rounding.
    pub average_power: f64,
}

impl FtpEstimate {
    pub fn ramp(work: &[Sample]) -> Option<Self> {
        // A rolling minute can straddle two steps, including the unfinished last one.
        let best = work
            .windows(60)
            .filter_map(mean_power)
            .max_by(f64::total_cmp)?;
        Self::from_mean(best, 0.75)
    }

    pub fn twenty_minutes(work: &[Sample]) -> Option<Self> {
        // As on the website, tolerate a single missing boundary sample on a
        // completed effort. A missing second inside it always breaks continuity.
        if !(1199..=1200).contains(&work.len()) {
            return None;
        }
        Self::from_mean(mean_power(work)?, 0.95)
    }

    fn from_mean(average_power: f64, fraction: f64) -> Option<Self> {
        let watts = (average_power * fraction).round() as u16;
        (watts > 0).then_some(Self {
            watts,
            average_power,
        })
    }
}

/// Desktop samples occupy one-second slots. A pause or a missed slot
/// separates efforts, and a real zero contributes to the mean.
fn mean_power(samples: &[Sample]) -> Option<f64> {
    if samples.windows(2).any(|pair| {
        pair[0].pause_index != pair[1].pause_index
            || pair[1].timestamp_ms.saturating_sub(pair[0].timestamp_ms) != 1000
    }) {
        return None;
    }
    let total = samples.iter().try_fold(0.0, |sum, s| {
        let power = s.live.power.filter(|w| w.is_finite() && *w >= 0.0)?;
        Some(sum + power)
    })?;
    Some(total / samples.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensors::Live;

    fn effort(seconds: u32) -> Vec<Sample> {
        (0..seconds)
            .map(|s| Sample {
                elapsed: f64::from(s),
                timestamp_ms: u64::from(s) * 1000,
                pause_index: 0,
                live: Live {
                    power: Some(300.0),
                    ..Live::default()
                },
                speed: 0.0,
                distance: 0.0,
            })
            .collect()
    }

    #[test]
    fn ramp_counts_zeros_but_never_bridges_missing_power_a_pause_or_a_missed_second() {
        let mut work = effort(61);
        work[30].live.power = Some(0.0);
        assert_eq!(FtpEstimate::ramp(&work).unwrap().watts, 221);
        work[30].live.power = None;
        assert!(FtpEstimate::ramp(&work).is_none());
        work[30].live.power = Some(300.0);
        for sample in &mut work[30..] {
            sample.pause_index += 1;
        }
        assert!(FtpEstimate::ramp(&work).is_none());
        let mut missed = effort(61);
        missed.remove(30);
        assert!(FtpEstimate::ramp(&missed).is_none());
    }

    #[test]
    fn twenty_minutes_tolerates_a_boundary_sample_but_requires_continuous_power() {
        let mut work = effort(1200);
        assert_eq!(FtpEstimate::twenty_minutes(&work).unwrap().watts, 285);
        assert_eq!(FtpEstimate::twenty_minutes(&work[1..]).unwrap().watts, 285);
        assert!(FtpEstimate::twenty_minutes(&work[10..]).is_none());
        work[400].live.power = None;
        assert!(FtpEstimate::twenty_minutes(&work).is_none());
    }
}
