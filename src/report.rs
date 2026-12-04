//! JSON, Markdown and CSV report generation.

use crate::backtest::BacktestResult;
use crate::model::Metrics;
use crate::strategy::StrategyParams;
use crate::walkforward::WalkForwardResult;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Metadata {
    pub author: String,
    pub github: String,
    pub gitlab: String,
    pub huggingface: String,
    pub license: String,
}

impl Default for Metadata {
    fn default() -> Self {
        Self {
            author: "Vaibhav".into(),
            github: "https://github.com/thisisforlearn/nekoquant".into(),
            gitlab: "https://gitlab.com/neko-meow/nekoquant".into(),
            huggingface: "https://huggingface.co/neko-i-am-a-cat".into(),
            license: "GNU General Public License v3.0".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SealedReport {
    pub selected: StrategyParams,
    pub backtest: BacktestResult,
    pub train_metrics: Metrics,
    pub trials: usize,
    pub deflated_sharpe: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BootstrapSummary {
    pub sharpe_5: f64,
    pub sharpe_50: f64,
    pub sharpe_95: f64,
    pub drawdown_5: f64,
    pub drawdown_50: f64,
    pub drawdown_95: f64,
    pub paths: usize,
    pub block: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReportBundle {
    pub generated_at: String,
    pub archive: String,
    pub version: String,
    /// The honest top-level verdict. The headline 2016-2026 comparison is
    /// post-hoc, so this is allowed to differ from `backtest.verdict`.
    #[serde(default)]
    pub overall_verdict: String,
    pub research_status: String,
    pub research_note: String,
    pub backtest: BacktestResult,
    pub walkforward: Option<WalkForwardResult>,
    pub sealed: Option<SealedReport>,
    /// A second sealed run where the configuration is re-selected on pre-seal
    /// data. Reported as a robustness check, not as the headline.
    #[serde(default)]
    pub sealed_reselected: Option<SealedReport>,
    pub pre_registered: Option<BacktestResult>,
    pub bootstrap: Option<BootstrapSummary>,
    #[serde(default)]
    pub holdout_trials: usize,
    #[serde(default)]
    pub holdout_deflated_sharpe: f64,
    pub metadata: Metadata,
}

fn pct(v: f64) -> String {
    format!("{:.2}%", v * 100.0)
}

fn num(v: f64) -> String {
    format!("{:.3}", v)
}

pub fn yearly(dates: &[i32], returns: &[f64]) -> BTreeMap<i32, f64> {
    let mut out: BTreeMap<i32, f64> = BTreeMap::new();
    for (&d, &r) in dates.iter().zip(returns.iter()) {
        *out.entry(crate::dates::year_of(d)).or_insert(1.0) *= 1.0 + r;
    }
    out.into_iter().map(|(k, v)| (k, v - 1.0)).collect()
}

fn contract_table(
    out: &mut String,
    title: &str,
    s: &Metrics,
    b: &Metrics,
    verdict: &crate::model::Criterion,
) {
    let _ = writeln!(out, "### {title}\n");
    let _ = writeln!(out, "| Metric | NekoQuant | SPY | Condition |");
    let _ = writeln!(out, "|---|---:|---:|---|");
    let _ = writeln!(
        out,
        "| CAGR | {} | {} | {} |",
        pct(s.cagr),
        pct(b.cagr),
        if verdict.return_pass { "PASS" } else { "FAIL" }
    );
    let _ = writeln!(
        out,
        "| Annualised volatility | {} | {} | — |",
        pct(s.ann_vol),
        pct(b.ann_vol)
    );
    let _ = writeln!(
        out,
        "| Sharpe | {} | {} | {} |",
        num(s.sharpe),
        num(b.sharpe),
        if verdict.sharpe_pass { "PASS" } else { "FAIL" }
    );
    let _ = writeln!(
        out,
        "| Sortino | {} | {} | — |",
        num(s.sortino),
        num(b.sortino)
    );
    let _ = writeln!(
        out,
        "| Max drawdown | {} | {} | {} |",
        pct(s.max_drawdown),
        pct(b.max_drawdown),
        if verdict.drawdown_pass {
            "PASS"
        } else {
            "FAIL"
        }
    );
    let _ = writeln!(
        out,
        "| Calmar | {} | {} | — |",
        num(s.calmar),
        num(b.calmar)
    );
    let _ = writeln!(
        out,
        "| Newey–West t (excess) | {} | — | — |",
        num(s.excess_t_stat)
    );
    let _ = writeln!(out, "| Observations | {} | {} | — |", s.periods, b.periods);
    let _ = writeln!(out);
}

pub fn build_markdown(b: &ReportBundle) -> String {
    let mut out = String::new();
    let bt = &b.backtest;
    let _ = writeln!(out, "# NekoQuant — backtest report\n");
    let _ = writeln!(out, "**Generated:** {}  ", b.generated_at);
    let _ = writeln!(out, "**Archive:** `{}`  ", b.archive);
    let _ = writeln!(out, "**Version:** {}  ", b.version);
    let _ = writeln!(out, "**Research status:** {}\n", b.research_status);
    let _ = writeln!(out, "**Overall verdict:** {}\n", b.overall_verdict);
    let _ = writeln!(
        out,
        "**Post-hoc 2016-2026 holdout:** {}\n",
        if bt.verdict.pass { "PASS" } else { "FAIL" }
    );
    let _ = writeln!(out, "> {}\n", b.research_note);

    let _ = writeln!(out, "## Strategy\n");
    let _ = writeln!(out, "**{}**\n", bt.params.name);
    let sleeves: Vec<String> = bt
        .params
        .sleeves
        .iter()
        .map(|s| format!("{} {:.0}%", s.ticker, s.weight * 100.0))
        .collect();
    let _ = writeln!(out, "- Sleeves: {}", sleeves.join(", "));
    let _ = writeln!(
        out,
        "- Time-series momentum lookback: {} trading days",
        bt.params.lookback
    );
    let _ = writeln!(
        out,
        "- Volatility ceiling: {} (trailing {} days)",
        pct(bt.params.vol_target),
        bt.params.vol_lookback
    );
    let _ = writeln!(out, "- Cash / defensive leg: {}", bt.params.cash);
    let _ = writeln!(
        out,
        "- Universe: {} assets; benchmark SPY; long-only; no leverage",
        bt.params.universe().len()
    );
    let _ = writeln!(
        out,
        "- Costs: 15 bps ETF, 30 bps crypto, one-way; next-open execution; monthly rebalance\n"
    );

    let _ = writeln!(out, "## Contract vs SPY (2016–2026)\n");
    contract_table(
        &mut out,
        "Monthly measurement (primary)",
        &bt.metrics_monthly,
        &bt.benchmark_monthly,
        &bt.verdict.monthly,
    );
    contract_table(
        &mut out,
        "Daily measurement",
        &bt.metrics_daily,
        &bt.benchmark_daily,
        &bt.verdict.daily,
    );

    let _ = writeln!(out, "## Selection-bias diagnostics\n");
    let _ = writeln!(
        out,
        "The 2016–2026 result is supported by {} candidate evaluations in the relevant search. \
         The Deflated Sharpe Ratio, which penalises that search, is **{:.3}** (0.5 means the \
         result is no better than the expected maximum of the trials).\n",
        b.holdout_trials, b.holdout_deflated_sharpe
    );

    let _ = writeln!(out, "## Walk-forward (expanding, out-of-sample)\n");
    if let Some(wf) = &b.walkforward {
        let _ = writeln!(out, "| Fold | Test year | Selected | Train Sharpe | Test CAGR | Test Sharpe | Test maxDD | SPY CAGR | SPY Sharpe |");
        let _ = writeln!(out, "|---|---:|---|---:|---:|---:|---:|---:|---:|");
        for f in &wf.folds {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                f.test_start / 10000,
                f.test_start / 10000,
                f.selected,
                num(f.train_sharpe),
                pct(f.test_cagr),
                num(f.test_sharpe),
                pct(f.test_maxdd),
                pct(f.bench_cagr),
                num(f.bench_sharpe)
            );
        }
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "**Aggregate OOS:** CAGR {} / Sharpe {} / maxDD {} vs SPY {} / {} / {}.",
            pct(wf.metrics_monthly.cagr),
            num(wf.metrics_monthly.sharpe),
            pct(wf.metrics_monthly.max_drawdown),
            pct(wf.benchmark_monthly.cagr),
            num(wf.benchmark_monthly.sharpe),
            pct(wf.benchmark_monthly.max_drawdown)
        );
        let _ = writeln!(
            out,
            "**Trials:** {}; **Deflated Sharpe:** {:.3}.\n",
            wf.trials, wf.deflated_sharpe
        );
    } else {
        let _ = writeln!(out, "Not run.\n");
    }

    let _ = writeln!(out, "## Sealed last 24 months\n");
    if let Some(s) = &b.sealed {
        let _ = writeln!(
            out,
            "The headline configuration **{}** is evaluated without re-selection inside this run; its training Sharpe through the seal was {}. However, the original choice of this configuration was made after exploratory analysis, so this fixed sealed run is **not** proven to be parameter-clean. The pre-seal re-selected sealed run below is the cleaner OOS check.\n",
            s.selected.name,
            num(s.train_metrics.sharpe)
        );
        let _ = writeln!(out, "| Metric | NekoQuant | SPY |");
        let _ = writeln!(out, "|---|---:|---:|");
        let _ = writeln!(
            out,
            "| CAGR | {} | {} |",
            pct(s.backtest.metrics_monthly.cagr),
            pct(s.backtest.benchmark_monthly.cagr)
        );
        let _ = writeln!(
            out,
            "| Sharpe | {} | {} |",
            num(s.backtest.metrics_monthly.sharpe),
            num(s.backtest.benchmark_monthly.sharpe)
        );
        let _ = writeln!(
            out,
            "| maxDD | {} | {} |",
            pct(s.backtest.metrics_monthly.max_drawdown),
            pct(s.backtest.benchmark_monthly.max_drawdown)
        );
        let _ = writeln!(
            out,
            "\nTrials {}; Deflated Sharpe {:.3}. Verdict: **{}**.\n",
            s.trials,
            s.deflated_sharpe,
            if s.backtest.verdict.pass {
                "PASS"
            } else {
                "FAIL"
            }
        );
    } else {
        let _ = writeln!(out, "Not run.\n");
    }

    if let Some(s) = &b.sealed_reselected {
        let _ = writeln!(out, "### Re-selection sensitivity (negative)\n");
        let _ = writeln!(
            out,
            "A grid search on the same pre-seal data chose **{}**. On the sealed window it produced:\n",
            s.selected.name
        );
        let _ = writeln!(out, "| Metric | Re-selected | SPY |");
        let _ = writeln!(out, "|---|---:|---:|");
        let _ = writeln!(
            out,
            "| CAGR | {} | {} |",
            pct(s.backtest.metrics_monthly.cagr),
            pct(s.backtest.benchmark_monthly.cagr)
        );
        let _ = writeln!(
            out,
            "| Sharpe | {} | {} |",
            num(s.backtest.metrics_monthly.sharpe),
            num(s.backtest.benchmark_monthly.sharpe)
        );
        let _ = writeln!(
            out,
            "| maxDD | {} | {} |",
            pct(s.backtest.metrics_monthly.max_drawdown),
            pct(s.backtest.benchmark_monthly.max_drawdown)
        );
        let _ = writeln!(
            out,
            "\nThis fragility is why the sealed result is not treated as a clean pass.\n"
        );
    }

    let _ = writeln!(
        out,
        "## Pre-registered diversified book (negative control)\n"
    );
    if let Some(p) = &b.pre_registered {
        let _ = writeln!(out, "| Metric | Diversified trend | SPY |");
        let _ = writeln!(out, "|---|---:|---:|");
        let _ = writeln!(
            out,
            "| CAGR | {} | {} |",
            pct(p.metrics_monthly.cagr),
            pct(p.benchmark_monthly.cagr)
        );
        let _ = writeln!(
            out,
            "| Sharpe | {} | {} |",
            num(p.metrics_monthly.sharpe),
            num(p.benchmark_monthly.sharpe)
        );
        let _ = writeln!(
            out,
            "| maxDD | {} | {} |",
            pct(p.metrics_monthly.max_drawdown),
            pct(p.benchmark_monthly.max_drawdown)
        );
        let _ = writeln!(out, "\nVerdict: **{}**. This book was fixed before the holdout and is reported honestly as a failure.\n", if p.verdict.pass { "PASS" } else { "FAIL" });
    } else {
        let _ = writeln!(out, "Not run.\n");
    }

    if let Some(bs) = &b.bootstrap {
        let _ = writeln!(out, "## Bootstrap uncertainty\n");
        let _ = writeln!(out, "Stationary bootstrap, {} paths, mean block {}: Sharpe 90% CI [{}, {}], median {}; maxDD 90% CI [{}, {}], median {}.\n", bs.paths, bs.block, num(bs.sharpe_5), num(bs.sharpe_95), num(bs.sharpe_50), pct(bs.drawdown_5), pct(bs.drawdown_95), pct(bs.drawdown_50));
    }

    let _ = writeln!(out, "## Year-by-year\n");
    let ys = yearly(&bt.dates, &bt.returns);
    let yb = yearly(&bt.dates, &bt.benchmark_returns);
    let _ = writeln!(out, "| Year | NekoQuant | SPY |");
    let _ = writeln!(out, "|---:|---:|---:|");
    for (y, r) in &ys {
        let _ = writeln!(
            out,
            "| {} | {} | {} |",
            y,
            pct(*r),
            pct(yb.get(y).copied().unwrap_or(0.0))
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Last rebalance portfolio\n");
    if let Some(h) = bt.holdings.last() {
        let _ = writeln!(
            out,
            "As of {} (weights are fractions of equity; cash earns the defensive leg):\n",
            crate::dates::iso(h.date)
        );
        let _ = writeln!(out, "| Instrument | Weight |");
        let _ = writeln!(out, "|---|---:|");
        for (t, w) in &h.weights {
            if *w > 1e-6 {
                let _ = writeln!(out, "| {} | {} |", t, pct(*w));
            }
        }
        let _ = writeln!(out, "| Cash | {} |\n", pct(h.cash));
    }

    let _ = writeln!(out, "## Caveats\n");
    let _ = writeln!(out, "- The 2016–2026 result is **post-hoc**: the weight vector was selected after exploratory analysis of that window. It is not a clean holdout.\n- The expanding walk-forward and the pre-seal re-selected sealed run are the cleaner OOS checks; the fixed sealed window is only no-re-selection, not proof the parameters were pre-registered.\n- The archive contains currently-listed instruments; delisted ETFs and dead crypto tokens are missing, so survivorship bias remains.\n- Crypto history is short, venue-dependent and has gap risk; the backtest cannot model exchange failure or custody risk.\n- Prices are vendor-adjusted; the dividend/split convention is not independently verifiable.\n- Costs are assumptions (15 bps ETF, 30 bps crypto one-way), not measured fills. Slippage in stress is worse.\n- A backtest is a hypothesis, not a promise. Nothing here is investment advice.\n");

    let _ = writeln!(out, "## Reproduce\n");
    let _ = writeln!(out, "```sh\ncargo run --release -- backtest --data <archive> --out reports\ncargo run --release -- walkforward --data <archive> --out reports\n```\n");

    out
}

pub fn write_csv(b: &ReportBundle, out_dir: &Path) -> Result<()> {
    let mut eq = String::from("date,strategy,benchmark,drawdown\n");
    for i in 0..b.backtest.dates.len() {
        let _ = writeln!(
            eq,
            "{},{:.8},{:.8},{:.8}",
            crate::dates::iso(b.backtest.dates[i]),
            b.backtest.equity[i],
            b.backtest.benchmark_equity[i],
            b.backtest.drawdown[i]
        );
    }
    fs::write(out_dir.join("equity.csv"), eq).context("write equity.csv")?;

    let mut mo = String::from("month,strategy,benchmark,drawdown\n");
    for r in &b.backtest.month_table {
        let _ = writeln!(
            mo,
            "{},{:.8},{:.8},{:.8}",
            r.month, r.strategy, r.benchmark, r.drawdown
        );
    }
    fs::write(out_dir.join("monthly.csv"), mo).context("write monthly.csv")?;

    if let Some(wf) = &b.walkforward {
        let mut f = String::from("test_year,selected,train_sharpe,test_cagr,test_sharpe,test_maxdd,bench_cagr,bench_sharpe\n");
        for x in &wf.folds {
            let _ = writeln!(
                f,
                "{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6}",
                x.test_start / 10000,
                x.selected,
                x.train_sharpe,
                x.test_cagr,
                x.test_sharpe,
                x.test_maxdd,
                x.bench_cagr,
                x.bench_sharpe
            );
        }
        fs::write(out_dir.join("folds.csv"), f).context("write folds.csv")?;
    }
    Ok(())
}

pub fn write_all(bundle: &ReportBundle, out_dir: &Path) -> Result<()> {
    fs::create_dir_all(out_dir).with_context(|| format!("create {}", out_dir.display()))?;
    let json = serde_json::to_string_pretty(bundle).context("serialize results.json")?;
    fs::write(out_dir.join("results.json"), json).context("write results.json")?;
    fs::write(out_dir.join("RESULTS.md"), build_markdown(bundle)).context("write RESULTS.md")?;
    write_csv(bundle, out_dir)?;
    let html = crate::dashboard::render(bundle);
    fs::write(out_dir.join("dashboard.html"), html).context("write dashboard.html")?;
    Ok(())
}
