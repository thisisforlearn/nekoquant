"""Sealed last-24-months check for the post-hoc NekoTrend candidate."""
from __future__ import annotations

import numpy as np
import pandas as pd

from daily_trend import load_ohlc, align, mom_signal, run, m
from prototype import find_files, US, CRYPTO


def monthly(dates, r):
    df = pd.DataFrame({"d": dates, "r": r})
    df["ym"] = df["d"] // 100
    return df.groupby("ym")["r"].apply(lambda x: float(np.prod(1 + x) - 1)).to_numpy()


def scale_series(r, target, lookback=20, cost_bps=15.0):
    n = len(r)
    out = np.zeros(n)
    prev = 1.0
    for t in range(n):
        lo = max(0, t - lookback)
        vol = np.std(r[lo:t], ddof=1) * np.sqrt(252) if t - lo >= 5 else 1.0
        s = min(1.0, target / vol) if vol > 1e-9 else 1.0
        out[t] = s * r[t] - abs(s - prev) * cost_bps / 1e4
        prev = s
    return out


def main():
    files = find_files(US)
    cfiles = find_files(CRYPTO)
    raw = {a: load_ohlc(files[a]) for a in ["SPY", "QQQ", "SHY"]}
    for a in ["BTC", "ETH"]:
        raw[a] = load_ohlc(cfiles[a])
    cal = raw["SPY"][0]
    cal = cal[int(np.searchsorted(cal, 20060101)):]
    op = {a: align(raw[a][0], raw[a][1], cal) for a in raw}
    cl = {a: align(raw[a][0], raw[a][2], cal) for a in raw}
    dates = cal[1:-1]

    spy = np.zeros(len(cal)); spy[1:] = op["SPY"][1:] / op["SPY"][:-1] - 1; spy = spy[1:-1]
    qqq, _ = run(op, "QQQ", "SHY", mom_signal(cl["QQQ"], 126), cal)
    btc, _ = run(op, "BTC", "SHY", mom_signal(cl["BTC"], 126), cal)
    eth, _ = run(op, "ETH", "SHY", mom_signal(cl["ETH"], 126), cal)
    base = 0.8 * qqq + 0.1 * btc + 0.1 * eth
    r = scale_series(base, 0.10)

    windows = {
        "sealed_24m": (20241201, 20261130),
        "holdout_16_26": (20160101, 20261231),
        "train": (20060101, 20151231),
        "full": (20060101, 20261231),
    }
    print("NekoTrend candidate: 80% QQQ / 10% BTC / 10% ETH, 126d momentum, 10% vol target")
    for name, (a, b) in windows.items():
        mask = (dates >= a) & (dates <= b)
        dm = m(r[mask])
        mr = monthly(dates[mask], r[mask])
        mm = m(mr, periods=12)
        bm = m(spy[mask])
        bmr = monthly(dates[mask], spy[mask])
        bmm = m(bmr, periods=12)
        print(f"{name:14s} strategy daily {dm[0]:6.2%}/{dm[1]:.2f}/{dm[2]:5.1%}  "
              f"monthly {mm[0]:6.2%}/{mm[1]:.2f}/{mm[2]:5.1%}  || "
              f"SPY monthly {bmm[0]:6.2%}/{bmm[1]:.2f}/{bmm[2]:5.1%}")
    print("\nyear    strategy    SPY")
    for y in range(2006, 2027):
        mask = (dates >= y * 10000) & (dates <= y * 10000 + 1231)
        if not mask.any():
            continue
        sr = np.prod(1 + r[mask]) - 1
        br = np.prod(1 + spy[mask]) - 1
        print(f"{y}  {sr:9.2%}  {br:7.2%}")


if __name__ == "__main__":
    main()
