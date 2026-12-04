//! NekoTrend: long-only, no-leverage sleeve trend with a volatility ceiling.

use crate::model::Panel;
use serde::{Deserialize, Serialize};

/// One capital sleeve: an instrument and its base (pre-scaling) weight.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sleeve {
    pub ticker: String,
    pub weight: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StrategyParams {
    pub name: String,
    pub sleeves: Vec<Sleeve>,
    /// Time-series momentum lookback in trading days.
    pub lookback: usize,
    /// Annualised portfolio volatility ceiling. `0.0` disables the overlay.
    pub vol_target: f64,
    /// Trailing window used to estimate portfolio volatility.
    pub vol_lookback: usize,
    /// Cash-like instrument used when a sleeve is off or volatility is scaled down.
    pub cash: String,
}

impl StrategyParams {
    /// The post-hoc researched core: 80% QQQ, 10% BTC, 10% ETH, 126-day trend,
    /// 10% annualised volatility ceiling. Weights were chosen after exploratory
    /// analysis and are disclosed as such in the report.
    pub fn nekotrend() -> Self {
        Self {
            name: "NekoTrend 80/10/10".to_string(),
            sleeves: vec![
                Sleeve {
                    ticker: "QQQ".to_string(),
                    weight: 0.80,
                },
                Sleeve {
                    ticker: "BTC".to_string(),
                    weight: 0.10,
                },
                Sleeve {
                    ticker: "ETH".to_string(),
                    weight: 0.10,
                },
            ],
            lookback: 126,
            vol_target: 0.10,
            vol_lookback: 20,
            cash: "SHY".to_string(),
        }
    }

    /// NekoGlobal: a **new**, separate global-tactical book. NekoTrend 80/10/10
    /// is left untouched. Round weights chosen a priori from published
    /// trend/risk-diversification rationale, not tuned on the sealed window.
    ///
    /// 9 equal sleeves (SPY QQQ EFA EEM TLT IEF GLD BTC ETH), 252-day
    /// time-series momentum, 10% annualised volatility ceiling, SHY cash,
    /// no leverage. This is not claimed to pass; it is evaluated honestly.
    pub fn neko_global() -> Self {
        let tickers = [
            "SPY", "QQQ", "EFA", "EEM", "TLT", "IEF", "GLD", "BTC", "ETH",
        ];
        let w = 1.0 / tickers.len() as f64;
        Self {
            name: "NekoGlobal equal-weight trend".to_string(),
            sleeves: tickers
                .iter()
                .map(|t| Sleeve {
                    ticker: t.to_string(),
                    weight: w,
                })
                .collect(),
            lookback: 252,
            vol_target: 0.10,
            vol_lookback: 20,
            cash: "SHY".to_string(),
        }
    }

    /// NekoGlobalCore: the same NekoGlobal idea without crypto, for robustness.
    /// This is a separate book, not a replacement for NekoTrend or NekoGlobal.
    /// Fixed a priori from published rationale; not tuned on any sealed window.
    pub fn neko_global_core() -> Self {
        let tickers = ["SPY", "QQQ", "EFA", "EEM", "TLT", "IEF", "GLD"];
        let w = 1.0 / tickers.len() as f64;
        Self {
            name: "NekoGlobalCore equal-weight trend".to_string(),
            sleeves: tickers
                .iter()
                .map(|t| Sleeve {
                    ticker: t.to_string(),
                    weight: w,
                })
                .collect(),
            lookback: 252,
            vol_target: 0.10,
            vol_lookback: 20,
            cash: "SHY".to_string(),
        }
    }

    /// The diversified pre-registered book that failed the 2016–2026 holdout.
    /// Kept in the engine so the negative result is reproducible.
    pub fn diversified_failed() -> Self {
        Self {
            name: "Diversified trend (pre-registered, failed)".to_string(),
            sleeves: vec![
                Sleeve {
                    ticker: "SPY".to_string(),
                    weight: 0.30,
                },
                Sleeve {
                    ticker: "QQQ".to_string(),
                    weight: 0.15,
                },
                Sleeve {
                    ticker: "EFA".to_string(),
                    weight: 0.10,
                },
                Sleeve {
                    ticker: "EEM".to_string(),
                    weight: 0.05,
                },
                Sleeve {
                    ticker: "TLT".to_string(),
                    weight: 0.15,
                },
                Sleeve {
                    ticker: "IEF".to_string(),
                    weight: 0.05,
                },
                Sleeve {
                    ticker: "GLD".to_string(),
                    weight: 0.10,
                },
                Sleeve {
                    ticker: "BTC".to_string(),
                    weight: 0.05,
                },
                Sleeve {
                    ticker: "ETH".to_string(),
                    weight: 0.05,
                },
            ],
            lookback: 252,
            vol_target: 0.10,
            vol_lookback: 63,
            cash: "SHY".to_string(),
        }
    }

    pub fn universe(&self) -> Vec<String> {
        let mut v: Vec<String> = self.sleeves.iter().map(|s| s.ticker.clone()).collect();
        if !v.iter().any(|t| t == &self.cash) {
            v.push(self.cash.clone());
        }
        v
    }

    /// Base weights must sum to 1; the engine refuses to silently lever.
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.sleeves.is_empty() {
            anyhow::bail!("strategy has no sleeves");
        }
        let sum: f64 = self.sleeves.iter().map(|s| s.weight).sum();
        if self.sleeves.iter().any(|s| !s.weight.is_finite()) {
            anyhow::bail!("sleeve weight must be finite");
        }
        if !sum.is_finite() || (sum - 1.0).abs() > 1e-9 {
            anyhow::bail!("sleeve weights sum to {sum}, expected 1.0");
        }
        if self.sleeves.iter().any(|s| s.weight < 0.0) {
            anyhow::bail!("negative sleeve weight");
        }
        if !self.vol_target.is_finite() || self.vol_target < 0.0 {
            anyhow::bail!("volatility target must be finite and non-negative");
        }
        if self.lookback < 2 {
            anyhow::bail!("lookback must be at least 2 trading days");
        }
        Ok(())
    }

    /// Time-series momentum at the close of index `t`: close[t] > close[t-lookback].
    #[inline]
    pub fn signal_on(&self, panel: &Panel, ticker: &str, t: usize) -> bool {
        if t < self.lookback {
            return false;
        }
        let Some(a) = panel.asset(ticker) else {
            return false;
        };
        match (a.close_at(t), a.close_at(t - self.lookback)) {
            (Some(now), Some(past)) => now > past,
            _ => false,
        }
    }

    /// Ex-ante annualised volatility of the base book at the close of `t`.
    ///
    /// Uses only close-to-close returns ending at `t`; every return uses the
    /// signal that was knowable at the previous close.
    pub fn ex_ante_vol(&self, panel: &Panel, t: usize) -> f64 {
        if self.vol_lookback < 5 || t < self.vol_lookback + 1 {
            return 0.0;
        }
        let start = t - self.vol_lookback + 1;
        let mut series = Vec::with_capacity(self.vol_lookback);
        for j in start..=t {
            let mut r = 0.0;
            for s in &self.sleeves {
                let on = self.signal_on(panel, &s.ticker, j - 1);
                let ticker = if on { &s.ticker } else { &self.cash };
                if let Some(a) = panel.asset(ticker) {
                    if let (Some(now), Some(prev)) = (a.close_at(j), a.close_at(j - 1)) {
                        r += s.weight * (now / prev - 1.0);
                    }
                }
            }
            series.push(r);
        }
        let n = series.len() as f64;
        let mu = series.iter().sum::<f64>() / n;
        let var = series.iter().map(|x| (x - mu) * (x - mu)).sum::<f64>() / (n - 1.0).max(1.0);
        let vol = var.sqrt() * 252.0_f64.sqrt();
        if vol.is_finite() {
            vol
        } else {
            0.0
        }
    }

    pub fn scale(&self, panel: &Panel, t: usize) -> f64 {
        if self.vol_target <= 0.0 {
            return 1.0;
        }
        // Insufficient or degenerate data must not silently disable the risk
        // ceiling. De-risk to cash until a finite, positive estimate exists.
        if self.vol_lookback < 5 || t < self.vol_lookback + 1 {
            return 0.0;
        }
        let vol = self.ex_ante_vol(panel, t);
        if !vol.is_finite() || vol <= 1e-9 {
            0.0
        } else {
            (self.vol_target / vol).clamp(0.0, 1.0)
        }
    }
}

/// Convenience wrapper used by the CLI and paper bridge.
pub struct NekoTrend {
    pub params: StrategyParams,
}

impl NekoTrend {
    pub fn new(params: StrategyParams) -> anyhow::Result<Self> {
        params.validate()?;
        Ok(Self { params })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_must_sum_to_one() {
        let mut p = StrategyParams::nekotrend();
        p.sleeves[0].weight = 0.5;
        assert!(p.validate().is_err());
    }
}
