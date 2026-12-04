"""Exploratory family comparison (NOT confirmatory).

Train selection is 2006-2015. The 2016-2026 column is shown only to understand
why the pre-registered finalist failed; any configuration chosen using that
column would be data snooped and must be labelled exploratory in the report.
"""
from __future__ import annotations

import itertools
import numpy as np

from prototype import (
    BOND, COMMOD, CRYPTO_ASSETS, EQUITY, REIT, SECTOR, Config, find_files,
    load_series, metrics, simulate, US, CRYPTO,
)


UNIVERSES = {
    "sector": SECTOR + ["SPY", "QQQ"],
    "sector_only": SECTOR,
    "us": ["SPY", "QQQ", "IWM"] + SECTOR,
    "global_etf": EQUITY + BOND + COMMOD + REIT + CRYPTO_ASSETS,
    "all": EQUITY + SECTOR + BOND + COMMOD + REIT + CRYPTO_ASSETS,
}


def main() -> None:
    files = find_files(US)
    crypto_files = find_files(CRYPTO)
    px = {}
    for t in EQUITY + SECTOR + BOND + COMMOD + REIT:
        if t in files:
            px[t] = load_series(files[t])
    for t in CRYPTO_ASSETS:
        if t in crypto_files:
            px[t] = load_series(crypto_files[t])

    spy_d, spy_c = px["SPY"]
    cal = spy_d
    sig, exe = [], []
    for i in range(len(cal) - 1):
        if cal[i] // 100 != cal[i + 1] // 100:
            sig.append(int(cal[i]))
            exe.append(int(cal[i + 1]))

    exe_arr = np.array(exe)
    start = int(np.searchsorted(exe_arr, 20060101))
    end = int(np.searchsorted(exe_arr, 20160101)) - 1
    hstart = int(np.searchsorted(exe_arr, 20160101))
    hend = int(np.searchsorted(exe_arr, 20261201)) - 1

    bench = np.array([spy_c[int(np.searchsorted(cal, exe[m + 1]))] /
                      spy_c[int(np.searchsorted(cal, exe[m]))] - 1.0
                      for m in range(start, hend)])
    mb = metrics(bench[:end - start])
    print(f"TRAIN SPY: CAGR {mb['cagr']:.2%} Sharpe {mb['sharpe']:.3f} maxDD {mb['maxdd']:.2%}")

    for uname, uni in UNIVERSES.items():
        rows = []
        for lb, k, vt, crypto, wgt in itertools.product(
                (6, 12), (2, 3, 5), (0.0, 0.15, 0.18), (False, True), ("equal", "invvol")):
            if not crypto and any(a in CRYPTO_ASSETS for a in uni):
                pass  # crypto flag only controls whether crypto is offered; filter below
            cfg = Config(lookback=lb, skip=0, top_k=k, trend=True, abs_mom=True,
                         vol_target=vt, crypto=crypto, weighting=wgt)
            offered = [a for a in uni if crypto or a not in CRYPTO_ASSETS]
            if not offered:
                continue
            tr = metrics(simulate(px, cal, sig, exe, cfg, start, end, offered)["returns"])
            if not tr:
                continue
            ho = metrics(simulate(px, cal, sig, exe, cfg, hstart, hend, offered)["returns"])
            rows.append((cfg, tr, ho))
        rows.sort(key=lambda x: -x[1]["sharpe"])
        print(f"\n=== {uname} ===  (ranked by TRAIN Sharpe; holdout is exploratory)")
        for cfg, tr, ho in rows[:5]:
            print(f" lb={cfg.lookback:2d} K={cfg.top_k} vt={cfg.vol_target:.2f} "
                  f"cr={int(cfg.crypto)} {cfg.weighting:6s} | "
                  f"TRAIN CAGR {tr['cagr']:6.1%} Sh {tr['sharpe']:.3f} DD {tr['maxdd']:5.1%} || "
                  f"HOLD CAGR {ho['cagr']:6.1%} Sh {ho['sharpe']:.3f} DD {ho['maxdd']:5.1%}")
        best = max(rows, key=lambda x: x[1]["cagr"] if x[1]["maxdd"] <= 0.30 else -9)
        cfg, tr, ho = best
        print(f" best-train-CAGR(DD<=30): lb={cfg.lookback} K={cfg.top_k} vt={cfg.vol_target:.2f} "
              f"cr={int(cfg.crypto)} {cfg.weighting} | TRAIN {tr['cagr']:.1%}/{tr['sharpe']:.2f}/{tr['maxdd']:.1%} "
              f"|| HOLD {ho['cagr']:.1%}/{ho['sharpe']:.2f}/{ho['maxdd']:.1%}")


if __name__ == "__main__":
    main()
