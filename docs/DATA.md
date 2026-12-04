# NekoQuant - Dataset profile (local read-only Stooq archive)

All numbers below were measured with read-only shell/Python scans of the source data on
2026-12-04. No files in the source tree were modified. Facts are labelled **measured**;
interpretations are labelled **inference**.

NekoQuant uses a 10-instrument universe from this archive: `SPY, QQQ, EFA, EEM, TLT, IEF,
GLD, BTC, ETH, SHY`. The stock cross-section described below is retained because it was
used by the earlier QuantPurr study and because it documents the archive's hazards.

## 0. Crypto and ticker collisions (measured)

Crypto lives under
`WORLD-TXT-FORMATE\data\daily\world\cryptocurrencies\` as `*.v.txt` files. `BTC` starts on
**2010-07-17** at $0.04951; `ETH` starts on **2015-08-07**. The last rows are in November
2026. Crypto files include weekends.

The US archive also contains a listed instrument with ticker **BTC** whose history starts
in 2024 at a price near $27. A loader that prefers the US archive will silently trade the
wrong asset. NekoQuant therefore uses an explicit allowlist
(`src/data.rs::CRYPTO_TICKERS`) and routes those symbols to the crypto archive first.
There is no fuzzy matching.

Alignment uses the last observation at or before each US date. A crypto Saturday/Sunday
bar is carried into Monday's US session; no future price is ever used.

## 1. Universe layout and file counts (measured)

Root `US -TXT-FORMATE\data\daily\us` contains **6** top-level folders, not 4 — there are
two extra `nysemkt` folders. Several top-level folders hold no files directly; their
files live in numbered batch subfolders (apparently to keep each batch ≤ 2000 files).

| Folder | Subfolder | `.txt` files |
|---|---|---:|
| nasdaq etfs | (root) | 1008 |
| nasdaq stocks | 1 | 2000 |
| nasdaq stocks | 2 | 2000 |
| nasdaq stocks | 3 | 646 |
| nasdaq stocks | **subtotal** | **4646** |
| nyse etfs | 1 | 2000 |
| nyse etfs | 2 | 936 |
| nyse etfs | **subtotal** | **2936** |
| nyse stocks | 1 | 2000 |
| nyse stocks | 2 | 2000 |
| nyse stocks | 3 | 491 |
| nyse stocks | **subtotal** | **4491** |
| nysemkt etfs | (root) | 2 |
| nysemkt stocks | (root) | 321 |
| **TOTAL** | | **13 404** |

Stocks: 4646 + 4491 + 321 = **9458** files. ETFs: 1008 + 2936 + 2 = **3946** files.
Total bytes ≈ 2 047 982 219 (**1.91 GB**).

### Duplicate ticker names (measured)
Only two names repeat, both the same ticker in two folders:

- `iqei.us.txt` — `nyse etfs\1\iqei.us.txt` and `nysemkt etfs\iqei.us.txt`
- `iqel.us.txt` — `nyse etfs\1\iqel.us.txt` and `nysemkt etfs\iqel.us.txt`

Counts: 13 404 file paths, 13 402 distinct file names. A loader that keys by file name
(or by `<TICKER>`) will double-count these two instruments.

## 2. Dates and SPY (measured)

`spy.us.txt` lives at `US -TXT-FORMATE\data\daily\us\nyse etfs\2\spy.us.txt`
(**not** in an ETF root folder). Header is
`<TICKER>,<PER>,<DATE>,<TIME>,<OPEN>,<HIGH>,<LOW>,<CLOSE>,<VOL>,<OPENINT>`;
dates are `YYYYMMDD`, `PER=D`, `TIME=000000`.

First 3 lines:

```
<TICKER>,<PER>,<DATE>,<TIME>,<OPEN>,<HIGH>,<LOW>,<CLOSE>,<VOL>,<OPENINT>
SPY.US,D,20050225,000000,81.3714,82.3155,81.2967,82.1605,90420211.55294181,0
SPY.US,D,20050228,000000,81.9664,82.073,81.2078,81.5989,102618689.93155146,0
```

Last 3 lines:

```
SPY.US,D,20261124,000000,715.148,720.93,712.14,718.78,64343213,0
SPY.US,D,20261125,000000,703.2,718.43,695.45,716.7,73112796,0
SPY.US,D,20261127,000000,725.86,729.15,719.61,728.32,40442229,0
```

SPY: **2005-02-25 → 2026-11-27**, 5 474 physical lines = **5 473 data rows**.

**Global date range (all 13 404 files, measured):** earliest `<DATE>` = **1962-01-02**
(`nyse stocks\1\ge.us.txt`), latest `<DATE>` = **2026-11-27** (e.g.
`nasdaq etfs\aadr.us.txt`). Every file's rows are in ascending date order
(0/13 404 files unsorted). 11 597 of 13 395 non-empty files (86.6%) end exactly on
2026-11-27.

## 3. History length distribution (measured)

Measured across all 13 404 files (data rows = physical lines − 1 header):

| Minimum rows | Files meeting threshold | Share of universe |
|---:|---:|---:|
| ≥ 252 (~1 y) | 10 473 | 78.1% |
| ≥ 1 500 (~6 y) | 6 034 | 45.0% |
| ≥ 2 500 (~10 y) | 4 327 | 32.3% |
| ≥ 4 000 (~16 y) | 2 955 | 22.0% |

Row count per file: min 0, max 16 331. **9 files are empty** (header only, zero data
rows): `irhou.us.txt`, `lfacu.us.txt`, `lpcvu.us.txt`, `mtest-a.us.txt`,
`rngtu.us.txt`, `sciir.us.txt`, `tipg.us.txt`, `msgk-w.us.txt`, `msgr-w.us.txt`.
**1 538 files (11.5%) have fewer than 100 rows.** The largest first-year cohorts are
2005 (1 845 files), 2026 (2 324), 2025 (1 679), 2024 (1 027) — the universe is
heavily weighted toward recent listings.

## 4. Liquidity proxy — median `CLOSE * VOL` over last 20 rows (measured)

Deterministic systematic sample of **200 files** (every 67th path in sorted order,
covering all 6 folders); computed median of `close × volume` over each file's last 20
rows. n = 200.

| Percentile | Median daily dollar volume (USD) |
|---:|---:|
| min | 129 |
| p10 | 22 380 |
| p25 | 91 594 |
| p50 | 1 116 988 |
| p75 | 11 864 809 |
| p90 | 81 250 388 |
| p95 | 248 060 291 |
| max | 1 575 732 801 |

Counts above candidate cutoffs: ≥ $100k: 147 (73.5%); ≥ $500k: 114 (57.0%);
≥ $1M: 105 (52.5%); ≥ $5M: 69 (34.5%); ≥ $10M: 53 (26.5%); ≥ $50M: 28 (14.0%).
Last close in the sample: p25 = 10.14, median = 24.63, p75 = 44.06, max = 994.54,
min = 0.01.

**Caveat (measured + inference):** `VOL` is frequently fractional (e.g. SPY's first row
has 90 420 211.55294181, AAPL 2014-06-06 has 399 962 697.5151247), so `VOL` is an
adjusted quantity, not raw share volume. `close × volume` is therefore a *relative*
liquidity proxy; its absolute dollar level is not guaranteed to equal traded notional.

## 5. Data-quality anomalies

### Measured on the 200-file sample
- **Very short histories:** 17/200 files have < 100 rows. Smallest: `oaccu.us.txt` = 1
  row (2026-11-13), `ivea.us.txt` = 2 rows (2026-11-25/27), `enhe.us.txt` = 8 rows,
  `pnaq-r.us.txt` = 12, `csep.us.txt` = 15, `nuib.us.txt` = 24, `tspx.us.txt` = 28.
- **Zero volume:** 16/200 files contain at least one zero-volume row; 2 338 of 426 504
  sampled rows (0.55%) have `VOL == 0`.
- **Non-positive prices:** 1/200 files, 4 rows (0.0009%): `sptl.us.txt` on 2007-05-23,
  05-24, 05-25, 05-29 has `OPEN=0` and `LOW=0` while `HIGH=CLOSE≈13.74`. These are
  inconsistent OHLC bars and should be dropped.
- **Large calendar gaps:** 6/200 files have ≥ 1 gap of > 30 calendar days between
  consecutive rows; 15 gap instances total; largest gap 68 days. Examples:
  `rcat.us.txt` 2010-12-08 → 2011-02-14 (68 d), 2018-04-09 → 2018-06-15 (67 d),
  2010-09-03 → 2010-10-19 (46 d); `fcap.us.txt` 2008-10-27 → 2008-12-01 (35 d);
  `baccu.us.txt` 2026-07-29 → 2026-08-31 (33 d). Gaps may be trading halts,
  missing vendor data, or symbol reuse — not necessarily bad data, but they break
  "consecutive bar" assumptions.

### Global scale of the same anomalies (measured, full-universe scan)
Total data rows across the universe: **28 340 636**; median rows per file **1 297**.

- **Zero volume:** 947/13 404 files (7.1%) contain at least one zero-volume row;
  21 106/28 340 636 rows (0.074%) have `VOL == 0`. (The 200-file sample had a higher
  0.55% row rate because it over-samples short/recent listings.)
- **Non-positive prices:** 18/13 404 files (0.13%), 31/28 340 636 rows (0.00011%)
  have `OPEN/HIGH/LOW/CLOSE ≤ 0`.
- **Gaps > 30 calendar days:** 502/13 404 files (3.75%); largest observed gap
  **830 days**. Examples include `abi.us.txt` 2025-11-20 → 2025-12-24 (34 d) and
  2026-02-03 → 2026-03-12 (37 d), `agng.us.txt` 2016-06-21 → 2016-08-05 (45 d),
  `coro.us.txt` 2025-01-07 → 2025-02-27 (51 d), `efra.us.txt` 2025-04-10 →
  2025-05-27 (47 d). The 200-file sample rate (6/200 = 3.0%) is consistent with
  the global rate.

### Split / dividend adjustment (measured)
Known corporate actions show **no split-sized price jump**, so prices are split-adjusted:

| Ticker | Dates checked | Close before → after | Split | Observed |
|---|---|---|---|---|
| AAPL | 2014-06-06 → 2014-06-09 | 20.1866 → 20.5074 | 7:1 on 2014-06-09 | no 7× drop |
| AAPL | 2020-08-28 → 2020-08-31 | 120.863 → 124.965 | 4:1 on 2020-08-31 | no 4× drop |
| NVDA | 2024-06-07 → 2024-06-10 | 120.544 → 121.444 | 10:1 on 2024-06-10 | no 10× drop |
| TSLA | 2022-08-24 → 2022-08-25 | 297.097 → 296.07 | 3:1 on 2022-08-25 | no 3× drop |
| AMZN | 2022-05-27 → 2022-05-31 | 115.146 → 120.21 | 20:1 on 2022-06-06 | no jump |

**Inference (not proven):** levels below typical split-only adjusted closes plus
fractional volume factors are consistent with a *total-return* (dividend-adjusted)
price series. Consequence: `CLOSE` is a back-adjusted total-return series, not a
tradeable quoted price; do not use it directly for execution-price assumptions, and
do not assume dividends are separately reinvested. The exact adjustment convention
is undocumented — treat split/dividend adjustment as an uncertainty to validate
against a second vendor before trusting absolute return levels.

## 6. Survivorship bias / delisted tickers (measured + inference)

**Measured:** all 200 systematically sampled files have their last row in **2026**
(the sample spans every folder). The smallest new tickers have only 1–2 rows, dated
November 2026, i.e. recently listed names are present. No sampled file ends in 2025
or earlier.

Full-universe confirmation: **13 395 of 13 404 files (99.93%) have a last row in
2026**; the other 9 files have no rows at all. No file has a last date in 2025 or
earlier. Last-date clustering: 2026-11-27 (11 597 files), 11-25 (726), 11-24 (248),
11-23 (217), 11-20 (104), 11-19 (55), and the remainder spread across earlier
November/October dates.

**Inference (not certainty):** the universe looks like a *currently listed snapshot
as of ~2026-11-27* rather than a point-in-time universe with delisted names retained.
Two explanations fit the evidence: (a) genuinely only currently listed tickers are
distributed, or (b) the vendor extends/rebases every series to the snapshot date.
Either way, a backtest that forms a universe from this folder will not include names
that delisted mid-history, so expect **survivorship bias** — especially in the
1990s–2000s and for small/illiquid stocks. Do not treat cross-sectional ranks from
this dataset as point-in-time investable ranks.

## 7. US benchmark index availability (measured)

`WORLD-TXT-FORMATE\data\daily\world\indices` has **59** files; there is **no `^spx.txt`**
and no S&P 500 file by name. The only `spx` filename anywhere in the WORLD tree is
`cryptocurrencies\spx.v.txt` (a crypto asset, not the S&P 500).

Usable US index candidates (all with header `<TICKER>,<PER>,<DATE>,<TIME>,<OPEN>,...`):

| File | Ticker | First date | Last date | Data rows | Daily-return corr. vs SPY (overlap) |
|---|---|---|---|---:|---:|
| `indices cfds\^uslc.txt` | ^USLC (US large-cap CFD) | 2013-05-22 | 2026-11-27 | 3 506 | 0.9402 (3 401 common days) |
| `indices\^ndq.txt` | ^NDQ (Nasdaq Composite) | 1938-01-03 | 2026-11-27 | 22 956 | 0.9457 (5 473 common days) |
| `indices\^ndx.txt` | ^NDX (Nasdaq-100) | 1938-01-03 | 2026-11-27 | 22 954 | not computed |
| `indices\^sdxp.txt` | ^SDXP | 1999-03-15 | 2026-11-27 | 7 032 | 0.5184 (5 378 common days) |
| `stooq stocks indices\^_us.txt` | ^_US | 2016-02-16 | 2026-11-27 | 2 714 | 0.8243 (2 713 common days) |

**Recommendation:** use `nyse etfs\2\spy.us.txt` (2005-02-25 → 2026-11-27) as the
primary US benchmark — it is an actual tradeable ETF with a long overlapping history.
If an index rather than an ETF is required, `indices cfds\^uslc.txt` is the closest
broad large-cap proxy but starts only in 2013; `^ndq` is Nasdaq-heavy. Avoid `^sdxp`
as an S&P 500 proxy: its daily returns correlate only 0.52 with SPY.

## 8. Recommended universe filters (inference from the measurements)

1. **History:** require ≥ 252 data rows (~1 trading year) for any backtest; ≥ 1 500
   rows (~6 y) for regime/robustness work; ≥ 2 500 (10 y) or ≥ 4 000 (16 y) only if
   the strategy needs long lookbacks (this sharply shrinks the universe).
2. **Price:** require last close ≥ $5 (and ideally ≥ $10) to avoid sub-penny and
   dividend-adjustment artefacts; the sample median last close is $24.63, p25 $10.14.
3. **Liquidity:** require median `close × volume` over the trailing 20 rows ≥ $1M
   (≈ 52.5% of sampled files pass); ≥ $5M (34.5%) for capacity-sensitive strategies,
   ≥ $10M (26.5%) for higher confidence.
4. **Row hygiene:** drop rows with `OPEN/HIGH/LOW/CLOSE ≤ 0`, `HIGH < LOW`, or
   `VOL == 0`; drop whole files with < 100 rows unless deliberately testing new
   listings; de-duplicate `iqei.us.txt` and `iqel.us.txt`.
5. **Benchmark:** align all series on common trading dates with SPY; flag gaps > 30
   calendar days and do not assume adjacent rows are adjacent trading days.

## 9. Warnings

- **Survivorship bias:** all evidence points to a current-listed snapshot; delisted
  names are likely missing. Backtest results will be optimistic. Treat this dataset
  as suitable for research/prototyping, not for production performance claims.
- **Split/dividend adjustment uncertainty:** prices are demonstrably split-adjusted
  and probably dividend-adjusted, but the convention is undocumented. Absolute
  price levels and `close × volume` should be treated as relative, not exact.
- **No point-in-time metadata:** folder placement (`nyse`/`nasdaq`/`nysemkt`) and
  file names carry no listing-date, delisting-date, sector, or share-class metadata;
  do not infer index membership history.
- **Date coverage ends 2026-11-27**, about a week before this profile was run;
  recent bars may be incomplete or revised.
