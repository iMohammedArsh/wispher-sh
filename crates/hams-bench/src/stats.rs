//! Confidence intervals by bootstrap, so a 0.4-point WER change on 40 clips isn't
//! read as progress. Resampling is by *clip* (all of a clip's conditions travel
//! together), because one clip under three noise levels is not three independent
//! samples.

/// xorshift64*: small, deterministic, no dependency. The same input always gives the
/// same interval, so a report doesn't change between runs.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const ITERATIONS: usize = 2000;

/// 95% interval of `sum(num) / sum(den)` over `groups` (one `(num, den)` per clip).
pub fn ratio_interval(groups: &[(f64, f64)]) -> (f64, f64) {
    if groups.is_empty() {
        return (0.0, 0.0);
    }
    let mut rng = Rng::new(0x5EED_BEEF ^ groups.len() as u64);
    let mut samples = Vec::with_capacity(ITERATIONS);
    for _ in 0..ITERATIONS {
        let (mut num, mut den) = (0.0, 0.0);
        for _ in 0..groups.len() {
            let (n, d) = groups[rng.below(groups.len())];
            num += n;
            den += d;
        }
        samples.push(if den > 0.0 { num / den } else { 0.0 });
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    let at = |p: f64| samples[((samples.len() - 1) as f64 * p).round() as usize];
    (at(0.025), at(0.975))
}

/// Merge `(key, num, den)` rows with the same key into one group each.
pub fn cluster<'a>(rows: impl IntoIterator<Item = (&'a str, f64, f64)>) -> Vec<(f64, f64)> {
    let mut by_key: std::collections::BTreeMap<&str, (f64, f64)> = Default::default();
    for (key, num, den) in rows {
        let entry = by_key.entry(key).or_default();
        entry.0 += num;
        entry.1 += den;
    }
    by_key.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_contains_the_estimate_and_is_deterministic() {
        let groups: Vec<(f64, f64)> = (0..40).map(|i| ((i % 5) as f64, 10.0)).collect();
        let estimate = groups.iter().map(|g| g.0).sum::<f64>() / groups.iter().map(|g| g.1).sum::<f64>();
        let (lo, hi) = ratio_interval(&groups);
        assert!(lo <= estimate && estimate <= hi, "{lo} {estimate} {hi}");
        assert_eq!((lo, hi), ratio_interval(&groups));
    }

    #[test]
    fn more_clips_make_a_tighter_interval() {
        let few: Vec<(f64, f64)> = (0..8).map(|i| ((i % 4) as f64, 10.0)).collect();
        let many: Vec<(f64, f64)> = (0..400).map(|i| ((i % 4) as f64, 10.0)).collect();
        let width = |g: &[(f64, f64)]| {
            let (lo, hi) = ratio_interval(g);
            hi - lo
        };
        assert!(width(&many) < width(&few) / 3.0);
    }

    #[test]
    fn identical_clips_have_a_zero_width_interval() {
        let (lo, hi) = ratio_interval(&vec![(1.0, 10.0); 20]);
        assert!((lo - 0.1).abs() < 1e-9 && (hi - 0.1).abs() < 1e-9);
    }

    #[test]
    fn clustering_sums_a_clips_rows() {
        let groups = cluster([("a", 1.0, 10.0), ("b", 2.0, 10.0), ("a", 3.0, 10.0)]);
        assert_eq!(groups, vec![(4.0, 20.0), (2.0, 10.0)]);
    }

    #[test]
    fn empty_input_is_zero() {
        assert_eq!(ratio_interval(&[]), (0.0, 0.0));
    }
}
