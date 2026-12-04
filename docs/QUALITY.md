# NekoQuant top-of-quality plan

This is the quality bar for the project, not a claim that every item has already been
measured. The generated `reports/RESULTS.md` and `reports/results.json` are the evidence;
this document says how it is produced and checked.

## 0. What “exactly what I want” means here

The accepted contract is strict and honest:

- **Rust**, long-only, **no leverage**, multi-asset (global index + bonds + crypto).
- Beat SPY on **CAGR AND Sharpe AND max drawdown** on untouched out-of-sample evidence.
- **40% max-drawdown hard cap**; lower is better.
- Both **train 2005–2015 / holdout 2016–2026** and **expanding walk-forward with last 24
  months sealed, all folds**. Sealed fixed + pre-seal re-selected sensitivity are shown.
- Full CLI + backtest + report + daily signals + offline dashboard + **Alpaca paper**.
- If nothing honestly passes: **FAIL + best evidence**. No hidden tuning on the seal.
- No lookahead, verified by a future-corruption regression test, not just by review.
- Never commit API keys; `.env` only. **Paper trading only** in this binary.

If a requirement above is ambiguous in code review, the safe default is: fewer moving
parts, clearer evidence, no leverage, no live endpoint, no hidden state.

## 1. Quality attributes (priority order)

1. **Correctness / no-lookahead** — every return is known only after it happens.
2. **Honesty** — PASS/FAIL, trials, DSR, bootstrap, costs, post-hoc vs OOS are stated.
3. **Safety** — paper-only, dry-run default, no shorts, no leverage, no key commits.
4. **Reproducibility** — pinned Rust, `Cargo.lock`, read-only data, deterministic runs.
5. **Robustness** — NaN/empty data rejected, partial failures reported, no silent cash.
6. **Speed** — measured on real data; no performance claim without a benchmark.
7. **Portability** — no local username paths, no C-drive writes from the project.

## 2. Build and test gates (applied before every commit and in CI)

```sh
cargo fmt --all
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo clippy --fix --all-targets --allow-dirty --allow-staged   # safe fixes first
cargo test --all-targets
cargo nextest run --all-targets                                 # if installed; else cargo test
cargo build --release
```

`cargo clippy --fix` is safe-fix only; it never weakens a test. `cargo nextest` is optional
and not vendored; `cargo test` is the verified fallback. `cargo doc` should build without
warnings. Python provenance (`research/`) is checked with `ruff`, `pytest`, and `pyright`
when those tools are available; it is not part of the shipped Rust gate.

## 3. Correctness gates

- **No-lookahead:** corrupt every price strictly after a cutoff; past returns must be
  bit-identical (`tests/no_lookahead.rs`).
- **Execution:** signal at close `t`, fill at open `t+1`, no future-aligned bar.
- **Risk:** risky exposure `<= 1.0` every day; cash/defensive leg is SHY; no shorts;
  no leverage. No-leverage is tested even with costs.
- **Costs:** one-way 15 bps ETF / 30 bps crypto; monotonic in cost; no double charge.
- **Metrics:** daily + monthly; sample vs population stated; annualisation stated;
  benchmark same convention; DSR/bootstrap deterministic with fixed seed.
- **Validation:** post-hoc labeled; walk-forward expanding; sealed excluded from
  selection; re-selected sensitivity reported; 40% cap checked per window.
- **Daily signals:** valid JSON, `execute_at=next open`, no key in output.

## 4. Data gates

- read-only external archive; nothing in `D:\data-stocks-read-only-not-delete-anything`
  is written or deleted; no file outside project is touched without permission.
- Stooq parser rejects invalid/non-positive/non-finite bars; sorted + deduped.
- crypto allowlist forces BTC/ETH to crypto files (US `BTC` collision); point-in-time
  last-at-or-before alignment; no future fill; symlinks skipped.
- `NEKOQUANT_ARCHIVE` for provenance scripts; no hard-coded `C:\Users\...` path.

## 5. Security / release gates

- `.env` ignored, `.env.example` placeholder only; `git check-ignore -v .env`.
- scan staged files for key/token patterns; no account UUIDs in reports.
- Alpaca endpoint parsed: exact `https://paper-api.alpaca.markets`, no userinfo, no
  lookalike host, no query/fragment, HTTPS only; no live override.
- `paper rebalance` dry-run; `--execute` sends **paper** orders; closes/sells before
  buys; long-only notional; pre-trade sanity; deterministic client_order_id; partial
  failure reported; no shorting; no key printed; account id masked.
- `reports/`, `target/`, `research/__pycache__/`, `.nextest-tools/` not packaged.
- GNU GPL v3; author Vaibhav; no other AI/company credited.

## 6. Performance discipline

- Measure first; keep `research` reproducible; progress bars on long operations.
- Prefer borrowed data, reusable buffers, streaming parse, `rayon` over independent
  files; avoid `O(N^2)` scans where a prefix/suffix scan suffices.
- Do **not** claim speed without before/after timings on this machine.
- **GPU:** no GPU path is shipped. This workload is small (`~5.5k × 10`) and dominated by
  I/O + sequential portfolio state, so GPU acceleration is not claimed. If a separate
  iGPU workload is requested, use Vulkan/wgpu on the Intel Xe with measured occupancy,
  workgroups, coalescing, buffer reuse, correctness-vs-CPU checks; no silent CPU fallback;
  never modify the reference shader at
  `D:\prove-of-igpu-usefull-dont-writeanything-in-this-or-change-this-code-ordelete-this`.
  CPU features target AVX2 only (this machine has no AVX-512).

## 7. Definition of done for a change

1. No known correctness/security regression; no lookahead.
2. `fmt`, `check`, `clippy -D warnings`, tests, release build all green.
3. Generated `reports/` re-rendered from real data; no stale numbers in README/docs.
4. No secrets staged; no temp dirs; no `QuantPurr` stale name.
5. Subagent audit → fix loop run **at least three times**; findings addressed or
   explicitly documented; speed audit done; honesty about what was not verified.
6. Pushed to GitHub `thisisforlearn/nekoquant` and GitLab `neko-meow/nekoquant`;
   author `Vaibhav`; credit `https://github.com/thisisforlearn`.
7. Gotify notification sent and reply channel polled 20s × up to 5 min (report found /
   no reply); Gotify credentials never stored in repo.

## 8. Author / sources

Author **Vaibhav**. GitHub <https://github.com/thisisforlearn>; GitLab
<https://gitlab.com/neko-meow>; Hugging Face <https://huggingface.co/neko-i-am-a-cat>;
email <a.nekomeowpurr@proton.me>; backup <nekosite@proton.me>; suggestions to the same
addresses. GNU GPL v3.0: <https://www.gnu.org/licenses/gpl-3.0.en.html>.
