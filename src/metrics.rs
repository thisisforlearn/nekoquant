//! Performance statistics. Pure functions; no I/O.

use crate::model::Metrics;

const EPS: f64 = 1e-18;

fn finite(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

pub fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        0.0
    } else {
        xs.iter().sum::<f64>() / xs.len() as f64
    }
}

/// Largest peak-to-trough decline of a wealth path starting at 1.0.
pub fn max_drawdown(returns: &[f64]) -> f64 {
    let mut wealth = 1.0_f64;
    let mut peak = 1.0_f64;
    let mut worst = 0.0_f64;
    for &raw in returns {
        let r = finite(raw);
        let g = 1.0 + r;
        wealth = if g > 0.0 { wealth * g } else { 0.0 };
        if !wealth.is_finite() {
            wealth = 0.0;
        }
        if wealth > peak {
            peak = wealth;
        }
        if peak > 0.0 {
            let dd = (peak - wealth) / peak;
            if dd.is_finite() && dd > worst {
                worst = dd;
            }
        }
    }
    if worst < 1e-12 {
        0.0
    } else {
        worst
    }
}

/// Newey–West (HAC) t-statistic of the mean, Bartlett weights.
pub fn newey_west_t(excess: &[f64], lags: usize) -> f64 {
    let n = excess.len();
    if n < 2 {
        return 0.0;
    }
    let mu = mean(excess);
    let dev: Vec<f64> = excess.iter().map(|v| finite(*v) - mu).collect();
    let nf = n as f64;
    let mut var = dev.iter().map(|d| d * d).sum::<f64>() / nf;
    for l in 1..=lags {
        if l >= n {
            break;
        }
        let mut gamma = 0.0;
        for i in l..n {
            gamma += dev[i] * dev[i - l];
        }
        gamma /= nf;
        let w = 1.0 - l as f64 / (lags as f64 + 1.0);
        var += 2.0 * w * gamma;
    }
    if !var.is_finite() {
        return 0.0;
    }
    let se = (var.max(EPS) / nf).sqrt();
    if se <= 0.0 || !se.is_finite() {
        0.0
    } else {
        mu / se
    }
}

/// Compute all statistics for a return series measured at `periods_per_year`.
pub fn compute(returns: &[f64], periods_per_year: f64, benchmark: &[f64]) -> Metrics {
    let n = returns.len();
    if n == 0 {
        return Metrics::default();
    }
    let r: Vec<f64> = returns.iter().map(|v| finite(*v)).collect();
    let nf = n as f64;

    let mut wealth = 1.0_f64;
    for &x in &r {
        let g = 1.0 + x;
        wealth = if g > 0.0 { wealth * g } else { 0.0 };
        if !wealth.is_finite() {
            wealth = 0.0;
        }
    }
    let total_return = (wealth - 1.0).max(-1.0);
    let cagr = if wealth > 0.0 {
        let c = wealth.powf(periods_per_year / nf) - 1.0;
        if c.is_finite() {
            c
        } else {
            0.0
        }
    } else {
        -1.0
    };

    let mu = mean(&r);
    let ann_vol = if n > 1 {
        let var = r.iter().map(|x| (x - mu) * (x - mu)).sum::<f64>() / (nf - 1.0);
        let v = var.sqrt() * periods_per_year.sqrt();
        if v.is_finite() {
            v
        } else {
            0.0
        }
    } else {
        0.0
    };
    let sharpe = if ann_vol > 1e-12 {
        mu * periods_per_year / ann_vol
    } else {
        0.0
    };

    let downside_sq = r.iter().map(|x| x.min(0.0).powi(2)).sum::<f64>() / nf;
    let downside = downside_sq.sqrt() * periods_per_year.sqrt();
    let sortino = if downside > 1e-12 {
        mu * periods_per_year / downside
    } else {
        0.0
    };

    let dd = max_drawdown(&r);
    let calmar = if dd > 1e-12 { cagr / dd } else { 0.0 };

    let best = r.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let worst = r.iter().copied().fold(f64::INFINITY, f64::min);
    let hits = r.iter().filter(|x| **x > 0.0).count() as f64 / nf;

    let m = n.min(benchmark.len());
    let excess: Vec<f64> = (0..m).map(|i| r[i] - finite(benchmark[i])).collect();
    let lags = if periods_per_year >= 200.0 { 5 } else { 3 };

    Metrics {
        cagr,
        ann_vol,
        sharpe,
        sortino,
        max_drawdown: dd,
        calmar,
        total_return,
        best_period: if best.is_finite() { best } else { 0.0 },
        worst_period: if worst.is_finite() { worst } else { 0.0 },
        periods: n,
        excess_t_stat: newey_west_t(&excess, lags),
        hit_rate: hits,
        avg_turnover: 0.0,
        avg_exposure: 0.0,
    }
}

/// Compound daily returns into calendar months. Returns `(YYYYMM, monthly_return)`.
pub fn monthly_aggregate(dates: &[i32], returns: &[f64]) -> (Vec<i32>, Vec<f64>) {
    let mut out_dates = Vec::new();
    let mut out_returns = Vec::new();
    let mut current = i32::MIN;
    let mut acc = 1.0_f64;
    for (&d, &r) in dates.iter().zip(returns.iter()) {
        let m = crate::dates::month_of(d);
        if m != current {
            if current != i32::MIN {
                out_dates.push(current);
                out_returns.push(acc - 1.0);
            }
            current = m;
            acc = 1.0;
        }
        acc *= 1.0 + finite(r);
    }
    if current != i32::MIN {
        out_dates.push(current);
        out_returns.push(acc - 1.0);
    }
    (out_dates, out_returns)
}

/// Compounded equity curve from returns.
pub fn equity_curve(returns: &[f64]) -> Vec<f64> {
    let mut w = 1.0_f64;
    let mut out = Vec::with_capacity(returns.len());
    for &r in returns {
        w *= 1.0 + finite(r);
        if !w.is_finite() {
            w = 0.0;
        }
        out.push(w);
    }
    out
}

/// Drawdown at each point of an equity curve.
pub fn drawdown_curve(equity: &[f64]) -> Vec<f64> {
    let mut peak = 1.0_f64;
    let mut out = Vec::with_capacity(equity.len());
    for &w in equity {
        peak = peak.max(w);
        out.push(if peak > 0.0 { (peak - w) / peak } else { 0.0 });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_series() {
        let m = compute(&[0.0; 12], 12.0, &[0.0; 12]);
        assert!(m.cagr.abs() < 1e-12);
        assert!(m.sharpe.abs() < 1e-12);
        assert_eq!(m.periods, 12);
    }

    #[test]
    fn known_drawdown() {
        assert!((max_drawdown(&[0.1, -0.2, 0.05]) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn monthly_compounding() {
        let dates = vec![20260105, 20260120, 20260203];
        let rets = vec![0.10, -0.05, 0.02];
        let (m, r) = monthly_aggregate(&dates, &rets);
        assert_eq!(m, vec![202601, 202602]);
        assert!((r[0] - (1.10 * 0.95 - 1.0)).abs() < 1e-12);
        assert!((r[1] - 0.02).abs() < 1e-12);
    }

    #[test]
    fn newey_west_positive() {
        let t = newey_west_t(&[0.01; 60], 3);
        assert!(t > 100.0);
    }
}
