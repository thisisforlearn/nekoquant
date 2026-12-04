"""Exploratory check of simple US tech trend / market-timing variants."""
from __future__ import annotations

import numpy as np

from prototype import (
    BOND, COMMOD, CRYPTO_ASSETS, EQUITY, REIT, SECTOR, Config, find_files,
    load_series, metrics, simulate, US, CRYPTO,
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
    exe_arr = np.array(exe)

    def ev(universe, cfg, a, b):
        return metrics(simulate(px, cal, sig, exe, cfg, a, b, universe)["returns"])

    tr = (int(np.searchsorted(exe_arr, 20060101)), int(np.searchsorted(exe_arr, 20160101)) - 1)
    ho = (int(np.searchsorted(exe_arr, 20160101)), int(np.searchsorted(exe_arr, 20261201)) - 1)
    fu = (int(np.searchsorted(exe_arr, 20060101)), int(np.searchsorted(exe_arr, 20261201)) - 1)

    cases = [
        ("QQQ trend 12m", ["QQQ"], Config(lookback=12, skip=0, top_k=1, trend=True, abs_mom=True, vol_target=0.0, crypto=False)),
        ("QQQ trend 6m", ["QQQ"], Config(lookback=6, skip=0, top_k=1, trend=True, abs_mom=True, vol_target=0.0, crypto=False)),
        ("QQQ trend vt15", ["QQQ"], Config(lookback=12, skip=0, top_k=1, trend=True, abs_mom=True, vol_target=0.15, crypto=False)),
        ("QQQ/XLK top1", ["QQQ", "XLK"], Config(lookback=6, skip=0, top_k=1, trend=True, abs_mom=True, vol_target=0.0, crypto=False)),
        ("QQQ/XLK/SMH top1", ["QQQ", "XLK", "SMH"], Config(lookback=6, skip=0, top_k=1, trend=True, abs_mom=True, vol_target=0.0, crypto=False)),
        ("QQQ/SPY/TLT/GLD top2", ["QQQ", "SPY", "TLT", "GLD"], Config(lookback=6, skip=0, top_k=2, trend=True, abs_mom=True, vol_target=0.15, crypto=False)),
        ("QQQ/BTC/ETH top2", ["QQQ", "BTC", "ETH"], Config(lookback=6, skip=0, top_k=2, trend=True, abs_mom=True, vol_target=0.15, crypto=True)),
        ("SPY trend 12m", ["SPY"], Config(lookback=12, skip=0, top_k=1, trend=True, abs_mom=True, vol_target=0.0, crypto=False)),
    ]
    for name, uni, cfg in cases:
        uni = [a for a in uni if a in px]
        m_tr, m_ho, m_fu = ev(uni, cfg, *tr), ev(uni, cfg, *ho), ev(uni, cfg, *fu)
        print(f"{name:24s} | TRAIN {m_tr['cagr']:6.1%}/{m_tr['sharpe']:.2f}/{m_tr['maxdd']:5.1%} "
              f"|| HOLD {m_ho['cagr']:6.1%}/{m_ho['sharpe']:.2f}/{m_ho['maxdd']:5.1%} "
              f"|| FULL {m_fu['cagr']:6.1%}/{m_fu['sharpe']:.2f}/{m_fu['maxdd']:5.1%}")

    # benchmark on the same windows
    for label, (a, b) in (("TRAIN", tr), ("HOLD", ho), ("FULL", fu)):
        r = np.array([spy_c[int(np.searchsorted(cal, exe[m + 1]))] /
                      spy_c[int(np.searchsorted(cal, exe[m]))] - 1.0 for m in range(a, b)])
        m = metrics(r)
        print(f"SPY {label:5s}: CAGR {m['cagr']:.1%} Sharpe {m['sharpe']:.3f} maxDD {m['maxdd']:.1%}")


if __name__ == "__main__":
    main()
