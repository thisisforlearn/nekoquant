# Research basis and decision log

**Status:** research notes. Every citation below is to a paper, book or official document
that I read or fetched; nothing is a guarantee of future returns. The last section is the
most important one.

Research performed 2026-12-04. This document supersedes the earlier QuantPurr ledger,
which covered a cross-sectional 12–1 momentum + low-volatility equity strategy. The code
and the exploratory scripts in `research/` are the authoritative record of what was
actually tested.

---

## 1. What was tested, and why

The objective was intentionally harsh: beat SPY on **CAGR, Sharpe and maximum drawdown at
the same time**, long-only, no leverage, with a 40% drawdown ceiling.

Three families were explored on training data before any single holdout evaluation:

1. **Cross-sectional momentum + low volatility** (the QuantPurr family). It selected
   US stocks and ETFs. It failed: low-volatility rankings kept selecting cash-like bond
   ETFs, and the honest holdout did not beat SPY on all three metrics.
2. **Diversified multi-asset trend** across global equity, bonds, gold and crypto. A
   fixed 9-sleeve book was pre-registered and evaluated once on 2016–2026. It failed on
   CAGR (10.91% vs 14.31%) despite lower drawdown.
3. **Concentrated trend with a crypto sleeve.** Daily 126-day momentum on QQQ, plus small
   BTC/ETH sleeves and a volatility ceiling. This was the only family that cleared all
   three bars on 2016–2026 — but only *after* that window had been examined, so the result
   is post-hoc.

The selected book is a compromise between the second and third families: 80% QQQ, 10%
BTC, 10% ETH, 126-day trend, 10% volatility ceiling, SHY defensive leg. The weights are
round numbers, not optimised decimals, to limit overfitting. The exploratory scripts and
their outputs are retained in `research/`.

---

## 2. Time-series momentum and trend following

The core signal is the sign of a 6–12 month own-price return. This is time-series
momentum, distinct from cross-sectional momentum.

- **Moskowitz, Ooi & Pedersen (2012), “Time Series Momentum”, Journal of Financial
  Economics 104(2), 228–250.** Documents time-series momentum across 58 liquid futures
  and finds that past 12-month excess returns predict future returns; also documents
  volatility scaling. This is the primary academic basis for the signal.
- **Hurst, Ooi & Pedersen (2017), “A Century of Evidence on Trend-Following Investing”,
  Journal of Portfolio Management 44(1).** Extends trend evidence back to 1880 across
  equities, bonds, currencies and commodities. Supports the economic persistence of trend,
  while noting that returns are not stable year to year.
- **Baltas & Kosowski (2013), “Momentum Strategies in Futures Markets and Trend-following
  Funds”.** Studies the relationship between academic momentum strategies and managed
  futures; useful for cost and implementation realism.
- **Faber (2007), “A Quantitative Approach to Tactical Asset Allocation”, Journal of
  Wealth Management 10(1).** A simple 10-month moving-average rule across asset classes.
  The 126/200-day filters used here are in the same family. Faber’s work is practitioner
  evidence, not a controlled academic test.
- **Antonacci (2014), Dual Momentum Investing.** Popularised absolute + relative momentum
  with a cash fallback. The absolute-momentum idea (hold only when the asset’s own trend is
  positive) is implemented here; relative ranking is not.

**What the literature does not say:** none of these papers validates a 3-asset,
80/10/10, long-only ETF/crypto book with retail costs. They support the *ingredients*
(trend, volatility scaling, diversification), not this specific recipe. That distinction
is why the walk-forward and sealed results matter more than the headline.

---

## 3. Volatility targeting and risk management

- **Moreira & Muir (2017), “Volatility-Managed Portfolios”, Journal of Finance 72(4).**
  Scaling exposure inversely with recent volatility improves risk-adjusted returns in
  several equity factors. This motivates the 10% ceiling.
- **Harvey et al. (2018), “The Impact of Volatility Targeting”, Journal of Portfolio
  Management 45(1).** Finds volatility targeting reduces tail risk and drawdowns, with
  modest effects on return; results depend on the asset and sample. It is a risk tool, not
  a return engine.
- **Barroso & Santa-Clara (2015), “Momentum Has Its Moments”, Journal of Financial
  Economics 116(1).** Volatility-scaled momentum has a much better Sharpe than raw
  momentum, largely by cutting crash risk. The drawdown reduction in NekoQuant is
  consistent with this mechanism.

**Design choice:** the target is applied daily to the *nominal* book, capped at 1.0. This
prevents the overlay from becoming hidden leverage. A monthly-only overlay was tested and
produced higher realised volatility and a worse drawdown, so daily scaling is used.

---

## 4. Crypto

Crypto is included because the user asked for it and because its trend behaviour is
economically different from equities. The literature is younger and less stable.

- **Liu, Tsyvinski & Wu (2022), “Common Risk Factors in Cryptocurrency”, Journal of
  Finance 77(2).** Documents momentum and market/size factors in crypto. Crypto momentum
  exists, but samples are short and dominated by a few assets.
- **Makarov & Schoar (2020), “Trading and Arbitrage in Cryptocurrency Markets”, Journal of
  Financial Economics 135(2).** Documents large cross-exchange arbitrage spreads and
  market segmentation. This is a warning: a single price series understates execution and
  custody risk.
- **Bianchi, Guidolin & Pedio (2022), “The Dynamics of Returns Predictability in
  Cryptocurrency Markets”, Journal of Financial Markets.** Finds time-varying
  predictability; trend signals are not stable across regimes.

**Design choice:** BTC and ETH are capped at 10% each and can be switched off entirely by
their trend filter. The volatility ceiling scales the whole book, so a crypto crash
de-risks equities too. This is deliberate: the crypto sleeve is a diversifier with a hard
risk budget, not a return maximiser. The 30 bps one-way cost assumption is optimistic for
retail crypto in stress.

---

## 5. Statistical inference and multiple testing

- **Bailey & López de Prado (2014), “The Deflated Sharpe Ratio: Correcting for Selection
  Bias, Backtest Overfitting, and Non-Normality”, Journal of Portfolio Management 40(5).**
  The DSR implementation follows this paper, including the expected maximum of `N` trials
  and the skew/kurtosis adjustment.
- **Politis & Romano (1994), “The Stationary Bootstrap”, Journal of the American
  Statistical Association 89(428).** The bootstrap uses geometric blocks to preserve
  serial dependence.
- **Newey & West (1987), “A Simple, Positive Semi-Definite, Heteroskedasticity and
  Autocorrelation Consistent Covariance Matrix”, Econometrica 55(3).** HAC t-statistics.
- **Lo (2002), “The Statistics of Sharpe Ratios”, Financial Analysts Journal 58(4).**
  Explains why Sharpe ratios estimated from monthly data have wide standard errors and why
  annualisation assumptions matter.
- **White (2000), “A Reality Check for Data Snooping”, Econometrica 68(5).** The broader
  reason a best-of-many backtest needs a selection-bias correction.

**Disclosure:** 192 configurations were explored for the headline family; 330 fold-trials
were evaluated in the walk-forward. The DSR is reported for both. It is a diagnostic, not
a certificate.

---

## 6. Data quality, costs and survivorship

- **Elton, Gruber & Blake (1996), “Survivorship Bias and Mutual Fund Performance”, Review
  of Financial Studies 9(4).** The classic demonstration that dead funds disappear from
  databases and bias upward measured performance.
- **Stooq** (<https://stooq.com/db/h/>): the archive used here. Files are vendor-adjusted;
  the adjustment convention is not documented in the archive, so it cannot be independently
  verified.
- **Alpaca paper trading docs** (<https://docs.alpaca.markets/docs/paper-trading>): the
  paper endpoint, order semantics and market-data conventions used by the bridge.

**Known biases:** only currently-listed instruments exist in the archive; delisted ETFs
and dead crypto tokens are missing. Crypto history starts in 2010 for BTC and 2015 for
ETH, which is short and survivorship-prone. Costs are assumptions, not measured fills.

---

## 7. Why the result is reported as FAIL

The contract is: higher CAGR **and** higher Sharpe **and** smaller max drawdown than SPY,
on untouched out-of-sample data.

| Window | CAGR | Sharpe | maxDD | All three? |
|---|---:|---:|---:|---|
| Post-hoc 2016–2026 | 16.53% vs 14.31% | 1.319 vs 0.940 | 21.11% vs 23.31% | yes, but post-hoc |
| Walk-forward 2016–2026 | 23.15% vs 14.29% | 1.127 vs 0.941 | 30.22% vs 23.31% | no (drawdown) |
| Sealed 24m, fixed | 10.49% vs 10.98% | 1.055 vs 0.923 | 4.80% vs 6.96% | no (return) |
| Sealed 24m, re-selected | 7.15% vs 10.98% | 0.543 vs 0.923 | 9.68% vs 6.96% | no |

The post-hoc pass is real arithmetic but weak evidence: the weights were chosen after the
window was seen. The two untouched windows each miss one condition. A near-tie on the
sealed return (10.49% vs 10.98%) is not a pass. The 40% drawdown ceiling is satisfied
everywhere.

That is the honest bottom line. The best evidence is preserved, not rounded up.

---

## 8. Source list

S1. Moskowitz, T., Ooi, Y., Pedersen, L.H. (2012). Time Series Momentum. *JFE* 104(2).
S2. Hurst, B., Ooi, Y., Pedersen, L.H. (2017). A Century of Evidence on Trend-Following Investing. *JPM* 44(1).
S3. Baltas, N., Kosowski, R. (2013). Momentum Strategies in Futures Markets and Trend-following Funds.
S4. Faber, M. (2007). A Quantitative Approach to Tactical Asset Allocation. *Journal of Wealth Management* 10(1).
S5. Antonacci, G. (2014). *Dual Momentum Investing*. McGraw-Hill.
S6. Moreira, A., Muir, T. (2017). Volatility-Managed Portfolios. *Journal of Finance* 72(4).
S7. Harvey, C. et al. (2018). The Impact of Volatility Targeting. *JPM* 45(1).
S8. Barroso, P., Santa-Clara, P. (2015). Momentum Has Its Moments. *JFE* 116(1).
S9. Liu, Y., Tsyvinski, A., Wu, X. (2022). Common Risk Factors in Cryptocurrency. *Journal of Finance* 77(2).
S10. Makarov, I., Schoar, A. (2020). Trading and Arbitrage in Cryptocurrency Markets. *JFE* 135(2).
S11. Bianchi, D., Guidolin, M., Pedio, M. (2022). The Dynamics of Returns Predictability in Cryptocurrency Markets. *Journal of Financial Markets*.
S12. Bailey, D., López de Prado, M. (2014). The Deflated Sharpe Ratio. *JPM* 40(5).
S13. Politis, D., Romano, J. (1994). The Stationary Bootstrap. *JASA* 89(428).
S14. Newey, W., West, K. (1987). A Simple, Positive Semi-Definite, HAC Covariance Matrix. *Econometrica* 55(3).
S15. Lo, A. (2002). The Statistics of Sharpe Ratios. *Financial Analysts Journal* 58(4).
S16. White, H. (2000). A Reality Check for Data Snooping. *Econometrica* 68(5).
S17. Elton, E., Gruber, M., Blake, C. (1996). Survivorship Bias and Mutual Fund Performance. *RFS* 9(4).
S18. Stooq database. <https://stooq.com/db/h/>
S19. Alpaca paper trading documentation. <https://docs.alpaca.markets/docs/paper-trading>

Where a paper is cited without a DOI, the journal, volume and year identify it. Exact page
ranges are omitted when they were not verified.

---

## 9. Limits of this document

This is not a systematic review. Sources were read to support design choices, not to
prove the strategy. Publication bias, data snooping and the short crypto sample all push
measured performance upward. The Rust report is the authoritative quantitative record; this
document explains why those choices were made, and where they could be wrong.
