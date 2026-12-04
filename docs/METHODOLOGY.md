# Reproducible methodology

This document specifies exactly what NekoQuant computes. It describes the Rust
implementation in `src/`, not a wish-list. All prices are decimal numbers parsed from
Stooq-format `<TICKER>,D,YYYYMMDD,...` text files.

**Governing invariant:** no value derived from a date after the signal date may influence a
signal. Signals use closes at or before `t`; execution uses the open of `t + 1`.

---

## 1. Data pipeline

### 1.1 Files and universe

- US instruments: `US -TXT-FORMATE/data/daily/us/**/*.txt`
- Crypto: `WORLD-TXT-FORMATE/data/daily/world/cryptocurrencies/**/*.txt`
- Every `.txt` file is indexed by the token before the first dot of its filename,
  upper-cased. The first file for a ticker wins.
- The research universe is `SPY, QQQ, EFA, EEM, TLT, IEF, GLD, BTC, ETH, SHY`.
  SPY is loaded twice: as an asset and as the benchmark calendar.

Crypto tickers collide with US listings. A fixed allowlist
(`data::CRYPTO_TICKERS`) forces `BTC`, `ETH`, `SOL`, … to the crypto archive. This is not
cosmetic: the US archive contains a listed instrument whose ticker is `BTC` and whose
price history is completely different. Without the allowlist the backtest silently
trades the wrong asset.

### 1.2 Parsing

Only `date`, `open` and `close` are retained. A row is skipped when the date cannot be
parsed, or when open/close is not finite and strictly positive. Bars are sorted by date
and deduplicated (last row wins). A file with no valid bars is an error, not a silent
zero.

The parser is streaming per file and parallel across tickers (`rayon`), with an
`indicatif` progress bar. Nothing is written to the archive.

### 1.3 Alignment

The benchmark (SPY) calendar defines the row index. For every other instrument and every
calendar date `d`, the aligned bar is the **last raw bar with date ≤ d**. Before the first
bar the value is `NaN`. This is deliberately point-in-time:

- a US holiday uses the previous US close;
- a crypto weekend bar is carried into the next US session;
- a missing ETF print cannot borrow a future price.

`NaN` is treated as “not tradable”: the sleeve cannot be entered, and its contribution is
zero for that day. No `NaN` is forward-filled from the future.

---

## 2. Strategy

`StrategyParams` contains the sleeves, a lookback, a volatility target, a volatility
lookback and a cash instrument. Base sleeve weights must be non-negative and sum to
exactly 1.0; the engine refuses to run otherwise.

### 2.1 Trend signal

For instrument `i` at index `t`:

```
signal(i, t) = close[i, t] > close[i, t - lookback]
```

`lookback = 126` trading days. A `NaN` on either side means “off”. The signal is evaluated
at the close of `t - 1` when trading at the open of `t`.

### 2.2 Nominal weights

At each month boundary, the nominal (pre-scaling) weight of sleeve `i` is:

```
nominal[i] = weight[i] if signal(i, t-1) else 0
```

Between month boundaries, a sleeve is exited the day after its signal turns off. A sleeve
that turns back on is re-entered at its full nominal weight, still scaled by the current
volatility multiplier.

### 2.3 Volatility ceiling

The ex-ante volatility of the *nominal* book is estimated from close-to-close returns over
the trailing `vol_lookback = 20` days. Each day’s return uses the signal that was
knowable at the previous close, and the defensive leg for sleeves that were off. The
annualisation factor is `sqrt(252)`.

```
scale(t) = min(1, vol_target / ex_ante_vol(t))     if ex_ante_vol is finite and > 0
         = 0                                        otherwise / insufficient data
target[i] = nominal[i] * scale(t)
```

`vol_target = 0.10`. The multiplier changes daily, so a volatility spike de-risks
immediately rather than waiting for month-end. It is capped at 1: the strategy never
levers. If the trailing estimate is insufficient, non-finite, or ~zero, `scale` returns
`0`, parking capital in SHY rather than silently disabling the ceiling. The risky book is additionally rescaled if its sum ever exceeds 1.

### 2.4 Cash

`cash_weight = max(0, 1 - sum(target))`. It earns the open-to-open return of SHY. When a
sleeve is off, its capital is effectively in the cash leg; the engine does not track a
separate “off” bucket.

---

## 3. Execution and costs

At the open of day `t`, the engine trades from the previous drifted weights to
`target(t)`, which was decided from closes at `t - 1`. The return of day `t` is measured
from the open of `t` to the open of `t + 1`.

One-way cost is charged on the absolute weight change of each risky sleeve:

```
cost = sum_i |target[i] - current[i]| * bps_i / 10_000
```

- ETF: 15 bps one-way
- crypto: 30 bps one-way

Moving to cash is a sale of the risky leg, so it is charged once. Buying cash is not
charged. Costs are deducted from the day’s return. Weights then drift by their realised
returns, so the next day’s turnover is measured against the actual portfolio rather than a
stale target.

This convention is slightly different from the Python prototype, which compounded daily
net returns. Both use next-open execution; small differences in the headline numbers come
from this and from the volatility-estimator start-up window.

---

## 4. Metrics

All metrics are computed twice: on daily returns (252 periods/year) and on calendar-month
compounded returns (12 periods/year). The monthly table is the primary contract because
the strategy is monthly-rebalanced and because monthly returns are less sensitive to
asynchronous crypto closes.

- **CAGR:** `(Π(1+r))^(periods_per_year / n) - 1`
- **Annualised volatility:** sample standard deviation × `sqrt(periods_per_year)`
- **Sharpe:** arithmetic mean × `periods_per_year / annualised volatility`; risk-free rate
  is assumed zero and this is stated explicitly
- **Sortino:** mean / downside deviation (squared negative returns / n)
- **Max drawdown:** maximum peak-to-trough decline of the compounded wealth path
- **Calmar:** CAGR / max drawdown
- **Newey–West t:** HAC standard error of the mean excess return over the benchmark,
  Bartlett weights, 3 lags monthly / 5 daily
- **Hit rate, turnover, exposure:** descriptive diagnostics

The contract compares monthly strategy metrics with monthly SPY metrics:

```
PASS iff CAGR_s > CAGR_b AND Sharpe_s > Sharpe_b AND maxDD_s < maxDD_b
```

The 40% drawdown cap is a hard risk constraint applied to every evaluated window.

---

## 5. Validation design

### 5.1 Post-hoc holdout

2006-01-01 → 2015-12-31 is the early window; 2016-01-01 → the archive end is the headline
window. The headline strategy was *found* by exploring this window in Python, so the Rust
result is explicitly labelled **post-hoc**. It is not a clean holdout.

### 5.2 Expanding walk-forward

For each test year `Y` from 2016 to the last complete year:

1. Train on 2006-01-01 → 31 December `Y-1` (expanding, never truncated).
2. Select the configuration with the highest training Sharpe, subject to a 40% drawdown
   penalty (`score = Sharpe` if `maxDD ≤ 40%`, else `-10 - maxDD`).
3. Trade the whole of year `Y` with that configuration.
4. Concatenate all out-of-sample years and compute aggregate metrics.

The candidate grid is 5 weight vectors × 2 lookbacks × 3 volatility targets = 30
configurations. Every trial Sharpe is retained; the Deflated Sharpe Ratio uses all 330
fold-trials.

### 5.3 Sealed last 24 months

The final 24 months (2024-12-01 → archive end) are evaluated two ways:

- **Fixed headline book:** no re-selection inside this run. Because the original choice
  of these parameters was made after exploratory analysis, this is *not* proof the
  parameters were pre-registered before the sealed window.
- **Re-selected book:** a fresh grid search on data through 2024-11-30. This is a
  robustness check and is reported even though it is worse.

### 5.4 Deflated Sharpe Ratio

Bailey & López de Prado (2014), with the expected maximum of `N` trials:

```
SR0 = sqrt(Var(SR_trials)) * ((1-γ)·Φ⁻¹(1-1/N) + γ·Φ⁻¹(1-1/(N·e)))
DSR = Φ( (SR - SR0) * sqrt(n-1) / sqrt(1 - skew·SR + (kurt-1)/4·SR²) )
```

`SR` is the per-observation Sharpe. The reported trial count is at least 192, the size of
the exploratory search, even when a smaller grid is re-run. DSR is a diagnostic, not a
pass/fail gate.

### 5.5 Bootstrap

Stationary bootstrap (Politis & Romano, 1994) with geometric blocks, mean block 3 months,
300 paths, fixed seed. Reports the 5th/50th/95th percentiles of annualised Sharpe and max
drawdown. It measures sampling noise, not model risk.

---

## 6. Paper trading

The Alpaca bridge uses only `https://paper-api.alpaca.markets`. Credentials are read from
`APCA_API_KEY_ID` / `APCA_API_SECRET_KEY` in the environment or a gitignored `.env`.

`plan_rebalance` compares the target weights with current position market values, adds the
cash leg (SHY), and emits buy/sell/close/hold legs with a $25 dead band. `sanity_check`
rejects buys above equity plus sale proceeds. `execute_plan` submits closes and sells
before buys. Notional market orders are used; crypto pairs are `BTC/USD` and `ETH/USD`
with `time_in_force=gtc`. The command is a dry run without `--execute`.

No code path can short, lever, or route to a live endpoint. The endpoint is parsed
and must be exactly `https://paper-api.alpaca.markets`; `APCA_ALLOW_LIVE` is not a
supported escape hatch.

---

## 7. Reproducing a run

```sh
cargo run --release -- research --data <archive> --out reports
```

Writes:

- `reports/results.json` — complete machine-readable bundle
- `reports/RESULTS.md` — human report
- `reports/equity.csv`, `monthly.csv`, `folds.csv`
- `reports/dashboard.html` — offline dashboard
- `reports/signals.json` — only from the `signals` command

Tests:

```sh
cargo test --all-targets
```

The critical test corrupts every price after a cutoff, re-runs the backtest, and asserts
that every return strictly before the cutoff is bit-identical. It also asserts that no
exposure ever exceeds 100% and that higher costs monotonically reduce wealth.

---

## 8. Known limitations

- Survivorship bias: only currently-listed instruments are in the archive.
- Crypto: short history, exchange/custody risk, stablecoin and gap risk are not modelled.
- Vendor adjustments for dividends and splits cannot be independently verified.
- Costs and slippage are assumptions. Real fills, taxes and borrow are not modelled.
- The volatility target uses close-to-close returns; intraday gap risk is understated.
- The headline window was used during exploration. The walk-forward and sealed results are
  the defensible out-of-sample evidence, and they do not pass all three conditions.
- A backtest is a hypothesis. Nothing here is investment advice.
