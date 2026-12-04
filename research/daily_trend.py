"""Exploratory daily trend tests: signal at close t, execute at open t+1."""
from __future__ import annotations

import numpy as np
import pandas as pd

from prototype import find_files, load_series, price_at, US


def load_ohlc(path):
    df = pd.read_csv(path, usecols=["<DATE>", "<OPEN>", "<CLOSE>"], dtype={"<DATE>": "int64"})
    df = df.dropna()
    df = df[(df["<OPEN>"] > 0) & (df["<CLOSE>"] > 0)]
    df = df.drop_duplicates("<DATE>", keep="last").sort_values("<DATE>")
    return df["<DATE>"].to_numpy(), df["<OPEN>"].to_numpy(), df["<CLOSE>"].to_numpy()


def align(d, c, cal):
    return np.array([price_at(d, c, x) for x in cal])


def sma_signal(p, window):
    sig = np.zeros(len(p), dtype=bool)
    for i in range(window - 1, len(p)):
        sig[i] = p[i] > np.mean(p[i - window + 1:i + 1])
    return sig


def mom_signal(p, lookback):
    sig = np.zeros(len(p), dtype=bool)
    sig[lookback:] = p[lookback:] > p[:-lookback]
    return sig


def run(op, risk, defensive, signal, cal, cost_bps=15.0):
    n = len(cal)
    pos = np.zeros(n, dtype=bool)
    pos[1:] = signal[:-1]
    ret = np.zeros(n)
    flips = 0
    for t in range(1, n - 1):
        a = risk if pos[t] else defensive
        ret[t] = op[a][t + 1] / op[a][t] - 1.0
        if pos[t] != pos[t - 1]:
            ret[t] -= cost_bps / 1e4
            flips += 1
    return ret[1:n - 1], flips


def m(r, periods=252):
    r = r[np.isfinite(r)]
    wealth = np.prod(1 + r)
    cagr = wealth ** (periods / len(r)) - 1
    vol = np.std(r, ddof=1) * np.sqrt(periods)
    sh = np.mean(r) * periods / vol
    peak = 1.0
    w = 1.0
    dd = 0.0
    for x in r:
        w *= 1 + x
        peak = max(peak, w)
        dd = max(dd, 1 - w / peak)
    return cagr, sh, dd, vol


def main():
    files = find_files(US)
    assets = ["SPY", "QQQ", "XLK", "SHY", "TLT"]
    raw = {a: load_ohlc(files[a]) for a in assets}
    cal = raw["SPY"][0]
    lo = int(np.searchsorted(cal, 20060101))
    cal = cal[lo:]
    op = {a: align(raw[a][0], raw[a][1], cal) for a in assets}
    cl = {a: align(raw[a][0], raw[a][2], cal) for a in assets}

    spy = np.zeros(len(cal))
    spy[1:] = op["SPY"][1:] / op["SPY"][:-1] - 1
    spy = spy[1:-1]
    dates = cal[1:-1]
    wins = {
        "TRAIN": (20060101, 20151231),
        "HOLD": (20160101, 20261231),
        "FULL": (20060101, 20261231),
    }

    def show(label, r):
        parts = []
        for wname, (a, b) in wins.items():
            mask = (dates >= a) & (dates <= b)
            c, s, d, v = m(r[mask])
            parts.append(f"{wname} {c:6.2%}/{s:.2f}/{d:5.1%}")
        print(f"{label:22s} | " + " || ".join(parts))

    show("SPY", spy)
    for risk in ["QQQ", "SPY", "XLK"]:
        for window in [50, 100, 200]:
            r, f = run(op, risk, "SHY", sma_signal(cl[risk], window), cal)
            show(f"{risk} SMA{window}", r)
        for lb in [126, 252]:
            r, f = run(op, risk, "SHY", mom_signal(cl[risk], lb), cal)
            show(f"{risk} MOM{lb}", r)


if __name__ == "__main__":
    main()
