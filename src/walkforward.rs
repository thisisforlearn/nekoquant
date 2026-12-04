//! Expanding walk-forward selection and a sealed final window.

use crate::backtest::{run_backtest, BacktestConfig, BacktestResult};
use crate::metrics::{compute, monthly_aggregate};
use crate::model::{Criterion, Metrics, Panel, Verdict};
use crate::stats::{deflated_sharpe, skew_kurt};
use anyhow::Result;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use statrs::distribution::{ContinuousCDF, Normal};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoldResult {
    pub train_start: i32,
    pub train_end: i32,
    pub test_start: i32,
    pub test_end: i32,
    pub selected: String,
    pub selected_params: crate::strategy::StrategyParams,
    pub train_sharpe: f64,
    pub train_cagr: f64,
    pub train_maxdd: f64,
    pub test_cagr: f64,
    pub test_sharpe: f64,
    pub test_maxdd: f64,
    pub bench_cagr: f64,
    pub bench_sharpe: f64,
    pub bench_maxdd: f64,
    pub test_days: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WalkForwardResult {
    pub folds: Vec<FoldResult>,
    pub oos_dates: Vec<i32>,
    pub oos_returns: Vec<f64>,
    pub benchmark_returns: Vec<f64>,
    pub metrics_daily: Metrics,
    pub metrics_monthly: Metrics,
    pub benchmark_daily: Metrics,
    pub benchmark_monthly: Metrics,
    pub verdict: Verdict,
    pub trials: usize,
    pub deflated_sharpe: f64,
    pub dsr_skew: f64,
    pub dsr_kurt: f64,
    pub monthly_returns: Vec<f64>,
}

fn crit(s: &Metrics, b: &Metrics) -> Criterion {
    Criterion {
        return_pass: s.cagr > b.cagr,
        sharpe_pass: s.sharpe > b.sharpe,
        drawdown_pass: s.max_drawdown < b.max_drawdown && s.max_drawdown <= 0.40,
    }
}

fn verdict(sm: &Metrics, bm: &Metrics, sd: &Metrics, bd: &Metrics) -> Verdict {
    let m = crit(sm, bm);
    let d = crit(sd, bd);
    let mut reasons = Vec::new();
    reasons.push(format!(
        "WF monthly CAGR {:.2}% vs {:.2}% -> {}",
        sm.cagr * 100.0,
        bm.cagr * 100.0,
        if m.return_pass { "PASS" } else { "FAIL" }
    ));
    reasons.push(format!(
        "WF monthly Sharpe {:.3} vs {:.3} -> {}",
        sm.sharpe,
        bm.sharpe,
        if m.sharpe_pass { "PASS" } else { "FAIL" }
    ));
    reasons.push(format!(
        "WF monthly maxDD {:.2}% vs {:.2}% -> {}",
        sm.max_drawdown * 100.0,
        bm.max_drawdown * 100.0,
        if m.drawdown_pass { "PASS" } else { "FAIL" }
    ));
    Verdict {
        pass: m.all(),
        monthly: m,
        daily: d,
        reasons,
    }
}

pub fn candidate_grid() -> Vec<crate::strategy::StrategyParams> {
    let weights = [
        (0.80, 0.10, 0.10),
        (0.70, 0.15, 0.15),
        (0.90, 0.05, 0.05),
        (0.70, 0.20, 0.10),
        (0.70, 0.10, 0.20),
    ];
    let mut out = Vec::new();
    for &(q, b, e) in &weights {
        for &lookback in &[126usize, 252usize] {
            for &vol_target in &[0.0f64, 0.10, 0.12] {
                out.push(crate::strategy::StrategyParams {
                    name: format!(
                        "WF q{:.0}/b{:.0}/e{:.0} lb{} vt{:.0}",
                        q * 100.0,
                        b * 100.0,
                        e * 100.0,
                        lookback,
                        vol_target * 100.0
                    ),
                    sleeves: vec![
                        crate::strategy::Sleeve {
                            ticker: "QQQ".into(),
                            weight: q,
                        },
                        crate::strategy::Sleeve {
                            ticker: "BTC".into(),
                            weight: b,
                        },
                        crate::strategy::Sleeve {
                            ticker: "ETH".into(),
                            weight: e,
                        },
                    ],
                    lookback,
                    vol_target,
                    vol_lookback: 20,
                    cash: "SHY".into(),
                });
            }
        }
    }
    out
}

fn score(m: &Metrics) -> f64 {
    if m.periods < 24 {
        return -100.0;
    }
    if m.max_drawdown <= 0.40 {
        m.sharpe
    } else {
        -10.0 - m.max_drawdown
    }
}

struct Selection {
    params: crate::strategy::StrategyParams,
    metrics: Metrics,
    trial_sharpes: Vec<f64>,
}

fn select(
    panel: &Panel,
    cfg: &BacktestConfig,
    grid: &[crate::strategy::StrategyParams],
) -> Result<Selection> {
    let results: Vec<Result<(crate::strategy::StrategyParams, Metrics, f64)>> = grid
        .par_iter()
        .map(|p| {
            let r = run_backtest(panel, p, cfg)?;
            let sr_per_obs = r.metrics_monthly.sharpe / 12.0_f64.sqrt();
            Ok((p.clone(), r.metrics_monthly, sr_per_obs))
        })
        .collect();

    let mut best: Option<(crate::strategy::StrategyParams, Metrics, f64)> = None;
    let mut trials = Vec::new();
    for item in results {
        let (p, m, sr) = item?;
        trials.push(sr);
        let s = score(&m);
        let better = match &best {
            None => true,
            Some((_, bm, _)) => {
                s > score(bm) || ((s - score(bm)).abs() < 1e-12 && m.cagr > bm.cagr)
            }
        };
        if better {
            best = Some((p, m, s));
        }
    }
    let (params, metrics, _) = best.ok_or_else(|| anyhow::anyhow!("empty candidate grid"))?;
    Ok(Selection {
        params,
        metrics,
        trial_sharpes: trials,
    })
}

/// Expand the training window one year at a time and trade the next calendar
/// year with the configuration selected on data available at that point.
pub fn run_walk_forward(
    panel: &Panel,
    cfg: &BacktestConfig,
    grid: &[crate::strategy::StrategyParams],
    first_test_year: i32,
) -> Result<WalkForwardResult> {
    let last_year = crate::dates::year_of(*panel.dates.last().unwrap_or(&2026));
    let mut folds = Vec::new();
    let mut oos_dates = Vec::new();
    let mut oos_returns = Vec::new();
    let mut oos_bench = Vec::new();
    let mut all_trial_sharpes = Vec::new();

    for year in first_test_year..=last_year {
        let train_end = (year - 1) * 10_000 + 12_31;
        if train_end <= cfg.start {
            continue;
        }
        let test_start = year * 10_000 + 101;
        let test_end = year * 10_000 + 12_31;
        if test_start > *panel.dates.last().unwrap_or(&0) {
            break;
        }

        let train_cfg = BacktestConfig {
            start: cfg.start,
            end: train_end,
            ..cfg.clone()
        };
        let sel = select(panel, &train_cfg, grid)?;
        let test_cfg = BacktestConfig {
            start: test_start,
            end: test_end,
            ..cfg.clone()
        };
        let test = run_backtest(panel, &sel.params, &test_cfg)?;
        if test.dates.is_empty() {
            continue;
        }
        all_trial_sharpes.extend(sel.trial_sharpes.iter().copied());
        oos_dates.extend(test.dates.iter().copied());
        oos_returns.extend(test.returns.iter().copied());
        oos_bench.extend(test.benchmark_returns.iter().copied());

        folds.push(FoldResult {
            train_start: cfg.start,
            train_end,
            test_start,
            test_end,
            selected: sel.params.name.clone(),
            selected_params: sel.params.clone(),
            train_sharpe: sel.metrics.sharpe,
            train_cagr: sel.metrics.cagr,
            train_maxdd: sel.metrics.max_drawdown,
            test_cagr: test.metrics_monthly.cagr,
            test_sharpe: test.metrics_monthly.sharpe,
            test_maxdd: test.metrics_monthly.max_drawdown,
            bench_cagr: test.benchmark_monthly.cagr,
            bench_sharpe: test.benchmark_monthly.sharpe,
            bench_maxdd: test.benchmark_monthly.max_drawdown,
            test_days: test.dates.len(),
        });
    }

    let (monthly_dates, monthly_returns) = monthly_aggregate(&oos_dates, &oos_returns);
    let (_, monthly_bench) = monthly_aggregate(&oos_dates, &oos_bench);
    let mut metrics_daily = compute(&oos_returns, 252.0, &oos_bench);
    let mut metrics_monthly = compute(&monthly_returns, 12.0, &monthly_bench);
    let benchmark_daily = compute(&oos_bench, 252.0, &oos_bench);
    let benchmark_monthly = compute(&monthly_bench, 12.0, &monthly_bench);
    metrics_daily.avg_turnover = 0.0;
    metrics_monthly.avg_turnover = 0.0;
    let _ = monthly_dates;

    let trials = all_trial_sharpes.len().max(grid.len() * folds.len().max(1));
    let mean = all_trial_sharpes.iter().sum::<f64>() / all_trial_sharpes.len().max(1) as f64;
    let var = if all_trial_sharpes.len() > 1 {
        all_trial_sharpes
            .iter()
            .map(|x| (x - mean) * (x - mean))
            .sum::<f64>()
            / (all_trial_sharpes.len() - 1) as f64
    } else {
        0.0
    };
    let (skew, kurt) = skew_kurt(&monthly_returns);
    let sr_per_obs = metrics_monthly.sharpe / 12.0_f64.sqrt();
    let dsr = deflated_sharpe(sr_per_obs, trials, var, monthly_returns.len(), skew, kurt);

    let v = verdict(
        &metrics_monthly,
        &benchmark_monthly,
        &metrics_daily,
        &benchmark_daily,
    );
    Ok(WalkForwardResult {
        folds,
        oos_dates,
        oos_returns,
        benchmark_returns: oos_bench,
        metrics_daily,
        metrics_monthly,
        benchmark_daily,
        benchmark_monthly,
        verdict: v,
        trials,
        deflated_sharpe: dsr,
        dsr_skew: skew,
        dsr_kurt: kurt,
        monthly_returns,
    })
}

/// Train on everything up to `train_end`, then evaluate once on the sealed
/// window. Returns the selected parameters, the test backtest, the trial count
/// and the deflated Sharpe ratio.
pub fn run_sealed(
    panel: &Panel,
    cfg: &BacktestConfig,
    grid: &[crate::strategy::StrategyParams],
    train_end: i32,
    test_start: i32,
    test_end: i32,
) -> Result<(
    crate::strategy::StrategyParams,
    BacktestResult,
    Metrics,
    usize,
    f64,
)> {
    let train_cfg = BacktestConfig {
        start: cfg.start,
        end: train_end,
        ..cfg.clone()
    };
    let sel = select(panel, &train_cfg, grid)?;
    let test_cfg = BacktestConfig {
        start: test_start,
        end: test_end,
        ..cfg.clone()
    };
    let test = run_backtest(panel, &sel.params, &test_cfg)?;

    let mean = sel.trial_sharpes.iter().sum::<f64>() / sel.trial_sharpes.len().max(1) as f64;
    let var = if sel.trial_sharpes.len() > 1 {
        sel.trial_sharpes
            .iter()
            .map(|x| (x - mean) * (x - mean))
            .sum::<f64>()
            / (sel.trial_sharpes.len() - 1) as f64
    } else {
        0.0
    };
    let (skew, kurt) = skew_kurt(&test.monthly_returns);
    let sr_per_obs = test.metrics_monthly.sharpe / 12.0_f64.sqrt();
    let dsr = deflated_sharpe(
        sr_per_obs,
        grid.len(),
        var,
        test.monthly_returns.len(),
        skew,
        kurt,
    );
    Ok((sel.params, test, sel.metrics, grid.len(), dsr))
}

/// Normal CDF convenience for report labels.
pub fn normal_cdf(x: f64) -> f64 {
    Normal::new(0.0, 1.0).map(|n| n.cdf(x)).unwrap_or(0.0)
}
