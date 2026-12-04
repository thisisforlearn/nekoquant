//! Selection-bias and uncertainty statistics.

use statrs::distribution::{ContinuousCDF, Normal};

use rayon::prelude::*;

/// Euler–Mascheroni constant.
const GAMMA: f64 = std::f64::consts::EULER_GAMMA;

/// Deflated Sharpe Ratio (Bailey & López de Prado, 2014).
///
/// `sr` is the selected strategy's non-annualised Sharpe (per observation),
/// `n_trials` the number of independent configurations searched, `sr_variance`
/// the cross-sectional variance of the trial Sharpes, `n_obs` the number of
/// return observations, `skew` and `kurt` the sample skewness and raw kurtosis.
pub fn deflated_sharpe(
    sr: f64,
    n_trials: usize,
    sr_variance: f64,
    n_obs: usize,
    skew: f64,
    kurt: f64,
) -> f64 {
    if n_obs < 3 || n_trials == 0 || !sr.is_finite() {
        return 0.0;
    }
    let normal = Normal::new(0.0, 1.0).expect("standard normal");
    let n = n_trials as f64;
    let e = std::f64::consts::E;
    let sr0 = if n_trials == 1 {
        0.0
    } else {
        let z1 = normal.inverse_cdf(1.0 - 1.0 / n);
        let z2 = normal.inverse_cdf(1.0 - 1.0 / (n * e));
        sr_variance.max(0.0).sqrt() * ((1.0 - GAMMA) * z1 + GAMMA * z2)
    };
    let denom = 1.0 - skew * sr + (kurt - 1.0) / 4.0 * sr * sr;
    if denom <= 0.0 || !denom.is_finite() {
        return 0.0;
    }
    let z = (sr - sr0) * ((n_obs - 1) as f64).sqrt() / denom.sqrt();
    if z.is_finite() {
        normal.cdf(z)
    } else {
        0.0
    }
}

/// Sample skewness and raw kurtosis of a return series.
pub fn skew_kurt(xs: &[f64]) -> (f64, f64) {
    let n = xs.len();
    if n < 3 {
        return (0.0, 3.0);
    }
    let mu = xs.iter().sum::<f64>() / n as f64;
    let m2 = xs.iter().map(|x| (x - mu).powi(2)).sum::<f64>() / n as f64;
    if m2 <= 1e-18 {
        return (0.0, 3.0);
    }
    let m3 = xs.iter().map(|x| (x - mu).powi(3)).sum::<f64>() / n as f64;
    let m4 = xs.iter().map(|x| (x - mu).powi(4)).sum::<f64>() / n as f64;
    (m3 / m2.powf(1.5), m4 / (m2 * m2))
}

/// Small deterministic xorshift so bootstrap results are reproducible.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

/// Stationary bootstrap confidence interval for the annualised Sharpe ratio.
///
/// Blocks have a geometric length with mean `block`. Returns `(5th, 50th, 95th)`
/// percentiles. This is a CPU implementation; `--bootstrap` controls the count.
pub fn bootstrap_sharpe(
    returns: &[f64],
    periods_per_year: f64,
    n_paths: usize,
    block: usize,
    seed: u64,
) -> (f64, f64, f64) {
    let n = returns.len();
    if n < 10 || n_paths == 0 {
        return (0.0, 0.0, 0.0);
    }
    let mut sharpes: Vec<f64> = (0..n_paths)
        .into_par_iter()
        .map(|p| {
            let mut rng = Rng::new(seed + p as u64 * 2_654_435_761);
            let mut sample = Vec::with_capacity(n);
            while sample.len() < n {
                let start = rng.below(n);
                let len = if block <= 1 {
                    1
                } else {
                    // geometric with mean `block`
                    let u = rng.next_f64().max(1e-12);
                    (u.ln() / (1.0 - 1.0 / block as f64).ln()).ceil() as usize
                }
                .clamp(1, block.max(1).saturating_mul(4));
                for k in 0..len {
                    if sample.len() >= n {
                        break;
                    }
                    sample.push(returns[(start + k) % n]);
                }
            }
            let mu = sample.iter().sum::<f64>() / n as f64;
            let var = sample.iter().map(|x| (x - mu).powi(2)).sum::<f64>() / (n as f64 - 1.0);
            let sd = var.sqrt();
            if sd > 1e-12 {
                mu / sd * periods_per_year.sqrt()
            } else {
                0.0
            }
        })
        .collect();
    sharpes.sort_by(f64::total_cmp);
    let q = |p: f64| sharpes[((sharpes.len() - 1) as f64 * p).round() as usize];
    (q(0.05), q(0.50), q(0.95))
}

/// Bootstrap confidence interval for maximum drawdown.
pub fn bootstrap_drawdown(
    returns: &[f64],
    n_paths: usize,
    block: usize,
    seed: u64,
) -> (f64, f64, f64) {
    let n = returns.len();
    if n < 10 || n_paths == 0 {
        return (0.0, 0.0, 0.0);
    }
    let mut dds: Vec<f64> = (0..n_paths)
        .into_par_iter()
        .map(|p| {
            let mut rng = Rng::new(seed + p as u64 * 1_000_003);
            let mut sample = Vec::with_capacity(n);
            while sample.len() < n {
                let start = rng.below(n);
                let len = if block <= 1 {
                    1
                } else {
                    let u = rng.next_f64().max(1e-12);
                    (u.ln() / (1.0 - 1.0 / block as f64).ln()).ceil() as usize
                }
                .clamp(1, block.max(1).saturating_mul(4));
                for k in 0..len {
                    if sample.len() >= n {
                        break;
                    }
                    sample.push(returns[(start + k) % n]);
                }
            }
            crate::metrics::max_drawdown(&sample)
        })
        .collect();
    dds.sort_by(f64::total_cmp);
    let q = |p: f64| dds[((dds.len() - 1) as f64 * p).round() as usize];
    (q(0.05), q(0.50), q(0.95))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsr_single_trial_and_zero_block_do_not_break() {
        let d = deflated_sharpe(0.1, 1, 0.0, 120, 0.0, 3.0);
        assert!((0.0..=1.0).contains(&d));
        let r: Vec<f64> = (0..200).map(|i| ((i as f64) * 0.1).sin() * 0.02).collect();
        let _ = bootstrap_sharpe(&r, 12.0, 10, 0, 42);
        let _ = bootstrap_drawdown(&r, 10, 0, 42);
    }

    #[test]
    fn dsr_in_unit_interval() {
        let d = deflated_sharpe(0.1, 30, 0.002, 120, -0.5, 5.0);
        assert!((0.0..=1.0).contains(&d));
    }

    #[test]
    fn bootstrap_is_deterministic() {
        let r: Vec<f64> = (0..200).map(|i| ((i as f64) * 0.1).sin() * 0.02).collect();
        let a = bootstrap_sharpe(&r, 12.0, 200, 6, 42);
        let b = bootstrap_sharpe(&r, 12.0, 200, 6, 42);
        assert_eq!(a, b);
        assert!(a.0 <= a.2);
    }
}
