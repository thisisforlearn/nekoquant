"""Single-shot holdout evaluation of the pre-registered NekoQuant finalist.

This is the only holdout evaluation performed for this strategy family. The
configuration was fixed from the train window (2006-2015) before this script ran.
"""
from __future__ import annotations

import math
import numpy as np
import pandas as pd

from prototype import (
    BOND, COMMOD, CRYPTO_ASSETS, EQUITY, REIT, SECTOR, Config, find_files,
    load_series, metrics, price_at, simulate, US, CRYPTO,
)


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

    start = int(np.searchsorted(np.array(exe), 20160101))
    end = int(np.searchsorted(np.array(exe), 20261201)) - 1
    print(f"holdout months: {exe[start]} .. {exe[end]} ({end - start} periods)")

    # benchmark: SPY from first execution date of 2016 to the last execution date
    b = np.array([spy_c[int(np.searchsorted(cal, exe[m + 1]))] / spy_c[int(np.searchsorted(cal, exe[m]))] - 1.0
                  for m in range(start, end)])
    mb = metrics(b)

    cfg = Config(lookback=6, skip=0, top_k=5, trend=True, abs_mom=True,
                 vol_target=0.15, crypto=True, weighting="invvol")
    res = simulate(px, cal, sig, exe, cfg, start, end)
    ms = metrics(res["returns"])

    print("\n=== PRE-REGISTERED FINALIST vs SPY, HOLDOUT 2016-2026 ===")
    for name, m in (("strategy", ms), ("SPY", mb)):
        print(f"{name:9s} CAGR {m['cagr']:7.2%}  vol {m['vol']:6.2%}  Sharpe {m['sharpe']:6.3f}  "
              f"Sortino {m['sortino']:6.3f}  maxDD {m['maxdd']:6.2%}  Calmar {m['calmar']:6.3f}")

    print("\nlast holdings:")
    for w in res["holdings"][-3:]:
        print("  " + ", ".join(f"{a}:{x:.1%}" for a, x in w if x > 0.005))

    # yearly returns
    years = {}
    for d, r in zip(res["dates"], res["returns"]):
        years.setdefault(d // 10000, []).append(r)
    print("\nyear   strategy    SPY")
    for y in sorted(years):
        sr = np.prod(1 + np.array(years[y])) - 1
        mask = [i for i, m in enumerate(range(start, end)) if exe[m] // 10000 == y]
        br = np.prod(1 + b[mask]) - 1 if mask else float("nan")
        print(f"{y}  {sr:8.2%}  {br:7.2%}")


if __name__ == "__main__":
    main()
