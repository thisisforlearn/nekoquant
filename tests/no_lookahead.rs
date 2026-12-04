//! The invariant that matters most: a decision at date `t` may only use data
//! dated at or before `t - 1`, and corrupting the future must not change the
//! past. These tests build a synthetic panel in memory; they never touch disk.

use nekoquant::backtest::{run_backtest, BacktestConfig};
use nekoquant::model::{AlignedAsset, AssetKind, Panel};
use nekoquant::strategy::{Sleeve, StrategyParams};
use std::collections::BTreeMap;

fn date_at(index: usize) -> i32 {
    let days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let (mut y, mut m, mut d) = (2018, 0usize, 1);
    for _ in 0..index {
        d += 1;
        if d > days[m] {
            d = 1;
            m += 1;
            if m == 12 {
                m = 0;
                y += 1;
            }
        }
    }
    y * 10000 + (m as i32 + 1) * 100 + d
}

fn series(n: usize, drift: f64, wave: f64, phase: f64) -> (Vec<f64>, Vec<f64>) {
    let mut open = Vec::with_capacity(n);
    let mut close = Vec::with_capacity(n);
    for i in 0..n {
        let p =
            100.0 * (1.0 + drift).powi(i as i32) * (1.0 + wave * ((i as f64) / 9.0 + phase).sin());
        close.push(p);
        open.push(p * (1.0 + 0.002 * ((i as f64) / 5.0 + phase).cos()));
    }
    (open, close)
}

fn synthetic_panel(n: usize) -> Panel {
    let dates: Vec<i32> = (0..n).map(date_at).collect();
    let (spy_o, spy_c) = series(n, 0.0004, 0.02, 0.0);
    let (aaa_o, aaa_c) = series(n, 0.0011, 0.015, 0.7);
    let (bbb_o, bbb_c) = series(n, 0.0002, 0.025, 1.9);
    let (shy_o, shy_c) = series(n, 0.00004, 0.0005, 0.3);
    let mut assets = BTreeMap::new();
    let mut add = |ticker: &str, kind: AssetKind, open: Vec<f64>, close: Vec<f64>| {
        assets.insert(
            ticker.to_string(),
            AlignedAsset {
                ticker: ticker.to_string(),
                kind,
                open,
                close,
            },
        );
    };
    add("SPY", AssetKind::Benchmark, spy_o, spy_c);
    add("AAA", AssetKind::Etf, aaa_o, aaa_c);
    add("BBB", AssetKind::Etf, bbb_o, bbb_c);
    add("SHY", AssetKind::Etf, shy_o, shy_c);
    Panel {
        dates,
        assets,
        benchmark: "SPY".to_string(),
    }
}

fn params() -> StrategyParams {
    StrategyParams {
        name: "test".into(),
        sleeves: vec![
            Sleeve {
                ticker: "AAA".into(),
                weight: 0.5,
            },
            Sleeve {
                ticker: "BBB".into(),
                weight: 0.5,
            },
        ],
        lookback: 20,
        vol_target: 0.0,
        vol_lookback: 10,
        cash: "SHY".into(),
    }
}

#[test]
fn corrupting_future_prices_does_not_change_past_returns() {
    let n = 420;
    let mut panel = synthetic_panel(n);
    let cfg = BacktestConfig {
        start: 20180601,
        end: 20191101,
        ..BacktestConfig::default()
    };
    let base = run_backtest(&panel, &params(), &cfg).unwrap();

    // Corrupt every price whose date is after index 220.
    let dates = panel.dates.clone();
    let cutoff = dates[220];
    for asset in panel.assets.values_mut() {
        for (i, &date) in dates.iter().enumerate() {
            if date > cutoff {
                asset.close[i] *= 1000.0;
                asset.open[i] *= 1000.0;
            }
        }
    }
    let corrupted = run_backtest(&panel, &params(), &cfg).unwrap();

    // Execution at t uses the open of t+1, so the return at index 220 itself is
    // allowed to change. Everything strictly before it must be identical.
    for i in 0..base.returns.len() {
        if base.dates[i] >= cutoff {
            break;
        }
        assert_eq!(
            base.returns[i].to_bits(),
            corrupted.returns[i].to_bits(),
            "future corruption changed the return at {}",
            base.dates[i]
        );
    }
    assert!(base.returns.iter().all(|r| r.is_finite()));
}

#[test]
fn exposure_never_exceeds_one() {
    let panel = synthetic_panel(300);
    let cfg = BacktestConfig {
        start: 20180701,
        end: 20190501,
        ..BacktestConfig::default()
    };
    let r = run_backtest(&panel, &params(), &cfg).unwrap();
    assert!(r.exposure.iter().all(|e| *e <= 1.0 + 1e-9));
    assert!(r.exposure.iter().all(|e| *e >= 0.0));
    assert!(r
        .holdings
        .iter()
        .all(|h| h.weights.values().sum::<f64>() <= 1.0 + 1e-9));
}

#[test]
fn costs_reduce_compounded_wealth() {
    let panel = synthetic_panel(300);
    let start = 20180701;
    let end = 20190501;
    let cheap = BacktestConfig {
        start,
        end,
        etf_cost_bps: 0.0,
        crypto_cost_bps: 0.0,
    };
    let dear = BacktestConfig {
        start,
        end,
        etf_cost_bps: 200.0,
        crypto_cost_bps: 400.0,
    };
    let a = run_backtest(&panel, &params(), &cheap).unwrap();
    let b = run_backtest(&panel, &params(), &dear).unwrap();
    let wa: f64 = a.returns.iter().map(|r| 1.0 + r).product();
    let wb: f64 = b.returns.iter().map(|r| 1.0 + r).product();
    assert!(wa > wb, "higher costs should lower wealth: {wa} vs {wb}");
}

#[test]
fn signal_only_uses_closes_at_or_before_t() {
    let panel = synthetic_panel(120);
    let p = params();
    let t = 80;
    let before = p.signal_on(&panel, "AAA", t);
    let mut future = panel.clone();
    let a = future.assets.get_mut("AAA").unwrap();
    for value in a.close.iter_mut().take(120).skip(t + 1) {
        *value *= 100.0;
    }
    assert_eq!(before, p.signal_on(&future, "AAA", t));
}

#[test]
fn monthly_returns_recompound_to_total() {
    let panel = synthetic_panel(320);
    let cfg = BacktestConfig {
        start: 20180601,
        end: 20190901,
        ..BacktestConfig::default()
    };
    let r = run_backtest(&panel, &params(), &cfg).unwrap();
    let daily: f64 = r.returns.iter().map(|x| 1.0 + x).product();
    let monthly: f64 = r.monthly_returns.iter().map(|x| 1.0 + x).product();
    assert!((daily - monthly).abs() < 1e-9, "{daily} vs {monthly}");
    assert_eq!(r.monthly_returns.len(), r.month_table.len());
}
