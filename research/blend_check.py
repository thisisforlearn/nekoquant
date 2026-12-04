"""Monthly aggregation of the daily trend result + crypto sleeve exploration."""
from __future__ import annotations

import numpy as np
import pandas as pd

from daily_trend import load_ohlc, align, sma_signal, mom_signal, run, m
from prototype import find_files, US, CRYPTO, price_at


def monthly_from_daily(dates, r):
    df = pd.DataFrame({"d": dates, "r": r})
    df["ym"] = df["d"] // 100
    g = df.groupby("ym")["r"].apply(lambda x: float(np.prod(1 + x) - 1))
    return g.index.to_numpy(), g.to_numpy()


def mm(r):
    return m(np.asarray(r), periods=12)


def main():
    files = find_files(US)
    cfiles = find_files(CRYPTO)
    raw = {a: load_ohlc(files[a]) for a in ["SPY", "QQQ", "SHY", "TLT"]}
    for a in ["BTC", "ETH"]:
        raw[a] = load_ohlc(cfiles[a])
    cal = raw["SPY"][0]
    lo = int(np.searchsorted(cal, 20060101))
    cal = cal[lo:]
    op = {a: align(raw[a][0], raw[a][1], cal) for a in raw}
    cl = {a: align(raw[a][0], raw[a][2], cal) for a in raw}
    dates = cal[1:-1]

    spy = np.zeros(len(cal))
    spy[1:] = op["SPY"][1:] / op["SPY"][:-1] - 1
    spy = spy[1:-1]

    r_qqq, _ = run(op, "QQQ", "SHY", mom_signal(cl["QQQ"], 126), cal)
    r_btc, _ = run(op, "BTC", "SHY", mom_signal(cl["BTC"], 126), cal)
    r_eth, _ = run(op, "ETH", "SHY", mom_signal(cl["ETH"], 126), cal)
    r_sma, _ = run(op, "QQQ", "SHY", sma_signal(cl["QQQ"], 200), cal)

    variants = {
        "SPY": spy,
        "QQQ MOM126": r_qqq,
        "QQQ SMA200": r_sma,
        "QQQ90/BTC10": 0.9 * r_qqq + 0.1 * r_btc,
        "QQQ85/BTC15": 0.85 * r_qqq + 0.15 * r_btc,
        "QQQ90/ETH10": 0.9 * r_qqq + 0.1 * r_eth,
        "QQQ80/BTC10/ETH10": 0.8 * r_qqq + 0.1 * r_btc + 0.1 * r_eth,
    }
    for label, r in variants.items():
        out = []
        for wname, (a, b) in {"TRAIN": (20060101, 20151231), "HOLD": (20160101, 20261231),
                              "FULL": (20060101, 20261231)}.items():
            mask = (dates >= a) & (dates <= b)
            dm = m(r[mask])
            ym, mr = monthly_from_daily(dates[mask], r[mask])
            mom = mm(mr)
            out.append(f"{wname} D:{dm[0]:5.1%}/{dm[1]:.2f}/{dm[2]:5.1%} M:{mom[0]:5.1%}/{mom[1]:.2f}/{mom[2]:5.1%}")
        print(f"{label:20s} | " + " || ".join(out))


if __name__ == "__main__":
    main()
