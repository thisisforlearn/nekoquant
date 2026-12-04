# NekoQuant

**Long-only, no-leverage, multi-asset trend research and paper trading — in Rust.**

NekoQuant tests one honest question: can a simple
time-series-momentum book across a global index, bonds and crypto beat SPY on **CAGR,
Sharpe and maximum drawdown at the same time**? The engine reports the result it gets,
not the result that would look good.

> **Overall verdict: FAIL.** The strict three-metric contract is **not** met on untouched
> out-of-sample evidence. The 2016–2026 window passes, but that window is post-hoc: the
> weights were chosen after seeing it. The expanding walk-forward misses the SPY drawdown
> bar (30.22% vs 23.31%) and the pre-seal re-selected sealed run misses all three
> sealed metrics (7.15% / 0.543 / 9.68% vs SPY 10.98% / 0.923 / 6.96%). The fixed sealed
> book is shown separately and is not treated as parameter-clean. The 40% hard risk cap
> is respected. Full evidence is in
> [`reports/RESULTS.md`](reports/RESULTS.md).

## Strategy: NekoTrend 80/10/10

| Rule | Value |
|---|---|
| Sleeves | QQQ 80%, BTC 10%, ETH 10% |
| Trend filter | 126-trading-day time-series momentum, evaluated at each close |
| Defensive leg | SHY when a sleeve is below its own trend |
| Volatility ceiling | 10% annualised, trailing 20 days, applied daily |
| Leverage | none — risky weights are capped at 100% |
| Direction | long-only |
| Rebalance | monthly, with daily risk exits and daily vol scaling |
| Execution | signal at close `t`, fill at the open of `t+1` |
| Costs | 15 bps ETF / 30 bps crypto, one-way |

A sleeve is held only while its close is above its close 126 trading days ago. The
volatility overlay scales the whole risky book by `min(1, 10% / ex-ante vol)`. Anything
not invested earns the SHY return.

## Results

Benchmark: SPY from the same archive, measured with the same open-to-open convention.
Primary table is monthly; the daily table is in the report.

### 2016–2026 post-hoc holdout — PASS (but post-hoc)

| Metric | NekoQuant | SPY |
|---|---:|---:|
| CAGR | **16.53%** | 14.31% |
| Sharpe | **1.319** | 0.940 |
| Max drawdown | **21.11%** | 23.31% |
| Volatility | 12.23% | 15.61% |

### Expanding walk-forward, 2016–2026 — 2 of 3

| Metric | NekoQuant | SPY |
|---|---:|---:|
| CAGR | **23.15%** | 14.29% |
| Sharpe | **1.127** | 0.941 |
| Max drawdown | 30.22% | **23.31%** |

### Sealed last 24 months, fixed headline book — 2 of 3

| Metric | NekoQuant | SPY |
|---|---:|---:|
| CAGR | 10.49% | **10.98%** |
| Sharpe | **1.055** | 0.923 |
| Max drawdown | **4.80%** | 6.96% |

The original fixed-book choice was made after exploration, so the fixed sealed run is
not parameter-clean. A grid re-selected on the same pre-seal data chose a no-vol-target
variant and did worse on the sealed window: 7.15% / 0.543 / 9.68%. That fragility is reported, not hidden.

### Pre-registered diversified book — FAIL

Fixed before the holdout, this SPY/QQQ/EFA/EEM/TLT/IEF/GLD/BTC/ETH book produced
10.91% / 1.064 / 14.99% versus SPY's 14.31% / 0.940 / 23.31%. It improves risk but does
not beat SPY on return, so it fails the contract. It stays in the engine as a negative
control (`StrategyParams::diversified_failed`).

**Hard risk cap:** the largest drawdown anywhere in the evidence is 30.22%, below the
40% ceiling. The cap is a constraint, not a target.

**Selection-bias diagnostics:** the headline holdout Deflated Sharpe is 0.998 across 192
declared trials. The walk-forward Deflated Sharpe is 0.985 across 330 trials. A stationary
bootstrap of the holdout monthly Sharpe gives a 90% interval of 0.886–1.918 and maxDD
9.00%–24.29%. These are estimates with real uncertainty, not proof.

## Project layout

```
src/
  data.rs         streaming Stooq parser, crypto disambiguation, point-in-time alignment
  strategy.rs     sleeve definitions, trend signal, ex-ante volatility, validation
  backtest.rs     daily simulation, next-open execution, costs, no-leverage cap
  walkforward.rs  expanding walk-forward, sealed evaluation, candidate grid
  metrics.rs      CAGR, Sharpe, Sortino, maxDD, Calmar, Newey-West
  stats.rs        Deflated Sharpe, stationary bootstrap
  report.rs       results.json, RESULTS.md, CSV exports
  dashboard.rs    self-contained offline HTML dashboard (inline SVG)
  paper.rs        Alpaca paper-trading client and rebalance planner
  main.rs         CLI
tests/
  no_lookahead.rs future-corruption regression, leverage cap, cost monotonicity
  integration.rs  end-to-end API checks
research/         reproducible Python provenance for every exploratory decision
docs/             data notes, methodology, source ledger, quality plan
reports/          generated evidence (tracked), including results.json and dashboard.html
```

## Quickstart

Prerequisites: Rust (GNU toolchain works), a read-only Stooq-format archive, and Windows
or Linux. Nothing is copied out of the archive.

```sh
cargo fmt
cargo check --all-targets
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Full research run (holdout + walk-forward + sealed + bootstrap + dashboard):

```sh
cargo run --release -- research --data "<archive>" --out reports
```

Faster variants:

```sh
cargo run --release -- backtest   --data <archive> --out reports
cargo run --release -- walkforward --data <archive> --out reports
cargo run --release -- signals    --data <archive> --out reports
```

Global flags: `--start YYYYMMDD` (default `20160101`), `--end YYYYMMDD` (default
`20261231`), `--data`, `--out`. Use `--help` on any subcommand.

## Daily signals

`signals` reads the archive, evaluates the strategy at the latest close and writes
`reports/signals.json` plus a human table. The target applies at the **next open**.

```sh
cargo run --release -- signals --data <archive>
```

`scripts/daily-signals.ps1` wraps this for a scheduled task. The archive is third-party
and may lag; check `signal_date_iso` before acting.

## Dashboard

Every research run writes `reports/dashboard.html`: one offline file with the contract
table, equity and drawdown SVGs, monthly heatmap, walk-forward folds, sealed results,
year-by-year returns and the last rebalance portfolio. Re-render it from JSON with:

```sh
cargo run --release -- dashboard --input reports/results.json
```

## Alpaca paper trading

The bridge targets `https://paper-api.alpaca.markets` only. Credentials are read from the
environment or a gitignored `.env`; they are never compiled in and never written to a
report. Copy `.env.example` to `.env` and fill in your **paper** keys.

```sh
cargo run --release -- paper account
cargo run --release -- paper positions
cargo run --release -- paper orders --status all
cargo run --release -- paper rebalance --data <archive>            # dry run
cargo run --release -- paper rebalance --execute --data <archive>  # sends paper orders
cargo run --release -- paper cancel-all
```

Safety rails:

- refuses any endpoint other than `https://paper-api.alpaca.markets`; there is no live-trading override;
- `rebalance` is a dry run without `--execute`;
- orders are long-only, notional-sized, with closes and sells submitted before buys;
- a pre-trade sanity check rejects buys above equity plus sale proceeds;
- no leverage and no shorting exist anywhere in the strategy or the bridge.

**Rotate any key that has ever appeared in chat or a screenshot.** `.env` is ignored by
`git`; only `.env.example` is tracked.

## Data

The engine reads a read-only daily archive in Stooq CSV format:

- US ETFs/indices/stocks: `US -TXT-FORMATE/data/daily/us`
- crypto: `WORLD-TXT-FORMATE/data/daily/world/cryptocurrencies`

Crypto symbols collide with US tickers (the archive really contains a US `BTC`), so a
fixed allowlist (`data::CRYPTO_TICKERS`) forces BTC/ETH to the crypto files. Alignment is
strictly “last observation at or before date”, which carries a weekend crypto bar into the
next US session without inventing a price. No file in the archive is modified. See
[`docs/DATA.md`](docs/DATA.md).

## Methodology

The governing invariant is: **no value derived from a date after the signal date may
influence a signal.** Signals use closes up to `t`; execution uses the open of `t+1`.
`tests/no_lookahead.rs` corrupts every future price and asserts that past returns are
bit-identical.

Details, including the volatility estimator and cost model, are in
[`docs/METHODOLOGY.md`](docs/METHODOLOGY.md). The research trail — every exploratory
script, including the failures — is in [`research/`](research/) and
[`docs/RESEARCH.md`](docs/RESEARCH.md). Python provenance reads `NEKOQUANT_ARCHIVE=<archive>`; no local username path is hard-coded.

## Caveats

- The 2016–2026 headline is **post-hoc**. It is evidence about the data, not a clean
  out-of-sample test. The walk-forward and sealed windows are the honest checks.
- Survivorship bias remains: the archive lists instruments that exist today. Dead ETFs and
  dead crypto tokens are missing.
- Crypto history is short, venue-dependent and exposed to exchange, custody and gap risk
  that a price series cannot model.
- Vendor-adjusted prices cannot be independently verified for dividend/split treatment.
- Costs are assumptions (15/30 bps one-way), not measured fills. Stress slippage is worse.
- The Sharpe confidence interval is wide. A backtest is a hypothesis, not a promise.
- Nothing here is investment advice. Paper trading only.

## Author and official sources

**Author:** Vaibhav (legal name)

- GitHub: <https://github.com/thisisforlearn>
- GitLab: <https://gitlab.com/neko-meow>
- Hugging Face: <https://huggingface.co/neko-i-am-a-cat>
- Email: <a.nekomeowpurr@proton.me>
- Backup email: <nekosite@proton.me>

Official project sources are (1) GitHub <https://github.com/thisisforlearn/nekoquant>
and (2) GitLab <https://gitlab.com/neko-meow/nekoquant>. **If mirrors differ, GitHub is
authoritative; GitLab is kept up to date and both are pushed.** Requests and suggestions
may be emailed to `a.nekomeowpurr@proton.me` (priority) or `nekosite@proton.me` (backup).
If you see this code elsewhere, treat it as an unofficial copy and verify against those
sources.

## License

GNU General Public License v3.0. See [`LICENSE`](LICENSE) and <https://www.gnu.org/licenses/gpl-3.0.en.html>.
