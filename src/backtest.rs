//! Daily portfolio simulation with next-open execution and monthly rebalancing.

use crate::metrics::{compute, drawdown_curve, equity_curve, monthly_aggregate};
use crate::model::{Criterion, HoldingsSnapshot, Metrics, MonthRow, Panel, Verdict};
use crate::strategy::StrategyParams;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BacktestConfig {
    pub start: i32,
    pub end: i32,
    pub etf_cost_bps: f64,
    pub crypto_cost_bps: f64,
}

impl Default for BacktestConfig {
    fn default() -> Self {
        Self {
            start: 20060101,
            end: 20261231,
            etf_cost_bps: 15.0,
            crypto_cost_bps: 30.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BacktestResult {
    pub params: StrategyParams,
    pub start: i32,
    pub end: i32,
    pub dates: Vec<i32>,
    pub returns: Vec<f64>,
    pub benchmark_returns: Vec<f64>,
    pub equity: Vec<f64>,
    pub benchmark_equity: Vec<f64>,
    pub drawdown: Vec<f64>,
    pub monthly_dates: Vec<i32>,
    pub monthly_returns: Vec<f64>,
    pub monthly_benchmark: Vec<f64>,
    pub metrics_daily: Metrics,
    pub metrics_monthly: Metrics,
    pub benchmark_daily: Metrics,
    pub benchmark_monthly: Metrics,
    pub verdict: Verdict,
    pub holdings: Vec<HoldingsSnapshot>,
    pub turnover: Vec<f64>,
    pub exposure: Vec<f64>,
    pub month_table: Vec<MonthRow>,
}

fn criterion(s: &Metrics, b: &Metrics) -> Criterion {
    Criterion {
        return_pass: s.cagr > b.cagr,
        sharpe_pass: s.sharpe > b.sharpe,
        drawdown_pass: s.max_drawdown < b.max_drawdown && s.max_drawdown <= 0.40,
    }
}

fn push_reason(reasons: &mut Vec<String>, label: &str, s: f64, b: f64, pass: bool, pct: bool) {
    let (sv, bv) = if pct {
        (format!("{:.2}%", s * 100.0), format!("{:.2}%", b * 100.0))
    } else {
        (format!("{:.3}", s), format!("{:.3}", b))
    };
    reasons.push(format!(
        "{label}: {sv} vs {bv} -> {}",
        if pass { "PASS" } else { "FAIL" }
    ));
}

/// Run the strategy. Every decision at the open of day `t` uses only closes at
/// or before day `t - 1`; the return is measured from the open of `t` to the
/// open of `t + 1`.
pub fn run_backtest(
    panel: &Panel,
    params: &StrategyParams,
    cfg: &BacktestConfig,
) -> Result<BacktestResult> {
    params.validate()?;
    if panel.len() < 3 {
        anyhow::bail!("panel is too short");
    }
    // `index_of_date` returns the first date >= cfg.start. Do not clamp `start`
    // downward to the panel end; an empty/overrunning window must bail instead.
    let start = panel.index_of_date(cfg.start).max(1);
    let after_end = panel
        .dates
        .partition_point(|&d| d <= cfg.end)
        .min(panel.len());
    // A day-t return uses the open on day t+1. Cap t+1 <= the last day in the
    // requested window so selection never sees one return from outside it.
    let end_excl = after_end.saturating_sub(1).min(panel.len() - 1);
    if end_excl <= start + 1 {
        anyhow::bail!("backtest window is empty");
    }

    let mut current: BTreeMap<String, f64> = params
        .sleeves
        .iter()
        .map(|s| (s.ticker.clone(), 0.0))
        .collect();
    // Signal-driven, pre-volatility-scaling target. The volatility ceiling is
    // applied on top of this every day, so a volatility spike de-risks the book
    // immediately instead of waiting for the next month-end.
    let mut nominal: BTreeMap<String, f64> = current.clone();

    let mut dates = Vec::with_capacity(end_excl - start);
    let mut returns = Vec::with_capacity(end_excl - start);
    let mut benchmark_returns = Vec::with_capacity(end_excl - start);
    let mut turnover = Vec::with_capacity(end_excl - start);
    let mut exposure = Vec::with_capacity(end_excl - start);
    let mut holdings = Vec::new();

    for t in start..end_excl {
        let sig = t - 1;
        let is_rebalance =
            t == start || crate::dates::month_changed(panel.dates[t - 1], panel.dates[t]);
        let scale_today = params.scale(panel, sig);

        for s in &params.sleeves {
            let tradable = panel.asset(&s.ticker).and_then(|a| a.open_at(t)).is_some();
            let on = params.signal_on(panel, &s.ticker, sig) && tradable;
            let slot = nominal.entry(s.ticker.clone()).or_insert(0.0);
            if is_rebalance {
                *slot = if on { s.weight } else { 0.0 };
            } else if !on {
                *slot = 0.0;
            } else if *slot <= 1e-12 {
                *slot = s.weight;
            }
        }

        let mut target: BTreeMap<String, f64> = params
            .sleeves
            .iter()
            .map(|s| {
                let w = nominal.get(&s.ticker).copied().unwrap_or(0.0) * scale_today;
                (s.ticker.clone(), w)
            })
            .collect();

        // Never lever: cap the risky book at 100%.
        let sum: f64 = target.values().sum();
        if sum > 1.0 && sum.is_finite() {
            for v in target.values_mut() {
                *v /= sum;
            }
        }

        // One-way cost on the risky legs. Moving to cash is a sale of the risky
        // leg, so the cost is already included in |delta weight|.
        let mut cost = 0.0;
        let mut traded = 0.0;
        for s in &params.sleeves {
            let now = target.get(&s.ticker).copied().unwrap_or(0.0);
            let prev = current.get(&s.ticker).copied().unwrap_or(0.0);
            let dw = (now - prev).abs();
            traded += dw;
            cost +=
                dw * panel.cost_bps(&s.ticker, cfg.etf_cost_bps, cfg.crypto_cost_bps) / 10_000.0;
        }
        current = target;
        let gross_exposure: f64 = current.values().sum();

        let mut gross = 0.0;
        let mut asset_returns: BTreeMap<String, f64> = BTreeMap::new();
        for s in &params.sleeves {
            let w = current.get(&s.ticker).copied().unwrap_or(0.0);
            if w <= 0.0 {
                continue;
            }
            if let Some(r) = panel.asset(&s.ticker).and_then(|a| a.open_return(t)) {
                gross += w * r;
                asset_returns.insert(s.ticker.clone(), r);
            }
        }
        let cash_weight = (1.0 - gross_exposure).max(0.0);
        let cash_return = panel
            .asset(&params.cash)
            .and_then(|a| a.open_return(t))
            .unwrap_or(0.0);
        gross += cash_weight * cash_return;
        let net = gross - cost;

        // Drift the weights so tomorrow's turnover is measured against the
        // actual portfolio, not the stale target. The no-leverage denominator
        // uses total portfolio return before costs are paid from cash; otherwise
        // a cost can transiently make risky weights exceed 100%.
        if gross > -1.0 {
            let denom = 1.0 + gross;
            for s in &params.sleeves {
                let w = current.get(&s.ticker).copied().unwrap_or(0.0);
                let r = asset_returns.get(&s.ticker).copied().unwrap_or(0.0);
                current.insert(s.ticker.clone(), w * (1.0 + r) / denom);
            }
        }

        if is_rebalance {
            holdings.push(HoldingsSnapshot {
                date: panel.dates[t],
                weights: current.clone(),
                cash: (1.0 - current.values().sum::<f64>()).max(0.0),
            });
        }

        dates.push(panel.dates[t]);
        returns.push(net);
        benchmark_returns.push(
            panel
                .asset(&panel.benchmark)
                .and_then(|a| a.open_return(t))
                .unwrap_or(0.0),
        );
        turnover.push(traded);
        exposure.push(gross_exposure);
    }

    let equity = equity_curve(&returns);
    let benchmark_equity = equity_curve(&benchmark_returns);
    let drawdown = drawdown_curve(&equity);

    let (monthly_dates, monthly_returns) = monthly_aggregate(&dates, &returns);
    let (_, monthly_benchmark) = monthly_aggregate(&dates, &benchmark_returns);

    let mut metrics_daily = compute(&returns, 252.0, &benchmark_returns);
    let mut metrics_monthly = compute(&monthly_returns, 12.0, &monthly_benchmark);
    let benchmark_daily = compute(&benchmark_returns, 252.0, &benchmark_returns);
    let benchmark_monthly = compute(&monthly_benchmark, 12.0, &monthly_benchmark);
    metrics_daily.avg_turnover = if turnover.is_empty() {
        0.0
    } else {
        turnover.iter().sum::<f64>() / turnover.len() as f64
    };
    metrics_monthly.avg_turnover = metrics_daily.avg_turnover;
    metrics_daily.avg_exposure = if exposure.is_empty() {
        0.0
    } else {
        exposure.iter().sum::<f64>() / exposure.len() as f64
    };
    metrics_monthly.avg_exposure = metrics_daily.avg_exposure;

    let mcrit = criterion(&metrics_monthly, &benchmark_monthly);
    let dcrit = criterion(&metrics_daily, &benchmark_daily);
    let mut reasons = Vec::new();
    push_reason(
        &mut reasons,
        "Monthly CAGR",
        metrics_monthly.cagr,
        benchmark_monthly.cagr,
        mcrit.return_pass,
        true,
    );
    push_reason(
        &mut reasons,
        "Monthly Sharpe",
        metrics_monthly.sharpe,
        benchmark_monthly.sharpe,
        mcrit.sharpe_pass,
        false,
    );
    push_reason(
        &mut reasons,
        "Monthly maxDD",
        metrics_monthly.max_drawdown,
        benchmark_monthly.max_drawdown,
        mcrit.drawdown_pass,
        true,
    );
    push_reason(
        &mut reasons,
        "Daily CAGR",
        metrics_daily.cagr,
        benchmark_daily.cagr,
        dcrit.return_pass,
        true,
    );
    push_reason(
        &mut reasons,
        "Daily Sharpe",
        metrics_daily.sharpe,
        benchmark_daily.sharpe,
        dcrit.sharpe_pass,
        false,
    );
    push_reason(
        &mut reasons,
        "Daily maxDD",
        metrics_daily.max_drawdown,
        benchmark_daily.max_drawdown,
        dcrit.drawdown_pass,
        true,
    );

    let mut month_table = Vec::with_capacity(monthly_dates.len());
    let mut peak = 1.0_f64;
    let mut wealth = 1.0_f64;
    for i in 0..monthly_dates.len() {
        wealth *= 1.0 + monthly_returns[i];
        peak = peak.max(wealth);
        month_table.push(MonthRow {
            month: monthly_dates[i],
            strategy: monthly_returns[i],
            benchmark: monthly_benchmark.get(i).copied().unwrap_or(0.0),
            drawdown: if peak > 0.0 {
                (peak - wealth) / peak
            } else {
                0.0
            },
        });
    }

    Ok(BacktestResult {
        params: params.clone(),
        start: dates.first().copied().unwrap_or(cfg.start),
        end: dates.last().copied().unwrap_or(cfg.end),
        dates,
        returns,
        benchmark_returns,
        equity,
        benchmark_equity,
        drawdown,
        monthly_dates,
        monthly_returns,
        monthly_benchmark,
        metrics_daily,
        metrics_monthly,
        benchmark_daily,
        benchmark_monthly,
        verdict: Verdict {
            pass: mcrit.all(),
            monthly: mcrit,
            daily: dcrit,
            reasons,
        },
        holdings,
        turnover,
        exposure,
        month_table,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_costs_are_positive() {
        let c = BacktestConfig::default();
        assert!(c.etf_cost_bps > 0.0);
        assert!(c.crypto_cost_bps > c.etf_cost_bps);
    }
}
