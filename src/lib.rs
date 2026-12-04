//! NekoQuant — long-only multi-asset trend research and paper trading.
//!
//! The crate is deliberately split so that the same signal/execution code is
//! used by the backtester, the walk-forward validator, the daily signal
//! generator and the Alpaca paper-trading bridge.

pub mod backtest;
pub mod dashboard;
pub mod data;
pub mod dates;
pub mod metrics;
pub mod model;
pub mod paper;
pub mod report;
pub mod stats;
pub mod strategy;
pub mod walkforward;

pub use backtest::{run_backtest, BacktestConfig, BacktestResult};
pub use data::load_panel;
pub use model::Panel;
pub use strategy::{NekoTrend, Sleeve, StrategyParams};
