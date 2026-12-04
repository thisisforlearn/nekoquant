//! NekoQuant command line: backtest, walk-forward, sealed validation, daily
//! signals, dashboard generation and Alpaca paper trading.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use indicatif::{ParallelProgressIterator, ProgressBar, ProgressStyle};
use nekoquant::backtest::{run_backtest, BacktestConfig, BacktestResult};
use nekoquant::data::load_panel;
use nekoquant::model::Panel;
use nekoquant::paper::{execute_plan, format_account, plan_rebalance, sanity_check, PaperClient};
use nekoquant::report::{
    build_markdown, write_all, BootstrapSummary, Metadata, ReportBundle, SealedReport,
};
use nekoquant::stats::{bootstrap_drawdown, bootstrap_sharpe, deflated_sharpe, skew_kurt};
use nekoquant::strategy::{NekoTrend, StrategyParams};
use nekoquant::walkforward::{candidate_grid, run_sealed, run_walk_forward};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_DATA: &str = "D:\\data-stocks-read-only-not-delete-anything";

/// Union of the failed pre-registered book and the post-hoc trend family.
const UNIVERSE: &[&str] = &[
    "SPY", "QQQ", "EFA", "EEM", "TLT", "IEF", "GLD", "BTC", "ETH", "SHY",
];

#[derive(Parser, Debug)]
#[command(
    name = "nekoquant",
    version,
    about = "Long-only multi-asset trend research, validation, signals and Alpaca paper trading",
    long_about = None
)]
struct Cli {
    /// Root of the read-only Stooq-format archive.
    #[arg(long, global = true, default_value = DEFAULT_DATA)]
    data: PathBuf,
    /// Directory for reports, JSON and the dashboard.
    #[arg(long, global = true, default_value = "reports")]
    out: PathBuf,
    /// First date of the evaluation window (YYYYMMDD).
    #[arg(long, global = true, default_value_t = 20160101)]
    start: i32,
    /// Last date of the evaluation window (YYYYMMDD).
    #[arg(long, global = true, default_value_t = 20261231)]
    end: i32,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Full research run: holdout, walk-forward, sealed window and reports.
    Research {
        /// First calendar year traded out-of-sample in the walk-forward.
        #[arg(long, default_value_t = 2016)]
        first_test_year: i32,
        /// Stationary bootstrap paths (0 disables).
        #[arg(long, default_value_t = 500)]
        bootstrap: usize,
        /// Last date used to select before the sealed window.
        #[arg(long, default_value_t = 20241130)]
        sealed_train_end: i32,
    },
    /// Single holdout backtest of the headline strategy plus the failed control.
    Backtest,
    /// Expanding walk-forward only.
    Walkforward {
        #[arg(long, default_value_t = 2016)]
        first_test_year: i32,
    },
    /// Print the latest target portfolio; applicable at the next open.
    Signals,
    /// Re-render the dashboard from an existing results.json.
    Dashboard {
        #[arg(long, default_value = "reports/results.json")]
        input: PathBuf,
    },
    /// Alpaca paper-trading operations. Credentials come from .env / env only.
    Paper {
        #[command(subcommand)]
        action: PaperAction,
    },
}

#[derive(Subcommand, Debug)]
enum PaperAction {
    /// Account status and equity.
    Account,
    /// Open positions.
    Positions,
    /// Recent orders (status: open, closed, all).
    Orders {
        #[arg(long, default_value = "all")]
        status: String,
    },
    /// Compare the current book with the model target. Dry run by default.
    Rebalance {
        /// Actually submit orders. Without this flag nothing is sent.
        #[arg(long)]
        execute: bool,
    },
    /// Cancel all open orders.
    CancelAll,
}

fn now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant's civil-from-days, so the crate needs no time dependency.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

fn spinner(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::with_template("{spinner:.green} [{elapsed_precise}] {msg}")
            .unwrap()
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏", "✓"]),
    );
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(std::time::Duration::from_millis(90));
    pb
}

fn load(data: &std::path::Path) -> Result<Panel> {
    load_panel(data, UNIVERSE, "SPY")
        .with_context(|| format!("load market panel from {}", data.display()))
}

fn cfg(cli: &Cli) -> BacktestConfig {
    BacktestConfig {
        start: cli.start,
        end: cli.end,
        ..BacktestConfig::default()
    }
}

fn trial_stats(panel: &Panel, train: &BacktestConfig) -> Result<(usize, f64)> {
    let grid = candidate_grid();
    let pb = ProgressBar::new(grid.len() as u64);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.cyan} [{elapsed_precise}] [{bar:30.cyan/blue}] {pos}/{len} train trials",
        )
        .unwrap()
        .progress_chars("#>-"),
    );
    // Independent trials run in parallel; `collect::<Vec<_>>()` preserves
    // grid order, and the subsequent mean/variance reduction is serial and
    // therefore deterministic.
    let sharpes = grid
        .par_iter()
        .progress_with(pb.clone())
        .map(|p| -> Result<f64> {
            let r = run_backtest(panel, p, train)?;
            Ok(r.metrics_monthly.sharpe / 12.0_f64.sqrt())
        })
        .collect::<Result<Vec<_>>>()?;
    pb.finish_and_clear();
    let n = sharpes.len();
    let mean = sharpes.iter().sum::<f64>() / n.max(1) as f64;
    let var = if n > 1 {
        sharpes.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1) as f64
    } else {
        0.0
    };
    Ok((n, var))
}

/// Honest trial count: the exploratory grid plus the historical search.
fn selection_trials(grid_trials: usize) -> usize {
    grid_trials.max(192)
}

fn holdout_dsr(bt: &BacktestResult, trials: usize, variance: f64) -> f64 {
    let (skew, kurt) = skew_kurt(&bt.monthly_returns);
    let sr = bt.metrics_monthly.sharpe / 12.0_f64.sqrt();
    deflated_sharpe(sr, trials, variance, bt.monthly_returns.len(), skew, kurt)
}

fn bootstrap(bt: &BacktestResult, paths: usize) -> Option<BootstrapSummary> {
    if paths == 0 {
        return None;
    }
    let r = &bt.monthly_returns;
    if r.len() < 20 {
        return None;
    }
    let (s5, s50, s95) = bootstrap_sharpe(r, 12.0, paths, 3, 0x9E37_79B9);
    let (d5, d50, d95) = bootstrap_drawdown(r, paths, 3, 0x85EB_CA6B);
    Some(BootstrapSummary {
        sharpe_5: s5,
        sharpe_50: s50,
        sharpe_95: s95,
        drawdown_5: d5,
        drawdown_50: d50,
        drawdown_95: d95,
        paths,
        block: 3,
    })
}

fn archive_label(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archive")
        .to_string()
}

fn all_three(m: &nekoquant::model::Metrics, b: &nekoquant::model::Metrics) -> bool {
    m.cagr > b.cagr
        && m.sharpe > b.sharpe
        && m.max_drawdown < b.max_drawdown
        && m.max_drawdown <= 0.40
}

/// Honest top-level verdict derived from this run, not hard-coded numbers.
/// The post-hoc headline is not allowed to create a PASS on its own.
fn overall_verdict_text(
    wf: &nekoquant::walkforward::WalkForwardResult,
    _sealed: &SealedReport,
    sealed_reselected: &SealedReport,
) -> String {
    let wf_ok = all_three(&wf.metrics_monthly, &wf.benchmark_monthly);
    let sealed_ok = all_three(
        &sealed_reselected.backtest.metrics_monthly,
        &sealed_reselected.backtest.benchmark_monthly,
    );
    let verdict = if wf_ok && sealed_ok { "PASS" } else { "FAIL" };
    format!(
        "{verdict} ? strict three-metric contract requires higher CAGR, higher Sharpe and smaller max drawdown than SPY, with max drawdown <= 40%. This verdict uses only the expanding walk-forward and the pre-seal re-selected sealed run; the fixed-sealed and 2016-2026 post-hoc numbers are reported separately. The post-hoc headline cannot turn the overall verdict into PASS."
    )
}

#[allow(clippy::too_many_arguments)]
fn assemble(
    cli: &Cli,
    holdout: BacktestResult,
    pre: BacktestResult,
    walkforward: Option<nekoquant::walkforward::WalkForwardResult>,
    sealed: Option<SealedReport>,
    sealed_reselected: Option<SealedReport>,
    bootstrap: Option<BootstrapSummary>,
    trials: usize,
    dsr: f64,
    status: &str,
    overall: &str,
) -> ReportBundle {
    ReportBundle {
        generated_at: now_iso(),
        archive: archive_label(&cli.data),
        version: env!("CARGO_PKG_VERSION").to_string(),
        overall_verdict: overall.to_string(),
        research_status: status.to_string(),
        research_note: "The headline 2016-2026 comparison is post-hoc: the 80/10/10 QQQ/BTC/ETH \
            weights were chosen after exploring that window. A fixed sealed window is not re-selected \
            inside this run, but those parameters are not proven pre-registered before it. The genuinely \
            re-selected-on-pre-seal sealed run and the expanding walk-forward are the cleaner checks; \
            read all evidence before believing anything."
            .to_string(),
        backtest: holdout,
        walkforward,
        sealed,
        sealed_reselected,
        pre_registered: Some(pre),
        bootstrap,
        holdout_trials: trials,
        holdout_deflated_sharpe: dsr,
        metadata: Metadata::default(),
    }
}

fn print_headline(label: &str, bt: &BacktestResult) {
    println!("\n{label}");
    println!("  {:20} {:>10} {:>10}", "", "NekoQuant", "SPY");
    let m = &bt.metrics_monthly;
    let b = &bt.benchmark_monthly;
    println!(
        "  {:<20} {:>9.2}% {:>9.2}%",
        "CAGR",
        m.cagr * 100.0,
        b.cagr * 100.0
    );
    println!("  {:<20} {:>10.3} {:>10.3}", "Sharpe", m.sharpe, b.sharpe);
    println!(
        "  {:<20} {:>9.2}% {:>9.2}%",
        "Max drawdown",
        m.max_drawdown * 100.0,
        b.max_drawdown * 100.0
    );
    println!(
        "  {:<20} {:>9.2}% {:>9.2}%",
        "Volatility",
        m.ann_vol * 100.0,
        b.ann_vol * 100.0
    );
    println!(
        "  verdict: {} (monthly measurement)",
        if bt.verdict.pass { "PASS" } else { "FAIL" }
    );
}

fn run_research(
    cli: &Cli,
    first_test_year: i32,
    paths: usize,
    sealed_train_end: i32,
) -> Result<()> {
    let started = Instant::now();
    let panel = load(&cli.data)?;
    println!(
        "Panel: {} rows, {} assets, {} to {}",
        panel.len(),
        panel.assets.len(),
        panel.dates.first().copied().unwrap_or(0),
        panel.dates.last().copied().unwrap_or(0)
    );

    let params = StrategyParams::nekotrend();
    NekoTrend::new(params.clone())?;
    let spin = spinner("running headline holdout backtest");
    let holdout = run_backtest(&panel, &params, &cfg(cli))?;
    spin.finish_and_clear();

    let spin = spinner("running pre-registered negative control");
    let pre = run_backtest(&panel, &StrategyParams::diversified_failed(), &cfg(cli))?;
    spin.finish_and_clear();

    let train = BacktestConfig {
        start: 20060101,
        end: 20151231,
        ..cfg(cli)
    };
    let (grid_trials, variance) = trial_stats(&panel, &train)?;
    let trials = selection_trials(grid_trials);
    let dsr = holdout_dsr(&holdout, trials, variance);
    let boot = bootstrap(&holdout, paths);

    let spin = spinner("running expanding walk-forward (this is the slow part)");
    let wf_cfg = BacktestConfig {
        start: 20060101,
        end: cli.end,
        ..cfg(cli)
    };
    let wf = run_walk_forward(&panel, &wf_cfg, &candidate_grid(), first_test_year)?;
    spin.finish_and_clear();

    let spin = spinner("evaluating the sealed last 24 months");
    let sealed_cfg = BacktestConfig {
        start: 20060101,
        end: cli.end,
        ..cfg(cli)
    };
    let sealed_train_cfg = BacktestConfig {
        start: 20060101,
        end: sealed_train_end,
        ..cfg(cli)
    };
    let sealed_train = run_backtest(&panel, &params, &sealed_train_cfg)?;
    let (sealed_grid_trials, sealed_var) = trial_stats(&panel, &sealed_train_cfg)?;
    let sealed_test_start = nekoquant::dates::next_day(sealed_train_end);
    let sealed_test_cfg = BacktestConfig {
        start: sealed_test_start,
        end: cli.end,
        ..cfg(cli)
    };
    let sealed_bt = run_backtest(&panel, &params, &sealed_test_cfg)?;
    let sealed_trials = selection_trials(sealed_grid_trials);
    let sealed_dsr = holdout_dsr(&sealed_bt, sealed_trials, sealed_var);
    let sealed = SealedReport {
        selected: params.clone(),
        backtest: sealed_bt,
        train_metrics: sealed_train.metrics_monthly,
        trials: sealed_trials,
        deflated_sharpe: sealed_dsr,
    };

    // Robustness check: what would a fresh grid search on the same pre-seal
    // data have chosen? Kept in the report even though it looks worse.
    let (sel, reselected_bt, reselected_train, reselected_trials, reselected_dsr) = run_sealed(
        &panel,
        &sealed_cfg,
        &candidate_grid(),
        sealed_train_end,
        sealed_test_start,
        cli.end,
    )?;
    spin.finish_and_clear();
    let sealed_reselected = SealedReport {
        selected: sel,
        backtest: reselected_bt,
        train_metrics: reselected_train,
        trials: reselected_trials,
        deflated_sharpe: reselected_dsr,
    };

    let overall_verdict = overall_verdict_text(&wf, &sealed, &sealed_reselected);
    let bundle = assemble(
        cli,
        holdout,
        pre,
        Some(wf),
        Some(sealed),
        Some(sealed_reselected),
        boot,
        trials,
        dsr,
        "POST-HOC HOLDOUT + SEALED + WALK-FORWARD",
        &overall_verdict,
    );
    write_all(&bundle, &cli.out)?;

    print_headline("Holdout 2016-2026", &bundle.backtest);
    if let Some(wf) = &bundle.walkforward {
        let m = &wf.metrics_monthly;
        let b = &wf.benchmark_monthly;
        println!("\nWalk-forward OOS");
        println!(
            "  CAGR {:.2}% vs {:.2}% | Sharpe {:.3} vs {:.3} | maxDD {:.2}% vs {:.2}%",
            m.cagr * 100.0,
            b.cagr * 100.0,
            m.sharpe,
            b.sharpe,
            m.max_drawdown * 100.0,
            b.max_drawdown * 100.0
        );
    }
    if let Some(s) = &bundle.sealed {
        let m = &s.backtest.metrics_monthly;
        let b = &s.backtest.benchmark_monthly;
        println!("\nSealed last 24 months, fixed headline book");
        println!(
            "  CAGR {:.2}% vs {:.2}% | Sharpe {:.3} vs {:.3} | maxDD {:.2}% vs {:.2}%",
            m.cagr * 100.0,
            b.cagr * 100.0,
            m.sharpe,
            b.sharpe,
            m.max_drawdown * 100.0,
            b.max_drawdown * 100.0
        );
    }
    if let Some(s) = &bundle.sealed_reselected {
        let m = &s.backtest.metrics_monthly;
        let b = &s.backtest.benchmark_monthly;
        println!(
            "\nSealed last 24 months, re-selected on pre-seal data ({})",
            s.selected.name
        );
        println!(
            "  CAGR {:.2}% vs {:.2}% | Sharpe {:.3} vs {:.3} | maxDD {:.2}% vs {:.2}%",
            m.cagr * 100.0,
            b.cagr * 100.0,
            m.sharpe,
            b.sharpe,
            m.max_drawdown * 100.0,
            b.max_drawdown * 100.0
        );
    }
    println!(
        "\nDeflated Sharpe {:.3} across {} trials. Reports in {} ({}s).",
        dsr,
        trials,
        cli.out.display(),
        started.elapsed().as_secs()
    );
    Ok(())
}

fn run_backtest_only(cli: &Cli) -> Result<()> {
    let panel = load(&cli.data)?;
    let params = StrategyParams::nekotrend();
    let spin = spinner("running headline holdout backtest");
    let holdout = run_backtest(&panel, &params, &cfg(cli))?;
    spin.finish_and_clear();
    let pre = run_backtest(&panel, &StrategyParams::diversified_failed(), &cfg(cli))?;
    let (grid_trials, variance) = trial_stats(
        &panel,
        &BacktestConfig {
            start: 20060101,
            end: 20151231,
            ..cfg(cli)
        },
    )?;
    let trials = selection_trials(grid_trials);
    let dsr = holdout_dsr(&holdout, trials, variance);
    let boot = bootstrap(&holdout, 300);
    let bundle = assemble(
        cli,
        holdout,
        pre,
        None,
        None,
        None,
        boot,
        trials,
        dsr,
        "POST-HOC HOLDOUT ONLY",
        "FAIL — post-hoc holdout only; this run is not an out-of-sample pass. Run `research` for the walk-forward and sealed verdict.",
    );
    write_all(&bundle, &cli.out)?;
    print_headline("Holdout 2016-2026", &bundle.backtest);
    println!("Deflated Sharpe {:.3} across {} trials.", dsr, trials);
    Ok(())
}

fn run_walkforward_only(cli: &Cli, first_test_year: i32) -> Result<()> {
    let panel = load(&cli.data)?;
    let spin = spinner("running expanding walk-forward");
    let wf_cfg = BacktestConfig {
        start: 20060101,
        end: cli.end,
        ..cfg(cli)
    };
    let wf = run_walk_forward(&panel, &wf_cfg, &candidate_grid(), first_test_year)?;
    spin.finish_and_clear();
    let m = &wf.metrics_monthly;
    let b = &wf.benchmark_monthly;
    println!("Walk-forward aggregate (monthly)");
    println!(
        "  CAGR {:.2}% vs {:.2}% | Sharpe {:.3} vs {:.3} | maxDD {:.2}% vs {:.2}%",
        m.cagr * 100.0,
        b.cagr * 100.0,
        m.sharpe,
        b.sharpe,
        m.max_drawdown * 100.0,
        b.max_drawdown * 100.0
    );
    println!(
        "  Deflated Sharpe {:.3} across {} trials",
        wf.deflated_sharpe, wf.trials
    );
    for f in &wf.folds {
        println!(
            "  {} {:14} test {:6.2}%/{:.2}/{:5.1}%  SPY {:6.2}%/{:.2}/{:5.1}%",
            f.test_start / 10000,
            f.selected.chars().take(14).collect::<String>(),
            f.test_cagr * 100.0,
            f.test_sharpe,
            f.test_maxdd * 100.0,
            f.bench_cagr * 100.0,
            f.bench_sharpe,
            f.bench_maxdd * 100.0
        );
    }
    Ok(())
}

fn latest_targets(
    panel: &Panel,
    params: &StrategyParams,
) -> (BTreeMap<String, f64>, f64, f64, i32) {
    let last = panel.len().saturating_sub(1);
    let scale = params.scale(panel, last);
    let mut weights = BTreeMap::new();
    for s in &params.sleeves {
        // Omit sleeves that are off. A present key with weight 0 must not
        // prevent the paper bridge from closing a real holding.
        let on = params.signal_on(panel, &s.ticker, last);
        if on {
            weights.insert(s.ticker.clone(), s.weight * scale);
        }
    }
    (
        weights,
        scale,
        params.ex_ante_vol(panel, last),
        panel.dates[last],
    )
}

fn run_signals(cli: &Cli) -> Result<()> {
    let panel = load(&cli.data)?;
    let params = StrategyParams::nekotrend();
    NekoTrend::new(params.clone())?;
    let (weights, scale, vol, date) = latest_targets(&panel, &params);
    let invested: f64 = weights.values().sum();
    let cash = (1.0 - invested).max(0.0);

    println!(
        "NekoQuant target portfolio, signal close {}",
        nekoquant::dates::iso(date)
    );
    println!("Applicable at the next open. Long-only, no leverage.\n");
    println!(
        "  {:<8} {:>8} {:>10} {:>12}",
        "TICKER", "SIGNAL", "WEIGHT", "LOOKBACK"
    );
    for s in &params.sleeves {
        let on = params.signal_on(&panel, &s.ticker, panel.len() - 1);
        let lb = if on {
            format!(
                "+{:.1}%",
                (panel
                    .asset(&s.ticker)
                    .and_then(|a| a.close_at(panel.len() - 1))
                    .unwrap_or(0.0)
                    / panel
                        .asset(&s.ticker)
                        .and_then(|a| a.close_at(panel.len() - 1 - params.lookback))
                        .unwrap_or(1.0)
                    - 1.0)
                    * 100.0
            )
        } else {
            "below".to_string()
        };
        println!(
            "  {:<8} {:>8} {:>9.2}% {:>12}",
            s.ticker,
            if on { "LONG" } else { "CASH" },
            weights.get(&s.ticker).copied().unwrap_or(0.0) * 100.0,
            lb
        );
    }
    println!("  {:<8} {:>8} {:>9.2}%", params.cash, "CASH", cash * 100.0);
    println!(
        "\nVolatility ceiling {:.1}%, ex-ante {:.2}%, scale {:.2}.",
        params.vol_target * 100.0,
        vol * 100.0,
        scale
    );

    fs::create_dir_all(&cli.out)?;
    let payload = serde_json::json!({
        "generated_at": now_iso(),
        "signal_date": date,
        "signal_date_iso": nekoquant::dates::iso(date),
        "execute_at": "next open",
        "strategy": params.name,
        "lookback_days": params.lookback,
        "vol_target": params.vol_target,
        "ex_ante_vol": vol,
        "scale": scale,
        "weights": weights,
        "cash": cash,
        "cash_instrument": params.cash,
        "no_leverage": true,
        "long_only": true,
    });
    let path = cli.out.join("signals.json");
    fs::write(&path, serde_json::to_string_pretty(&payload)?)?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn run_paper(cli: &Cli, action: &PaperAction) -> Result<()> {
    let client = PaperClient::from_env()?;
    match action {
        PaperAction::Account => {
            let a = client.account()?;
            println!("{}", format_account(&a));
        }
        PaperAction::Positions => {
            let positions = client.positions()?;
            if positions.is_empty() {
                println!("No open positions.");
            } else {
                println!(
                    "  {:<10} {:>10} {:>14} {:>14} {:>12}",
                    "SYMBOL", "QTY", "MARKET VALUE", "AVG ENTRY", "UNREAL P/L"
                );
                for p in positions {
                    println!(
                        "  {:<10} {:>10} {:>14} {:>14} {:>12}",
                        p.symbol, p.qty, p.market_value, p.avg_entry_price, p.unrealized_pl
                    );
                }
            }
        }
        PaperAction::Orders { status } => {
            let orders = client.orders(status)?;
            if orders.is_empty() {
                println!("No orders for status {status}.");
            } else {
                for o in orders {
                    println!(
                        "{} {} {} {} {} {}",
                        o.submitted_at.unwrap_or_default(),
                        o.symbol,
                        o.side,
                        o.notional.or(o.qty).unwrap_or_default(),
                        o.status,
                        o.id
                    );
                }
            }
        }
        PaperAction::CancelAll => {
            client.cancel_all()?;
            println!("Cancelled all open orders.");
        }
        PaperAction::Rebalance { execute } => {
            let panel = load(&cli.data)?;
            let params = StrategyParams::nekotrend();
            NekoTrend::new(params.clone())?;
            let (weights, scale, vol, date) = latest_targets(&panel, &params);
            let account = client.account()?;
            let equity: f64 = account.equity.parse().unwrap_or(0.0);
            if equity <= 0.0 {
                anyhow::bail!("account equity is not positive");
            }
            let positions = client.positions()?;
            let legs = plan_rebalance(equity, &weights, &params.cash, &positions);
            sanity_check(&legs, equity)?;

            println!(
                "Account equity ${:.2}; signal close {}; scale {:.2}; ex-ante vol {:.2}%.",
                equity,
                nekoquant::dates::iso(date),
                scale,
                vol * 100.0
            );
            println!(
                "\n  {:<10} {:>10} {:>12} {:>12} {:>10} {:>8}",
                "SYMBOL", "TARGET %", "TARGET $", "CURRENT $", "DELTA $", "ACTION"
            );
            for l in &legs {
                println!(
                    "  {:<10} {:>9.2}% {:>12.2} {:>12.2} {:>10.2} {:>8}",
                    l.symbol,
                    l.target_weight * 100.0,
                    l.target_notional,
                    l.current_notional,
                    l.delta_notional,
                    l.action
                );
            }
            if *execute {
                println!("\nSubmitting paper orders (sells/close before buys)...");
                for line in execute_plan(&client, &legs)? {
                    println!("  {line}");
                }
                println!("Done. Reconciliation happens on the next account poll.");
            } else {
                println!("\nDry run. Re-run with --execute to send these paper orders.");
            }
        }
    }
    Ok(())
}

fn run_dashboard(input: &std::path::Path) -> Result<()> {
    let raw = fs::read_to_string(input).with_context(|| format!("read {}", input.display()))?;
    let bundle: ReportBundle = serde_json::from_str(&raw).context("parse results.json")?;
    let html = nekoquant::dashboard::render(&bundle);
    let path = input.with_file_name("dashboard.html");
    fs::write(&path, html)?;
    let md = input.with_file_name("RESULTS.md");
    fs::write(&md, build_markdown(&bundle))?;
    println!("Wrote {} and {}", path.display(), md.display());
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match &cli.command {
        Command::Research {
            first_test_year,
            bootstrap,
            sealed_train_end,
        } => run_research(&cli, *first_test_year, *bootstrap, *sealed_train_end),
        Command::Backtest => run_backtest_only(&cli),
        Command::Walkforward { first_test_year } => run_walkforward_only(&cli, *first_test_year),
        Command::Signals => run_signals(&cli),
        Command::Dashboard { input } => run_dashboard(input),
        Command::Paper { action } => run_paper(&cli, action),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_date_known_values() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(20_791), (2026, 12, 4));
    }

    #[test]
    fn trial_count_is_conservative() {
        assert_eq!(selection_trials(30), 192);
        assert_eq!(selection_trials(300), 300);
    }
}
