//! Latency statistics: count/min/median(P50)/P95/max over millisecond samples.
#![forbid(unsafe_code)]

/// Summary stats for a non-empty sample set (milliseconds, rounded to 3 decimals).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub count: usize,
    pub min_ms: f64,
    pub median_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

/// Round to microsecond resolution for stable JSON output.
pub fn round_ms(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// Compute stats from raw samples. Non-finite/negative values are ignored; empty returns None.
pub fn compute(samples: &[f64]) -> Option<Stats> {
    let mut sorted: Vec<f64> = samples
        .iter()
        .copied()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    let median = percentile(&sorted, 50.0);
    Some(Stats {
        count: sorted.len(),
        min_ms: round_ms(sorted[0]),
        median_ms: round_ms(median),
        p50_ms: round_ms(median),
        p95_ms: round_ms(percentile(&sorted, 95.0)),
        max_ms: round_ms(*sorted.last().expect("non-empty")),
    })
}

/// Linear-interpolation percentile (R-7 / NumPy default) over an ascending slice.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = (p / 100.0) * (sorted.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    if lo == hi {
        sorted[lo]
    } else {
        let fraction = rank - lo as f64;
        sorted[lo] + (sorted[hi] - sorted[lo]) * fraction
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_non_finite_samples_have_no_stats() {
        assert!(compute(&[]).is_none());
        assert!(compute(&[f64::NAN, f64::INFINITY, -1.0]).is_none());
    }

    #[test]
    fn median_p50_and_p95_for_odd_and_even_samples() {
        let odd = compute(&[3.0, 1.0, 2.0]).unwrap();
        assert_eq!(odd.count, 3);
        assert_eq!(odd.min_ms, 1.0);
        assert_eq!(odd.median_ms, 2.0);
        assert_eq!(odd.p50_ms, 2.0);
        assert_eq!(odd.p95_ms, 2.9);
        assert_eq!(odd.max_ms, 3.0);

        let even = compute(&[4.0, 1.0, 3.0, 2.0]).unwrap();
        assert_eq!(even.count, 4);
        assert_eq!(even.median_ms, 2.5);
        assert_eq!(even.p50_ms, 2.5);
        assert_eq!(even.p95_ms, 3.85);
        assert_eq!(even.min_ms, 1.0);
        assert_eq!(even.max_ms, 4.0);
    }

    #[test]
    fn single_sample_and_rounding_are_stable() {
        let one = compute(&[0.12345]).unwrap();
        assert_eq!(one.count, 1);
        assert_eq!(one.min_ms, 0.123);
        assert_eq!(one.median_ms, 0.123);
        assert_eq!(one.p50_ms, 0.123);
        assert_eq!(one.p95_ms, 0.123);
        assert_eq!(one.max_ms, 0.123);
    }
}
