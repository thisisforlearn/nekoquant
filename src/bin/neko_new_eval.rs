//! Temporary, honest out-of-sample comparison for NekoGlobalCore vs SPY.
//! It reads the same engine as production and never tunes on the sealed window.
//! Post-hoc view and sealed check are reported separately; sealed is never used for selection.
use anyhow::Result;
use nekoquant::backtest::{run_backtest, BacktestConfig};
use nekoquant::data::load_panel;
use nekoquant::strategy::{NekoTrend, StrategyParams};

const UNIVERSE: &[&str] = &[
    "SPY", "QQQ", "EFA", "EEM", "TLT", "IEF", "GLD", "BTC", "ETH", "SHY",
];

fn cfg(start: i32, end: i32) -> BacktestConfig {
    BacktestConfig {
        start,
        end,
        etf_cost_bps: 15.0,
        crypto_cost_bps: 30.0,
    }
}

fn line(name: &str, r: &nekoquant::backtest::BacktestResult) {
    let m = &r.metrics_monthly;
    let b = &r.benchmark_monthly;
    println!(
        "{name}: CAGR {:.4} vs SPY {:.4} | Sharpe {:.4} vs {:.4} | maxDD {:.4} vs {:.4} | pass={}",
        m.cagr, b.cagr, m.sharpe, b.sharpe, m.max_drawdown, b.max_drawdown, r.verdict.pass
    );
}

fn main() -> Result<()> {
    let root = std::env::args().nth(1).unwrap_or_else(|| "data".into());
    let panel = load_panel(root.as_ref(), UNIVERSE, "SPY")?;
    let p = StrategyParams::neko_global_core();
    NekoTrend::new(p.clone())?;

    // Selected on nothing inside this run. Same fixed rule on all windows.
    for (name, c) in [
        ("TRAIN 2006-2015", cfg(20060101, 20151231)),
        ("POSTHOC 2016-2023", cfg(20160101, 20231231)),
        ("SEALED 20241201+", cfg(20241201, 20261231)),
    ] {
        let r = run_backtest(&panel, &p, &c)?;
        line(name, &r);
    }
    Ok(())
}
