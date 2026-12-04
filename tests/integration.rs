//! End-to-end checks on a small in-memory panel and the public API.

use nekoquant::backtest::{run_backtest, BacktestConfig};
use nekoquant::metrics;
use nekoquant::model::{AlignedAsset, AssetKind, Panel};
use nekoquant::strategy::{Sleeve, StrategyParams};

fn dates(n: usize) -> Vec<i32> {
    let mut out = Vec::with_capacity(n);
    let (mut y, mut m, mut d): (i32, usize, usize) = (2020, 1, 1);
    let days = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for _ in 0..n {
        out.push(y * 10000 + (m as i32) * 100 + d as i32);
        d += 1;
        if d > days[m - 1] {
            d = 1;
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
        }
    }
    out
}

fn panel(n: usize) -> Panel {
    let dates = dates(n);
    let mk = |drift: f64| {
        let mut open = Vec::with_capacity(n);
        let mut close = Vec::with_capacity(n);
        for i in 0..n {
            let p = 100.0 * (1.0 + drift).powi(i as i32);
            close.push(p);
            open.push(p);
        }
        (open, close)
    };
    let mut assets = std::collections::BTreeMap::new();
    for (t, k, drift) in [
        ("SPY", AssetKind::Benchmark, 0.0003),
        ("AAA", AssetKind::Etf, 0.0010),
        ("SHY", AssetKind::Etf, 0.00005),
    ] {
        let (open, close) = mk(drift);
        assets.insert(
            t.to_string(),
            AlignedAsset {
                ticker: t.into(),
                kind: k,
                open,
                close,
            },
        );
    }
    Panel {
        dates,
        assets,
        benchmark: "SPY".into(),
    }
}

fn strategy() -> StrategyParams {
    StrategyParams {
        name: "AAA trend".into(),
        sleeves: vec![Sleeve {
            ticker: "AAA".into(),
            weight: 1.0,
        }],
        lookback: 10,
        vol_target: 0.0,
        vol_lookback: 10,
        cash: "SHY".into(),
    }
}

#[test]
fn backtest_is_finite_costed_and_complete() {
    let p = panel(260);
    let cfg = BacktestConfig {
        start: 20200301,
        end: 20201201,
        ..BacktestConfig::default()
    };
    let r = run_backtest(&p, &strategy(), &cfg).unwrap();
    assert!(!r.returns.is_empty());
    assert!(r.returns.iter().all(|x| x.is_finite()));
    assert_eq!(r.returns.len(), r.dates.len());
    assert_eq!(r.returns.len(), r.benchmark_returns.len());
    assert_eq!(r.verdict.reasons.len(), 6);
    assert_eq!(r.equity.len(), r.returns.len());
    for w in r.equity.windows(2) {
        assert!(w[0].is_finite() && w[1].is_finite());
    }
    // Strongly rising asset: strategy should compound positively.
    assert!(r.equity.last().copied().unwrap_or(0.0) > 1.0);
}

#[test]
fn benchmark_return_matches_open_to_open() {
    let p = panel(200);
    let cfg = BacktestConfig {
        start: 20200301,
        end: 20200901,
        ..BacktestConfig::default()
    };
    let r = run_backtest(&p, &strategy(), &cfg).unwrap();
    let a = &p.assets["SPY"];
    for (i, &d) in r.dates.iter().enumerate() {
        let idx = p.dates.iter().position(|x| *x == d).unwrap();
        let expected = a.open[idx + 1] / a.open[idx] - 1.0;
        assert!((r.benchmark_returns[i] - expected).abs() < 1e-12);
    }
}

#[test]
fn metrics_agree_with_manual_compounding() {
    let r = [0.10, -0.05, 0.02, 0.0];
    let m = metrics::compute(&r, 12.0, &r);
    let wealth = 1.10_f64 * 0.95 * 1.02;
    assert!((m.total_return - (wealth - 1.0)).abs() < 1e-12);
    assert!((m.cagr - (wealth.powf(12.0 / 4.0) - 1.0)).abs() < 1e-12);
    assert!(m.max_drawdown >= 0.0 && m.max_drawdown <= 1.0);
}

#[test]
fn weights_must_sum_to_one_and_be_non_negative() {
    let mut p = strategy();
    p.sleeves.push(Sleeve {
        ticker: "SPY".into(),
        weight: 0.2,
    });
    assert!(p.validate().is_err());
    let mut q = strategy();
    q.sleeves[0].weight = -0.5;
    assert!(q.validate().is_err());
    assert!(strategy().validate().is_ok());
}

#[test]
fn failed_control_and_headline_books_are_valid() {
    assert!(StrategyParams::nekotrend().validate().is_ok());
    assert!(StrategyParams::diversified_failed().validate().is_ok());
}
