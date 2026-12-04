"""Volatility-target overlay on the daily trend sleeves."""
from __future__ import annotations

import numpy as np
import pandas as pd

from daily_trend import load_ohlc, align, mom_signal, run, m
from prototype import find_files, US, CRYPTO


def monthly(dates, r):
    df = pd.DataFrame({"d": dates, "r": r})
    df["ym"] = df["d"] // 100
    g = df.groupby("ym")["r"].apply(lambda x: float(np.prod(1 + x) - 1))
    return g.to_numpy()


def scale_series(r, target, lookback=20, cost_bps=15.0):
    n = len(r)
    out = np.zeros(n)
    prev = 1.0
    for t in range(n):
        lo = max(0, t - lookback)
        vol = np.std(r[lo:t], ddof=1) * np.sqrt(252) if t - lo >= 5 else 1.0
        s = min(1.0, target / vol) if vol > 1e-9 else 1.0
        out[t] = s * r[t]
        out[t] -= abs(s - prev) * cost_bps / 1e4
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
    bases = {
        "QQQ": qqq,
        "QQQ90/BTC10": 0.9 * qqq + 0.1 * btc,
        "QQQ85/BTC15": 0.85 * qqq + 0.15 * btc,
        "QQQ80/BTC10/ETH10": 0.8 * qqq + 0.1 * btc + 0.1 * eth,
    }
    print("monthly-measured holdout: CAGR / Sharpe / maxDD")
    for label, base in bases.items():
        for target in (0.0, 0.10, 0.12, 0.15, 0.18):
            r = base if target == 0 else scale_series(base, target)
            out = []
            for wname, (a, b) in {"TRAIN": (20060101, 20151231), "HOLD": (20160101, 20261231)}.items():
                mask = (dates >= a) & (dates <= b)
                mr = monthly(dates[mask], r[mask])
                c, s, d, _ = m(mr, periods=12)
                out.append(f"{wname} {c:6.1%}/{s:.2f}/{d:5.1%}")
            print(f"{label:20s} vt={target:.2f} | " + " || ".join(out))
    mask = (dates >= 20160101) & (dates <= 20261231)
    mr = monthly(dates[mask], spy[mask])
    c, s, d, _ = m(mr, periods=12)
    print(f"{'SPY':20s}          | HOLD {c:6.1%}/{s:.2f}/{d:5.1%}")


if __name__ == "__main__":
    main()
