//! Shared types. Nothing here performs I/O or strategy logic.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What an instrument is, which decides its trading cost and execution calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetKind {
    Etf,
    Crypto,
    Benchmark,
}

/// A price series aligned to the benchmark trading calendar.
///
/// `open[i]` / `close[i]` are `NaN` before the instrument existed. Alignment uses
/// the last observation at or before each calendar date, so a crypto weekend bar
/// is carried into the next US trading day without inventing a price.
#[derive(Clone, Debug)]
pub struct AlignedAsset {
    pub ticker: String,
    pub kind: AssetKind,
    pub open: Vec<f64>,
    pub close: Vec<f64>,
}

impl AlignedAsset {
    #[inline]
    pub fn open_at(&self, i: usize) -> Option<f64> {
        self.open
            .get(i)
            .copied()
            .filter(|v| v.is_finite() && *v > 0.0)
    }

    #[inline]
    pub fn close_at(&self, i: usize) -> Option<f64> {
        self.close
            .get(i)
            .copied()
            .filter(|v| v.is_finite() && *v > 0.0)
    }

    /// Simple return from the open at `i` to the open at `i + 1`.
    #[inline]
    pub fn open_return(&self, i: usize) -> Option<f64> {
        let a = self.open_at(i)?;
        let b = self.open_at(i + 1)?;
        let r = b / a - 1.0;
        r.is_finite().then_some(r)
    }
}

/// The aligned market panel: one benchmark calendar and a fixed asset universe.
#[derive(Clone, Debug)]
pub struct Panel {
    /// US trading dates (from the benchmark), ascending.
    pub dates: Vec<i32>,
    pub assets: BTreeMap<String, AlignedAsset>,
    pub benchmark: String,
}

impl Panel {
    #[inline]
    pub fn len(&self) -> usize {
        self.dates.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.dates.is_empty()
    }

    #[inline]
    pub fn asset(&self, ticker: &str) -> Option<&AlignedAsset> {
        self.assets.get(ticker)
    }

    /// First index with `date >= target`.
    pub fn index_of_date(&self, date: i32) -> usize {
        self.dates.partition_point(|&d| d < date)
    }

    /// Cost in basis points for one-way turnover in this instrument.
    pub fn cost_bps(&self, ticker: &str, etf_bps: f64, crypto_bps: f64) -> f64 {
        match self.asset(ticker).map(|a| a.kind) {
            Some(AssetKind::Crypto) => crypto_bps,
            _ => etf_bps,
        }
    }
}

/// Performance statistics for one return series.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Metrics {
    pub cagr: f64,
    pub ann_vol: f64,
    pub sharpe: f64,
    pub sortino: f64,
    pub max_drawdown: f64,
    pub calmar: f64,
    pub total_return: f64,
    pub best_period: f64,
    pub worst_period: f64,
    pub periods: usize,
    pub excess_t_stat: f64,
    pub hit_rate: f64,
    pub avg_turnover: f64,
    pub avg_exposure: f64,
}

/// One month of the performance table.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MonthRow {
    pub month: i32,
    pub strategy: f64,
    pub benchmark: f64,
    pub drawdown: f64,
}

/// Point-in-time holdings snapshot. Weights are fractions of total equity.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HoldingsSnapshot {
    pub date: i32,
    pub weights: BTreeMap<String, f64>,
    pub cash: f64,
}

/// Which of the three contract conditions passed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Criterion {
    pub return_pass: bool,
    pub sharpe_pass: bool,
    pub drawdown_pass: bool,
}

impl Criterion {
    pub fn all(&self) -> bool {
        self.return_pass && self.sharpe_pass && self.drawdown_pass
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Verdict {
    pub pass: bool,
    pub monthly: Criterion,
    pub daily: Criterion,
    pub reasons: Vec<String>,
}
