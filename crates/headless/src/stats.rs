//! Means and how far to trust them. Battles on the same seed, or moments of the
//! same battle, resemble each other: counting them as independent makes an
//! interval too narrow. So whole groups are drawn again, not single values.
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

const DRAWS: usize = 2000;

/// The middle 95% of what `figure` gives when groups 0 to `groups` are drawn anew
/// with replacement, always in the same way. As half the width of the interval.
pub fn resampled(groups: usize, figure: impl Fn(&[usize]) -> f32) -> f32 {
    if groups < 2 {
        return f32::INFINITY;
    }
    let mut rng = ChaCha8Rng::seed_from_u64(groups as u64);
    let mut drawn = vec![0; groups];
    let mut all: Vec<f32> = (0..DRAWS)
        .map(|_| {
            drawn.iter_mut().for_each(|d| *d = rng.random_range(0..groups));
            figure(&drawn)
        })
        .collect();
    all.sort_by(f32::total_cmp);
    (all[DRAWS * 975 / 1000] - all[DRAWS * 25 / 1000]) / 2.0
}

/// Mean and 95% confidence interval of values that come with their group.
pub fn grouped_ci(values: &[(u64, f32)]) -> (f32, f32) {
    let mut groups = std::collections::BTreeMap::<u64, (f32, f32)>::new();
    for (g, v) in values {
        let e = groups.entry(*g).or_default();
        *e = (e.0 + v, e.1 + 1.0);
    }
    let groups: Vec<(f32, f32)> = groups.into_values().collect();
    let mean = |sums: &mut dyn Iterator<Item = (f32, f32)>| {
        let (sum, n) = sums.fold((0.0, 0.0), |a, g| (a.0 + g.0, a.1 + g.1));
        sum / f32::max(n, 1.0)
    };
    (mean(&mut groups.iter().copied()), resampled(groups.len(), |drawn| mean(&mut drawn.iter().map(|&i| groups[i]))))
}

/// The value that a share `q` of them lies below.
pub fn quantile(values: &[f32], q: f32) -> f32 {
    let mut v = values.to_vec();
    v.sort_by(f32::total_cmp);
    v.get(((v.len() as f32 - 1.0) * q).round() as usize).copied().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_that_repeat_within_a_group_count_once() {
        let mut rng = ChaCha8Rng::seed_from_u64(4);
        let single: Vec<(u64, f32)> = (0..200).map(|g| (g, rng.random::<f32>())).collect();
        let five_times: Vec<(u64, f32)> = single.iter().flat_map(|v| [*v; 5]).collect();
        let ((m1, c1), (m5, c5)) = (grouped_ci(&single), grouped_ci(&five_times));
        assert!((m1 - m5).abs() < 1e-3 && (c1 - c5).abs() < 1e-3, "{m1} ± {c1}, {m5} ± {c5}");
        // As the textbook says: 1.96 / sqrt(12 n).
        assert!((c1 - 0.04).abs() < 0.006, "{c1}");
        let independent: Vec<(u64, f32)> = five_times.iter().enumerate().map(|(i, v)| (i as u64, v.1)).collect();
        assert!(grouped_ci(&independent).1 < c1 * 0.6);
    }

    #[test]
    fn quantiles_come_from_the_sorted_values() {
        let v = [5.0, 1.0, 3.0, 2.0, 4.0];
        assert_eq!([0.0, 0.5, 1.0].map(|q| quantile(&v, q)), [1.0, 3.0, 5.0]);
    }
}
