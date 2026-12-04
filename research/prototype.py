"""NekoQuant research prototype: long-only multi-asset trend/dual-momentum.

TRAIN-ONLY exploratory script. It deliberately does not evaluate the 2016-2026
holdout; the Rust engine performs that single evaluation under the pre-registered
protocol. Data is read from the read-only archive.
"""
from __future__ import annotations

import math
import os
import sys
from dataclasses import dataclass

import numpy as np
import pandas as pd

ARCHIVE = os.environ.get("NEKOQUANT_ARCHIVE")
if not ARCHIVE:
    sys.exit("set NEKOQUANT_ARCHIVE to the Stooq archive root before running research scripts")
US = os.path.join(ARCHIVE, "US -TXT-FORMATE", "data", "daily", "us")
CRYPTO = os.path.join(ARCHIVE, "WORLD-TXT-FORMATE", "data", "daily", "world", "cryptocurrencies")

EQUITY = ["SPY", "QQQ", "IWM", "EFA", "EEM", "EWJ", "EWU", "EWZ", "EWT", "FXI",
          "EWA", "EWC", "EWG", "EWH", "EWI", "EWL", "EWM", "EWN", "EWO", "EWP",
          "EWQ", "EWS", "EWY", "EZA", "INDA", "MCHI", "TUR"]
SECTOR = ["XLE", "XLK", "XLF", "XLP", "XLU", "XLV", "XLI", "XLY", "XLB"]
BOND = ["TLT", "IEF", "SHY", "AGG", "TIP"]
COMMOD = ["GLD", "SLV", "DBC", "USO"]
REIT = ["VNQ"]
CRYPTO_ASSETS = ["BTC", "ETH"]


def find_files(root: str) -> dict[str, str]:
    out = {}
    for dirpath, _, files in os.walk(root):
        for f in files:
            if not f.endswith(".txt"):
                continue
            t = f.split(".")[0].upper()
            # first match wins; US archives are split by exchange but unique tickers
            out.setdefault(t, os.path.join(dirpath, f))
    return out


def load_series(path: str) -> tuple[np.ndarray, np.ndarray]:
    df = pd.read_csv(path, usecols=["<DATE>", "<CLOSE>"], dtype={"<DATE>": "int64", "<CLOSE>": "float64"})
    df = df.dropna()
    df = df[df["<CLOSE>"] > 0]
    df = df.drop_duplicates("<DATE>", keep="last").sort_values("<DATE>")
    return df["<DATE>"].to_numpy(), df["<CLOSE>"].to_numpy()


def price_at(dates: np.ndarray, closes: np.ndarray, target: int) -> float:
    i = int(np.searchsorted(dates, target, side="right")) - 1
    if i < 0:
        return float("nan")
    return float(closes[i])


def daily_returns_on(dates: np.ndarray, closes: np.ndarray, cal: np.ndarray) -> np.ndarray:
    """Close-to-close returns evaluated on the US trading calendar (nan if absent)."""
    p = np.array([price_at(dates, closes, d) for d in cal], dtype=float)
    r = np.empty_like(p)
    r[0] = np.nan
    with np.errstate(invalid="ignore", divide="ignore"):
        r[1:] = p[1:] / p[:-1] - 1.0
    return r


@dataclass(frozen=True)
class Config:
    lookback: int = 12          # months of formation return
    skip: int = 0               # 0 = total 12m, 1 = 12-1
    top_k: int = 5
    trend: bool = True          # close > SMA200
    abs_mom: bool = True        # formation return > 0
    vol_target: float = 0.15    # annualised; 0 disables
    crypto: bool = True
    weighting: str = "equal"    # equal | invvol


def simulate(px: dict[str, tuple[np.ndarray, np.ndarray]], cal: np.ndarray,
             signal_dates: list[int], exec_dates: list[int], cfg: Config,
             start: int, end: int, universe: list[str] | None = None) -> dict:
    if universe is None:
        universe = EQUITY + SECTOR + BOND + COMMOD + REIT + (CRYPTO_ASSETS if cfg.crypto else [])
    universe = [a for a in universe if a in px]
    priced = list(dict.fromkeys(universe + (["SHY"] if "SHY" in px else [])))

    # monthly execution prices and daily returns for every priced asset
    exec_px = {a: np.array([price_at(*px[a], d) for d in exec_dates]) for a in priced}
    daily_ret = {a: daily_returns_on(*px[a], cal) for a in priced}
    cal_index = {int(d): i for i, d in enumerate(cal)}

    n = len(exec_dates)
    w_prev = {a: 0.0 for a in priced}
    out_dates, out_ret, out_bw = [], [], []
    holdings_log = []

    for m in range(max(start, 13), min(end, n - 1)):
        sig = signal_dates[m]
        feats = {}
        for a in universe:
            d, c = px[a]
            p0 = price_at(d, c, sig)
            d_lb = signal_dates[m - cfg.lookback] if m - cfg.lookback >= 0 else None
            p1 = price_at(d, c, signal_dates[m - cfg.skip]) if cfg.skip else p0
            plb = price_at(d, c, d_lb) if d_lb is not None else float("nan")
            if not (np.isfinite(p0) and np.isfinite(plb) and p1 > 0 and plb > 0):
                continue
            mom = p0 / plb - 1.0 if cfg.skip == 0 else p1 / plb - 1.0
            # 63-day vol ending at the signal date
            i = int(np.searchsorted(d, sig, side="right")) - 1
            if i < 64:
                continue
            rr = np.diff(np.log(c[i - 63:i + 1]))
            vol = float(np.std(rr, ddof=1) * math.sqrt(252.0))
            if not np.isfinite(vol) or vol <= 1e-8:
                continue
            sma = float(np.mean(c[max(0, i - 199):i + 1]))
            above = c[i] > sma
            feats[a] = (mom, vol, above)

        cand = []
        for a, (mom, vol, above) in feats.items():
            if cfg.trend and not above:
                continue
            if cfg.abs_mom and mom <= 0:
                continue
            cand.append((a, mom, vol))
        cand.sort(key=lambda x: (-x[1], x[0]))
        sel = cand[:cfg.top_k]

        weights = {}
        if sel:
            if cfg.weighting == "equal":
                raw = {a: 1.0 / len(sel) for a, _, _ in sel}
            else:
                inv = {a: 1.0 / v for a, _, v in sel}
                s = sum(inv.values())
                raw = {a: inv[a] / s for a in inv}
        else:
            raw = {}
        # fill the remainder with SHY (cash-like), if available
        invested = sum(raw.values())
        if invested < 1.0 and "SHY" in px:
            raw["SHY"] = raw.get("SHY", 0.0) + (1.0 - invested)

        # ex-ante 63d covariance of the raw book, using US-calendar daily returns
        idx = cal_index.get(sig)
        scale = 1.0
        if cfg.vol_target > 0 and raw and idx is not None and idx >= 63:
            names = list(raw)
            R = np.column_stack([daily_ret[a][idx - 62:idx + 1] for a in names])
            R = np.nan_to_num(R, nan=0.0)
            if R.shape[0] >= 20:
                wv = np.array([raw[a] for a in names])
                if len(names) == 1:
                    var = float(np.var(R[:, 0], ddof=1)) * 252.0
                else:
                    cov = np.cov(R, rowvar=False, ddof=1)
                    var = float(wv @ cov @ wv) * 252.0
                if np.isfinite(var) and var > 1e-12:
                    scale = min(1.0, cfg.vol_target / math.sqrt(var))
        final = {a: w * scale for a, w in raw.items()}
        cash = 1.0 - sum(final.values())

        # one-way cost: sum |dw| * c, with crypto charged more
        turnover_cost = 0.0
        names = set(final) | set(w_prev)
        for a in names:
            dw = abs(final.get(a, 0.0) - w_prev.get(a, 0.0))
            c = 0.0030 if a in CRYPTO_ASSETS else 0.0015
            turnover_cost += dw * c

        ret = 0.0
        for a, w in final.items():
            p0, p1 = exec_px[a][m], exec_px[a][m + 1]
            if np.isfinite(p0) and np.isfinite(p1) and p0 > 0:
                ret += w * (p1 / p0 - 1.0)
        if cash > 0 and "SHY" in px:
            p0, p1 = exec_px["SHY"][m], exec_px["SHY"][m + 1]
            ret += cash * (p1 / p0 - 1.0)
        ret -= turnover_cost

        out_dates.append(exec_dates[m])
        out_ret.append(ret)
        out_bw.append(turnover_cost)
        holdings_log.append(sorted(final.items(), key=lambda kv: -kv[1]))
        w_prev = final

    return {"dates": out_dates, "returns": np.array(out_ret), "cost": np.array(out_bw),
            "holdings": holdings_log}


def metrics(r: np.ndarray) -> dict:
    if len(r) == 0:
        return {}
    wealth = np.prod(1.0 + r)
    cagr = wealth ** (12.0 / len(r)) - 1.0
    vol = np.std(r, ddof=1) * math.sqrt(12.0)
    sharpe = (np.mean(r) * 12.0) / vol if vol > 0 else 0.0
    downside = np.sqrt(np.mean(np.minimum(r, 0.0) ** 2)) * math.sqrt(12.0)
    sortino = (np.mean(r) * 12.0) / downside if downside > 0 else 0.0
    w = np.cumprod(1.0 + r)
    peak = np.maximum.accumulate(np.concatenate([[1.0], w]))[1:]
    dd = float(np.max(1.0 - w / peak))
    calmar = cagr / dd if dd > 0 else 0.0
    return {"cagr": cagr, "vol": vol, "sharpe": sharpe, "sortino": sortino,
            "maxdd": dd, "calmar": calmar, "months": len(r), "wealth": wealth}


def main() -> None:
    files = find_files(US)
    crypto_files = find_files(CRYPTO)
    px = {}
    for t in EQUITY + SECTOR + BOND + COMMOD + REIT:
        if t in files:
            px[t] = load_series(files[t])
    for t in CRYPTO_ASSETS:
        f = crypto_files.get(t)
        if f:
            px[t] = load_series(f)

    spy_d, spy_c = px["SPY"]
    cal = spy_d
    # month-end signal dates (last SPY trading day of each month) and next-day exec
    sig, exe = [], []
    for i in range(len(cal) - 1):
        if cal[i] // 100 != cal[i + 1] // 100:
            sig.append(int(cal[i]))
            exe.append(int(cal[i + 1]))

    # sanity: SPY CAGR over the prior holdout window
    i0 = int(np.searchsorted(cal, 20160101))
    i1 = int(np.searchsorted(cal, 20261201)) - 1
    d0 = pd.to_datetime(str(int(cal[i0])), format="%Y%m%d")
    d1 = pd.to_datetime(str(int(cal[i1])), format="%Y%m%d")
    yrs = (d1 - d0).days / 365.25
    spy_cagr = (spy_c[i1] / spy_c[i0]) ** (1 / yrs) - 1
    print(f"SPY {cal[i0]} -> {cal[i1]}: CAGR {spy_cagr:.2%} over {yrs:.2f}y (sanity, not a holdout evaluation)")

    bench = {}
    for m in range(len(exe) - 1):
        bench[exe[m]] = spy_c[cal_index(cal, exe[m + 1])] / spy_c[cal_index(cal, exe[m])] - 1.0

    # TRAIN ONLY: 2006-01 .. 2015-12
    start = int(np.searchsorted(np.array(exe), 20060101))
    end = int(np.searchsorted(np.array(exe), 20160101)) - 1
    b = np.array([bench[exe[m]] for m in range(start, end)])
    mb = metrics(b)
    print(f"TRAIN benchmark SPY: CAGR {mb['cagr']:.2%} vol {mb['vol']:.2%} Sharpe {mb['sharpe']:.3f} maxDD {mb['maxdd']:.2%}")

    rows = []
    for lookback in (6, 12):
        for skip in (0, 1):
            for k in (3, 5, 8):
                for vt in (0.0, 0.12, 0.15, 0.18):
                    for crypto in (False, True):
                        for wgt in ("equal", "invvol"):
                            cfg = Config(lookback=lookback, skip=skip, top_k=k,
                                         trend=True, abs_mom=True, vol_target=vt,
                                         crypto=crypto, weighting=wgt)
                            res = simulate(px, cal, sig, exe, cfg, start, end)
                            m = metrics(res["returns"])
                            if not m:
                                continue
                            rows.append((cfg, m))
    rows.sort(key=lambda x: -x[1]["sharpe"])
    print("\nTop 15 train configurations by Sharpe:")
    for cfg, m in rows[:15]:
        print(f"  lb={cfg.lookback:2d} skip={cfg.skip} K={cfg.top_k} vt={cfg.vol_target:.2f} "
              f"crypto={int(cfg.crypto)} w={cfg.weighting:6s} | "
              f"CAGR {m['cagr']:.2%} vol {m['vol']:.2%} Sharpe {m['sharpe']:.3f} "
              f"maxDD {m['maxdd']:.2%} Calmar {m['calmar']:.3f}")

    # how often the best-looking family differs; print return-first with risk filters
    safe = [x for x in rows if x[1]["maxdd"] <= 0.30 and x[1]["sharpe"] > mb["sharpe"]]
    safe.sort(key=lambda x: -x[1]["cagr"])
    print("\nTop 10 train configs by CAGR with maxDD<=30% and Sharpe>SPY:")
    for cfg, m in safe[:10]:
        print(f"  lb={cfg.lookback:2d} skip={cfg.skip} K={cfg.top_k} vt={cfg.vol_target:.2f} "
              f"crypto={int(cfg.crypto)} w={cfg.weighting:6s} | "
              f"CAGR {m['cagr']:.2%} vol {m['vol']:.2%} Sharpe {m['sharpe']:.3f} "
              f"maxDD {m['maxdd']:.2%} Calmar {m['calmar']:.3f}")


def cal_index(cal: np.ndarray, d: int) -> int:
    return int(np.searchsorted(cal, d))


if __name__ == "__main__":
    main()
