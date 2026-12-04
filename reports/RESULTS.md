# NekoQuant — backtest report

**Generated:** 2026-12-04T16:53:05Z  
**Archive:** `data-stocks-read-only-not-delete-anything`  
**Version:** 0.1.0  
**Research status:** POST-HOC HOLDOUT + SEALED + WALK-FORWARD

**Overall verdict:** FAIL ? strict three-metric contract requires higher CAGR, higher Sharpe and smaller max drawdown than SPY, with max drawdown <= 40%. This verdict uses only the expanding walk-forward and the pre-seal re-selected sealed run; the fixed-sealed and 2016-2026 post-hoc numbers are reported separately. The post-hoc headline cannot turn the overall verdict into PASS.

**Post-hoc 2016-2026 holdout:** PASS

> The headline 2016-2026 comparison is post-hoc: the 80/10/10 QQQ/BTC/ETH weights were chosen after exploring that window. A fixed sealed window is not re-selected inside this run, but those parameters are not proven pre-registered before it. The genuinely re-selected-on-pre-seal sealed run and the expanding walk-forward are the cleaner checks; read all evidence before believing anything.

## Strategy

**NekoTrend 80/10/10**

- Sleeves: QQQ 80%, BTC 10%, ETH 10%
- Time-series momentum lookback: 126 trading days
- Volatility ceiling: 10.00% (trailing 20 days)
- Cash / defensive leg: SHY
- Universe: 4 assets; benchmark SPY; long-only; no leverage
- Costs: 15 bps ETF, 30 bps crypto, one-way; next-open execution; monthly rebalance

## Contract vs SPY (2016–2026)

### Monthly measurement (primary)

| Metric | NekoQuant | SPY | Condition |
|---|---:|---:|---|
| CAGR | 16.53% | 14.31% | PASS |
| Annualised volatility | 12.23% | 15.61% | — |
| Sharpe | 1.319 | 0.940 | PASS |
| Sortino | 2.760 | 1.472 | — |
| Max drawdown | 21.11% | 23.31% | PASS |
| Calmar | 0.783 | 0.614 | — |
| Newey–West t (excess) | 0.374 | — | — |
| Observations | 131 | 131 | — |

### Daily measurement

| Metric | NekoQuant | SPY | Condition |
|---|---:|---:|---|
| CAGR | 16.60% | 14.37% | PASS |
| Annualised volatility | 10.27% | 17.01% | — |
| Sharpe | 1.547 | 0.875 | PASS |
| Sortino | 2.309 | 1.215 | — |
| Max drawdown | 24.48% | 32.05% | PASS |
| Calmar | 0.678 | 0.448 | — |
| Newey–West t (excess) | 0.240 | — | — |
| Observations | 2741 | 2741 | — |

## Selection-bias diagnostics

The 2016–2026 result is supported by 192 candidate evaluations in the relevant search. The Deflated Sharpe Ratio, which penalises that search, is **0.998** (0.5 means the result is no better than the expected maximum of the trials).

## Walk-forward (expanding, out-of-sample)

| Fold | Test year | Selected | Train Sharpe | Test CAGR | Test Sharpe | Test maxDD | SPY CAGR | SPY Sharpe |
|---|---:|---|---:|---:|---:|---:|---:|---:|
| 2016 | 2016 | WF q70/b10/e20 lb126 vt0 | 1.239 | 67.31% | 1.985 | 3.88% | 14.51% | 1.625 |
| 2017 | 2017 | WF q70/b20/e10 lb126 vt10 | 1.306 | 91.76% | 4.132 | 1.78% | 21.65% | 4.437 |
| 2018 | 2018 | WF q80/b10/e10 lb126 vt0 | 1.553 | -0.68% | 0.078 | 16.10% | -5.05% | -0.232 |
| 2019 | 2019 | WF q80/b10/e10 lb126 vt0 | 1.407 | 9.75% | 0.642 | 7.30% | 32.77% | 1.998 |
| 2020 | 2020 | WF q80/b10/e10 lb126 vt0 | 1.359 | 54.03% | 1.513 | 18.22% | 17.06% | 0.679 |
| 2021 | 2021 | WF q70/b20/e10 lb126 vt10 | 1.392 | 14.82% | 1.478 | 3.60% | 28.43% | 2.559 |
| 2022 | 2022 | WF q80/b10/e10 lb126 vt0 | 1.418 | -28.50% | -2.168 | 28.50% | -18.79% | -0.801 |
| 2023 | 2023 | WF q70/b15/e15 lb126 vt0 | 1.240 | 42.89% | 2.224 | 8.04% | 25.85% | 1.685 |
| 2024 | 2024 | WF q80/b10/e10 lb126 vt0 | 1.278 | 30.55% | 1.493 | 7.14% | 26.54% | 2.333 |
| 2025 | 2025 | WF q80/b10/e10 lb126 vt0 | 1.290 | 8.28% | 0.667 | 8.74% | 17.95% | 1.603 |
| 2026 | 2026 | WF q80/b10/e10 lb126 vt12 | 1.280 | 9.55% | 0.715 | 5.85% | 7.31% | 0.568 |

**Aggregate OOS:** CAGR 23.15% / Sharpe 1.127 / maxDD 30.22% vs SPY 14.29% / 0.941 / 23.31%.
**Trials:** 330; **Deflated Sharpe:** 0.985.

## Sealed last 24 months

The headline configuration **NekoTrend 80/10/10** is evaluated without re-selection inside this run; its training Sharpe through the seal was 1.274. However, the original choice of this configuration was made after exploratory analysis, so this fixed sealed run is **not** proven to be parameter-clean. The pre-seal re-selected sealed run below is the cleaner OOS check.

| Metric | NekoQuant | SPY |
|---|---:|---:|
| CAGR | 10.49% | 10.98% |
| Sharpe | 1.055 | 0.923 |
| maxDD | 4.80% | 6.96% |

Trials 192; Deflated Sharpe 0.878. Verdict: **FAIL**.

### Re-selection sensitivity (negative)

A grid search on the same pre-seal data chose **WF q80/b10/e10 lb126 vt0**. On the sealed window it produced:

| Metric | Re-selected | SPY |
|---|---:|---:|
| CAGR | 7.15% | 10.98% |
| Sharpe | 0.543 | 0.923 |
| maxDD | 9.68% | 6.96% |

This fragility is why the sealed result is not treated as a clean pass.

## Pre-registered diversified book (negative control)

| Metric | Diversified trend | SPY |
|---|---:|---:|
| CAGR | 10.91% | 14.31% |
| Sharpe | 1.064 | 0.940 |
| maxDD | 14.99% | 23.31% |

Verdict: **FAIL**. This book was fixed before the holdout and is reported honestly as a failure.

## Bootstrap uncertainty

Stationary bootstrap, 300 paths, mean block 3: Sharpe 90% CI [0.886, 1.918], median 1.338; maxDD 90% CI [9.00%, 24.29%], median 15.23%.

## Year-by-year

| Year | NekoQuant | SPY |
|---:|---:|---:|
| 2016 | 27.38% | 14.67% |
| 2017 | 86.38% | 21.33% |
| 2018 | -5.36% | -6.42% |
| 2019 | 5.32% | 34.02% |
| 2020 | 32.83% | 18.17% |
| 2021 | 17.38% | 28.61% |
| 2022 | -19.57% | -17.99% |
| 2023 | 22.92% | 24.71% |
| 2024 | 19.55% | 26.43% |
| 2025 | 11.77% | 17.71% |
| 2026 | 9.02% | 6.68% |

## Last rebalance portfolio

As of 2026-11-02 (weights are fractions of equity; cash earns the defensive leg):

| Instrument | Weight |
|---|---:|
| QQQ | 34.82% |
| Cash | 65.18% |

## Caveats

- The 2016–2026 result is **post-hoc**: the weight vector was selected after exploratory analysis of that window. It is not a clean holdout.
- The expanding walk-forward and the pre-seal re-selected sealed run are the cleaner OOS checks; the fixed sealed window is only no-re-selection, not proof the parameters were pre-registered.
- The archive contains currently-listed instruments; delisted ETFs and dead crypto tokens are missing, so survivorship bias remains.
- Crypto history is short, venue-dependent and has gap risk; the backtest cannot model exchange failure or custody risk.
- Prices are vendor-adjusted; the dividend/split convention is not independently verifiable.
- Costs are assumptions (15 bps ETF, 30 bps crypto one-way), not measured fills. Slippage in stress is worse.
- A backtest is a hypothesis, not a promise. Nothing here is investment advice.

## Reproduce

```sh
cargo run --release -- backtest --data <archive> --out reports
cargo run --release -- walkforward --data <archive> --out reports
```

