//! Streaming Stooq-format loader and point-in-time alignment.
//!
//! The archive is ~3 GB of small CSV files. We only parse the fixed universe
//! declared by the caller; no file is copied and nothing is written to the
//! archive. Alignment is strictly "last observation at or before date", so a
//! signal at date `t` can never see a bar dated after `t`.

use crate::model::{AlignedAsset, AssetKind, Panel};
use anyhow::{anyhow, Context, Result};
use indicatif::{ParallelProgressIterator, ProgressBar, ProgressStyle};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const US_SUBDIR: &str = "US -TXT-FORMATE/data/daily/us";
pub const CRYPTO_SUBDIR: &str = "WORLD-TXT-FORMATE/data/daily/world/cryptocurrencies";

/// One raw bar. Only the fields used by the engine are retained.
#[derive(Clone, Copy, Debug)]
pub struct RawBar {
    pub date: i32,
    pub open: f64,
    pub close: f64,
}

/// A raw series before calendar alignment.
#[derive(Clone, Debug)]
pub struct Series {
    pub ticker: String,
    pub kind: AssetKind,
    pub bars: Vec<RawBar>,
}

impl Series {
    #[inline]
    pub fn last_le(&self, date: i32) -> Option<&RawBar> {
        if self.bars.is_empty() || self.bars[0].date > date {
            return None;
        }
        let i = self.bars.partition_point(|b| b.date <= date) - 1;
        Some(&self.bars[i])
    }
}

fn parse_field(bytes: &[u8]) -> &[u8] {
    let mut s = bytes;
    while let Some((&b, rest)) = s.split_first() {
        if b == b'\r' || b == b' ' || b == b'\t' {
            s = rest;
        } else {
            break;
        }
    }
    while let Some((&b, rest)) = s.split_last() {
        if b == b'\r' || b == b' ' || b == b'\t' || b == b'\n' {
            s = rest;
        } else {
            break;
        }
    }
    s
}

fn parse_f64(bytes: &[u8]) -> Option<f64> {
    std::str::from_utf8(parse_field(bytes)).ok()?.parse().ok()
}

fn parse_i32(bytes: &[u8]) -> Option<i32> {
    std::str::from_utf8(parse_field(bytes)).ok()?.parse().ok()
}

/// Parse one Stooq CSV file. Invalid rows are skipped rather than failing the run.
pub fn parse_series(path: &Path, ticker: &str, kind: AssetKind) -> Result<Series> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let mut bars = Vec::with_capacity(bytes.len() / 60);
    let mut lines = bytes.split(|&b| b == b'\n');
    lines.next(); // header
    for line in lines {
        if line.len() < 24 {
            continue;
        }
        let mut it = line.split(|&b| b == b',');
        let _ticker = it.next();
        let _per = it.next();
        let Some(date) = it.next().and_then(parse_i32) else {
            continue;
        };
        let _time = it.next();
        let Some(open) = it.next().and_then(parse_f64) else {
            continue;
        };
        let _high = it.next();
        let _low = it.next();
        let Some(close) = it.next().and_then(parse_f64) else {
            continue;
        };
        if !(open > 0.0 && close > 0.0 && open.is_finite() && close.is_finite()) {
            continue;
        }
        bars.push(RawBar { date, open, close });
    }
    bars.sort_unstable_by_key(|b| b.date);
    bars.dedup_by_key(|b| b.date);
    if bars.is_empty() {
        return Err(anyhow!("no valid bars in {}", path.display()));
    }
    Ok(Series {
        ticker: ticker.to_string(),
        kind,
        bars,
    })
}

fn walk_txt(root: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(root).with_context(|| format!("read_dir {}", root.display()))? {
        let entry = entry?;
        let path = entry.path();
        // One `file_type` call per entry. Skip symlinks: a self-referential
        // link would recurse forever and could redirect outside the archive.
        let file_type = entry
            .file_type()
            .with_context(|| format!("file_type {}", path.display()))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            walk_txt(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("txt") {
            out.push(path);
        }
    }
    Ok(())
}

fn index_files(root: &Path) -> Result<HashMap<String, PathBuf>> {
    let mut files = Vec::new();
    walk_txt(root, &mut files)?;
    let mut map = HashMap::with_capacity(files.len());
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let ticker = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
        map.entry(ticker).or_insert(path);
    }
    Ok(map)
}

/// Tickers that must come from the cryptocurrency archive even when a US-listed
/// instrument happens to share the symbol. This archive really does contain a
/// US "BTC", which is why the allowlist is explicit rather than fuzzy.
pub const CRYPTO_TICKERS: &[&str] = &[
    "BTC", "ETH", "SOL", "ADA", "DOGE", "XRP", "AVAX", "LINK", "DOT", "LTC", "BCH", "MATIC", "UNI",
    "ATOM", "XLM", "TRX", "SHIB", "PEPE", "AAVE", "ALGO", "NEAR",
];

fn is_crypto(ticker: &str) -> bool {
    CRYPTO_TICKERS.contains(&ticker)
}

/// Resolve a ticker to a file. Crypto lives in the world archive; everything else
/// in the US archive. `SPY` is an ETF in this archive.
pub fn resolve_file(
    us: &HashMap<String, PathBuf>,
    crypto: &HashMap<String, PathBuf>,
    ticker: &str,
) -> Option<(PathBuf, AssetKind)> {
    if is_crypto(ticker) {
        if let Some(p) = crypto.get(ticker) {
            return Some((p.clone(), AssetKind::Crypto));
        }
    }
    if let Some(p) = us.get(ticker) {
        let kind = if ticker == "SPY" {
            AssetKind::Benchmark
        } else {
            AssetKind::Etf
        };
        return Some((p.clone(), kind));
    }
    if let Some(p) = crypto.get(ticker) {
        return Some((p.clone(), AssetKind::Crypto));
    }
    None
}

/// Load and align the requested universe to the benchmark calendar.
pub fn load_panel(root: &Path, tickers: &[&str], benchmark: &str) -> Result<Panel> {
    let us_root = root.join(US_SUBDIR);
    let crypto_root = root.join(CRYPTO_SUBDIR);
    if !us_root.is_dir() {
        return Err(anyhow!(
            "US archive not found at {}. Pass --data <root>.",
            us_root.display()
        ));
    }
    let us = index_files(&us_root)?;
    let crypto = if crypto_root.is_dir() {
        index_files(&crypto_root)?
    } else {
        HashMap::new()
    };

    let (bench_path, _) = resolve_file(&us, &crypto, benchmark)
        .ok_or_else(|| anyhow!("benchmark {benchmark} not found in archive"))?;
    let bench_series = parse_series(&bench_path, benchmark, AssetKind::Benchmark)?;
    let dates: Vec<i32> = bench_series.bars.iter().map(|b| b.date).collect();
    if dates.len() < 300 {
        return Err(anyhow!("benchmark calendar has only {} bars", dates.len()));
    }

    let pb = ProgressBar::new(tickers.iter().filter(|&&t| t != benchmark).count() as u64);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} {msg}",
        )
        .unwrap()
        .progress_chars("#>-"),
    );
    pb.set_message("loading price series");

    let loaded: Vec<Result<(String, AlignedAsset)>> = tickers
        .par_iter()
        .progress_with(pb)
        .filter(|&&ticker| ticker != benchmark)
        .map(|&ticker| {
            let (path, kind) = resolve_file(&us, &crypto, ticker)
                .ok_or_else(|| anyhow!("ticker {ticker} not found in archive"))?;
            let series = parse_series(&path, ticker, kind)?;
            let mut open = Vec::with_capacity(dates.len());
            let mut close = Vec::with_capacity(dates.len());
            for &d in &dates {
                match series.last_le(d) {
                    Some(bar) => {
                        open.push(bar.open);
                        close.push(bar.close);
                    }
                    None => {
                        open.push(f64::NAN);
                        close.push(f64::NAN);
                    }
                }
            }
            let first_valid = close.iter().position(|v| v.is_finite());
            if first_valid.is_none() {
                return Err(anyhow!(
                    "ticker {ticker} has no overlap with benchmark calendar"
                ));
            }
            Ok((
                ticker.to_string(),
                AlignedAsset {
                    ticker: ticker.to_string(),
                    kind,
                    open,
                    close,
                },
            ))
        })
        .collect();

    let mut assets = std::collections::BTreeMap::new();
    for item in loaded {
        let (ticker, asset) = item?;
        assets.insert(ticker, asset);
    }
    // `dates` comes from this same benchmark series. Reuse it rather than
    // reading, sorting and aligning the benchmark a second time.
    let benchmark_open = bench_series.bars.iter().map(|b| b.open).collect();
    let benchmark_close = bench_series.bars.iter().map(|b| b.close).collect();
    assets.insert(
        benchmark.to_string(),
        AlignedAsset {
            ticker: benchmark.to_string(),
            kind: AssetKind::Benchmark,
            open: benchmark_open,
            close: benchmark_close,
        },
    );

    Ok(Panel {
        dates,
        assets,
        benchmark: benchmark.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parser_skips_bad_rows_and_sorts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.us.txt");
        let mut f = fs::File::create(&path).unwrap();
        writeln!(
            f,
            "<TICKER>,<PER>,<DATE>,<TIME>,<OPEN>,<HIGH>,<LOW>,<CLOSE>,<VOL>,<OPENINT>"
        )
        .unwrap();
        writeln!(f, "X.US,D,20260103,000000,10,11,9,10.5,100,0").unwrap();
        writeln!(f, "X.US,D,20260102,000000,9,10,8,9.5,100,0").unwrap();
        writeln!(f, "X.US,D,20260104,000000,0,0,0,0,0,0").unwrap();
        let s = parse_series(&path, "X", AssetKind::Etf).unwrap();
        assert_eq!(s.bars.len(), 2);
        assert_eq!(s.bars[0].date, 20260102);
        assert_eq!(s.last_le(20260103).unwrap().date, 20260103);
        assert!(s.last_le(20260101).is_none());
    }
}
