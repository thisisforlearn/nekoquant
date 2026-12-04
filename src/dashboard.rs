//! Self-contained HTML dashboard. No CDN, no JavaScript framework: the page is
//! a single file with inline CSS and pre-rendered SVG, so it opens offline.

use crate::report::ReportBundle;
use std::fmt::Write as _;

const W: f64 = 960.0;
const H: f64 = 300.0;
const PAD: f64 = 42.0;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn pct(v: f64) -> String {
    format!("{:.2}%", v * 100.0)
}

fn num(v: f64) -> String {
    format!("{:.3}", v)
}

/// Render two series as an SVG line chart, normalised to the first value.
fn line_chart(strategy: &[f64], benchmark: &[f64]) -> String {
    let n = strategy.len().min(benchmark.len());
    if n < 2 {
        return String::from("<p class=\"muted\">Not enough data for a chart.</p>");
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in strategy.iter().take(n).chain(benchmark.iter().take(n)) {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    if !lo.is_finite() || (hi - lo).abs() < 1e-12 {
        return String::from("<p class=\"muted\">Flat series.</p>");
    }
    let span = hi - lo;
    let x = |i: usize| PAD + (i as f64) * (W - 2.0 * PAD) / (n - 1) as f64;
    let y = |v: f64| H - PAD - (v - lo) / span * (H - 2.0 * PAD);

    let path = |series: &[f64]| -> String {
        let mut p = String::new();
        for (i, &v) in series.iter().take(n).enumerate() {
            if !v.is_finite() {
                continue;
            }
            let _ = write!(
                p,
                "{}{:.1},{:.1} ",
                if i == 0 { "M" } else { "L" },
                x(i),
                y(v)
            );
        }
        p
    };

    let mut grid = String::new();
    for k in 0..=4 {
        let yy = PAD + (H - 2.0 * PAD) * k as f64 / 4.0;
        let val = hi - span * k as f64 / 4.0;
        let _ = write!(
            grid,
            "<line x1=\"{PAD:.1}\" y1=\"{yy:.1}\" x2=\"{:.1}\" y2=\"{yy:.1}\" class=\"grid\"/>\
             <text x=\"4\" y=\"{:.1}\" class=\"axis\">{:.2}</text>",
            W - PAD,
            yy + 3.0,
            val
        );
    }

    format!(
        "<svg viewBox=\"0 0 {W} {H}\" role=\"img\" aria-label=\"Equity curve\">\
         {grid}\
         <path d=\"{}\" class=\"bench\"/>\
         <path d=\"{}\" class=\"strat\"/>\
         </svg>",
        path(benchmark),
        path(strategy)
    )
}

fn drawdown_chart(drawdown: &[f64]) -> String {
    let n = drawdown.len();
    if n < 2 {
        return String::new();
    }
    let hi = drawdown.iter().copied().fold(0.0_f64, f64::max).max(0.01);
    let x = |i: usize| PAD + (i as f64) * (W - 2.0 * PAD) / (n - 1) as f64;
    let y = |v: f64| PAD + (v / hi) * (H - 2.0 * PAD);
    let mut area = String::new();
    let _ = write!(area, "M{PAD:.1},{PAD:.1} ");
    for (i, &v) in drawdown.iter().enumerate() {
        if v.is_finite() {
            let _ = write!(area, "L{:.1},{:.1} ", x(i), y(v));
        }
    }
    let _ = write!(area, "L{:.1},{PAD:.1} Z", W - PAD);
    format!(
        "<svg viewBox=\"0 0 {W} {H}\" role=\"img\" aria-label=\"Drawdown\">\
         <path d=\"{area}\" class=\"dd\"/>\
         <line x1=\"{PAD:.1}\" y1=\"{PAD:.1}\" x2=\"{:.1}\" y2=\"{PAD:.1}\" class=\"grid\"/>\
         <text x=\"4\" y=\"{:.1}\" class=\"axis\">0%</text>\
         <text x=\"4\" y=\"{:.1}\" class=\"axis\">-{:.0}%</text>\
         </svg>",
        W - PAD,
        PAD + 4.0,
        H - PAD,
        hi * 100.0
    )
}

fn month_class(v: f64) -> &'static str {
    if v >= 0.03 {
        "hot"
    } else if v > 0.0 {
        "warm"
    } else if v <= -0.03 {
        "cold"
    } else {
        "cool"
    }
}

fn monthly_heatmap(b: &ReportBundle) -> String {
    use std::collections::BTreeMap;
    let mut grid: BTreeMap<i32, [f64; 12]> = BTreeMap::new();
    let mut seen: BTreeMap<i32, [bool; 12]> = BTreeMap::new();
    for row in &b.backtest.month_table {
        let y = row.month / 100;
        let m = (row.month % 100).clamp(1, 12) as usize - 1;
        grid.entry(y).or_insert([0.0; 12])[m] = row.strategy;
        seen.entry(y).or_insert([false; 12])[m] = true;
    }
    let mut out = String::from("<table class=\"heat\"><thead><tr><th>Year</th>");
    for m in [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ] {
        let _ = write!(out, "<th>{m}</th>");
    }
    out.push_str("<th>Year</th></tr></thead><tbody>");
    for (y, row) in &grid {
        let mut ytd = 1.0;
        let _ = write!(out, "<tr><th>{y}</th>");
        for m in 0..12 {
            if seen[y][m] {
                ytd *= 1.0 + row[m];
                let _ = write!(
                    out,
                    "<td class=\"{}\">{:.1}</td>",
                    month_class(row[m]),
                    row[m] * 100.0
                );
            } else {
                out.push_str("<td class=\"empty\"></td>");
            }
        }
        let _ = write!(
            out,
            "<td class=\"ytd\">{:.1}</td></tr>",
            (ytd - 1.0) * 100.0
        );
    }
    out.push_str("</tbody></table>");
    out
}

fn metric_cell(pass: bool, value: String) -> String {
    format!(
        "<td class=\"{}\">{value}</td>",
        if pass { "pos" } else { "neg" }
    )
}

/// Render the whole report bundle as one HTML document.
pub fn render(b: &ReportBundle) -> String {
    let bt = &b.backtest;
    let m = &bt.metrics_monthly;
    let bm = &bt.benchmark_monthly;
    let pass_return = m.cagr > bm.cagr;
    let pass_sharpe = m.sharpe > bm.sharpe;
    let pass_dd = m.max_drawdown < bm.max_drawdown;
    let overall_fail = b.overall_verdict.to_ascii_uppercase().contains("FAIL");
    let overall_label = if overall_fail { "FAIL" } else { "PASS" };

    let mut sealed_html = match &b.sealed {
        Some(s) => format!(
            "<div class=\"cards\">\
             <div class=\"card\"><span>CAGR</span><strong>{}</strong><small>SPY {}</small></div>\
             <div class=\"card\"><span>Sharpe</span><strong>{}</strong><small>SPY {}</small></div>\
             <div class=\"card\"><span>Max drawdown</span><strong>{}</strong><small>SPY {}</small></div>\
             <div class=\"card\"><span>Deflated Sharpe</span><strong>{}</strong><small>{} trials</small></div>\
             </div>",
            pct(s.backtest.metrics_monthly.cagr),
            pct(s.backtest.benchmark_monthly.cagr),
            num(s.backtest.metrics_monthly.sharpe),
            num(s.backtest.benchmark_monthly.sharpe),
            pct(s.backtest.metrics_monthly.max_drawdown),
            pct(s.backtest.benchmark_monthly.max_drawdown),
            num(s.deflated_sharpe),
            s.trials
        ),
        None => "<p class=\"muted\">Sealed window not run.</p>".to_string(),
    };
    if let Some(r) = &b.sealed_reselected {
        let _ = write!(
            sealed_html,
            "<p class=\"muted\">Re-selection sensitivity: a grid search on the same pre-seal data chose <b>{}</b> and produced CAGR {} / Sharpe {} / maxDD {} in the sealed window. This fragility is disclosed, not hidden.</p>",
            esc(&r.selected.name),
            pct(r.backtest.metrics_monthly.cagr),
            num(r.backtest.metrics_monthly.sharpe),
            pct(r.backtest.metrics_monthly.max_drawdown)
        );
    }

    let wf_html = match &b.walkforward {
        Some(wf) => {
            let mut rows = String::new();
            for f in &wf.folds {
                let _ = write!(
                    rows,
                    "<tr><td>{}</td><td class=\"left\">{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    f.test_start / 10000,
                    esc(&f.selected),
                    pct(f.test_cagr),
                    num(f.test_sharpe),
                    pct(f.test_maxdd),
                    pct(f.bench_cagr),
                    num(f.bench_sharpe)
                );
            }
            format!(
                "<p class=\"muted\">Aggregate OOS: CAGR {} / Sharpe {} / maxDD {} vs SPY {} / {} / {}. Deflated Sharpe {} across {} trials.</p>\
                 <table class=\"grid\"><thead><tr><th>Year</th><th>Selected</th><th>OOS CAGR</th><th>OOS Sharpe</th><th>OOS maxDD</th><th>SPY CAGR</th><th>SPY Sharpe</th></tr></thead><tbody>{rows}</tbody></table>",
                pct(wf.metrics_monthly.cagr),
                num(wf.metrics_monthly.sharpe),
                pct(wf.metrics_monthly.max_drawdown),
                pct(wf.benchmark_monthly.cagr),
                num(wf.benchmark_monthly.sharpe),
                pct(wf.benchmark_monthly.max_drawdown),
                num(wf.deflated_sharpe),
                wf.trials
            )
        }
        None => "<p class=\"muted\">Walk-forward not run.</p>".to_string(),
    };

    let pre_html = match &b.pre_registered {
        Some(p) => format!(
            "<p class=\"muted\">Fixed before the holdout; reported as a negative control.</p>\
             <div class=\"cards\">\
             <div class=\"card\"><span>CAGR</span><strong>{}</strong><small>SPY {}</small></div>\
             <div class=\"card\"><span>Sharpe</span><strong>{}</strong><small>SPY {}</small></div>\
             <div class=\"card\"><span>Max drawdown</span><strong>{}</strong><small>SPY {}</small></div>\
             <div class=\"card\"><span>Verdict</span><strong>{}</strong><small>strict contract</small></div>\
             </div>",
            pct(p.metrics_monthly.cagr),
            pct(p.benchmark_monthly.cagr),
            num(p.metrics_monthly.sharpe),
            num(p.benchmark_monthly.sharpe),
            pct(p.metrics_monthly.max_drawdown),
            pct(p.benchmark_monthly.max_drawdown),
            if p.verdict.pass { "PASS" } else { "FAIL" }
        ),
        None => "<p class=\"muted\">Negative control not run.</p>".to_string(),
    };

    let holdings = bt
        .holdings
        .last()
        .map(|h| {
            let mut rows = String::new();
            for (t, w) in &h.weights {
                if *w > 1e-6 {
                    let _ = write!(rows, "<tr><td>{}</td><td>{}</td></tr>", esc(t), pct(*w));
                }
            }
            let _ = write!(rows, "<tr class=\"cash\"><td>Cash</td><td>{}</td></tr>", pct(h.cash));
            format!(
                "<p class=\"muted\">Snapshot {} — weights are fractions of equity.</p>\
                 <table class=\"grid tight\"><thead><tr><th>Instrument</th><th>Weight</th></tr></thead><tbody>{rows}</tbody></table>",
                crate::dates::iso(h.date)
            )
        })
        .unwrap_or_default();

    let mut yearly = String::new();
    {
        use std::collections::BTreeMap;
        let mut ys: BTreeMap<i32, f64> = BTreeMap::new();
        let mut yb: BTreeMap<i32, f64> = BTreeMap::new();
        for (&d, &r) in bt.dates.iter().zip(bt.returns.iter()) {
            *ys.entry(crate::dates::year_of(d)).or_insert(1.0) *= 1.0 + r;
        }
        for (&d, &r) in bt.dates.iter().zip(bt.benchmark_returns.iter()) {
            *yb.entry(crate::dates::year_of(d)).or_insert(1.0) *= 1.0 + r;
        }
        for (y, v) in &ys {
            let b = yb.get(y).copied().unwrap_or(1.0);
            let beat = *v > b;
            let _ = write!(
                yearly,
                "<tr><td>{y}</td><td class=\"{}\">{}</td><td>{}</td></tr>",
                if beat { "pos" } else { "neg" },
                pct(v - 1.0),
                pct(b - 1.0)
            );
        }
    }

    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>NekoQuant dashboard</title><style>{CSS}</style></head><body>\
         <header><div><p class=\"kicker\">NekoQuant</p><h1>Long-only multi-asset trend</h1>\
         <p class=\"muted\">Generated {gen} · archive {archive} · v{version}</p>\
         <p class=\"overall\">{overall}</p></div>\
         <div class=\"verdict {vclass}\">{verdict}</div></header>\
         <section><h2>Contract vs SPY — 2016–2026</h2>\
         <p class=\"muted\">{note}</p>\
         <div class=\"cards\">\
         <div class=\"card\"><span>CAGR</span><strong>{scagr}</strong><small>SPY {bcagr}</small></div>\
         <div class=\"card\"><span>Sharpe</span><strong>{ssharpe}</strong><small>SPY {bsharpe}</small></div>\
         <div class=\"card\"><span>Max drawdown</span><strong>{sdd}</strong><small>SPY {bdd}</small></div>\
         <div class=\"card\"><span>Volatility</span><strong>{svol}</strong><small>SPY {bvol}</small></div>\
         </div>\
         <table class=\"grid\"><thead><tr><th>Condition</th><th>NekoQuant</th><th>SPY</th><th>Result</th></tr></thead><tbody>\
         <tr><td>CAGR</td><td>{scagr}</td><td>{bcagr}</td>{r1}</tr>\
         <tr><td>Sharpe</td><td>{ssharpe}</td><td>{bsharpe}</td>{r2}</tr>\
         <tr><td>Max drawdown</td><td>{sdd}</td><td>{bdd}</td>{r3}</tr>\
         </tbody></table></section>\
         <section><h2>Equity</h2>{chart}<p class=\"legend\"><i class=\"strat\"></i>NekoQuant <i class=\"bench\"></i>SPY</p></section>\
         <section><h2>Drawdown</h2>{ddchart}</section>\
         <section><h2>Monthly returns (%)</h2>{heat}</section>\
         <section><h2>Sealed last 24 months</h2>{sealed}</section>\
         <section><h2>Expanding walk-forward</h2>{wf}</section>\
         <section><h2>Pre-registered diversified book</h2>{pre}</section>\
         <section><h2>Year-by-year</h2><table class=\"grid\"><thead><tr><th>Year</th><th>NekoQuant</th><th>SPY</th></tr></thead><tbody>{yearly}</tbody></table></section>\
         <section><h2>Last rebalance portfolio</h2>{holdings}</section>\
         <footer><p>{author} · GPL-3.0 · <a href=\"{github}\">GitHub</a> · <a href=\"{gitlab}\">GitLab</a> · <a href=\"{hf}\">Hugging Face</a></p>\
         <p class=\"muted\">Backtests are hypotheses, not promises. Nothing here is investment advice. Paper trading only.</p></footer>\
         </body></html>",
        CSS = CSS,
        gen = esc(&b.generated_at),
        archive = esc(&b.archive),
        version = esc(&b.version),
        vclass = if overall_fail { "fail" } else { "pass" },
        verdict = overall_label,
        overall = esc(&b.overall_verdict),
        note = esc(&b.research_note),
        scagr = pct(m.cagr),
        bcagr = pct(bm.cagr),
        ssharpe = num(m.sharpe),
        bsharpe = num(bm.sharpe),
        sdd = pct(m.max_drawdown),
        bdd = pct(bm.max_drawdown),
        svol = pct(m.ann_vol),
        bvol = pct(bm.ann_vol),
        r1 = metric_cell(pass_return, if pass_return { "PASS" } else { "FAIL" }.into()),
        r2 = metric_cell(pass_sharpe, if pass_sharpe { "PASS" } else { "FAIL" }.into()),
        r3 = metric_cell(pass_dd, if pass_dd { "PASS" } else { "FAIL" }.into()),
        chart = line_chart(&bt.equity, &bt.benchmark_equity),
        ddchart = drawdown_chart(&bt.drawdown),
        heat = monthly_heatmap(b),
        sealed = sealed_html,
        wf = wf_html,
        pre = pre_html,
        yearly = yearly,
        holdings = holdings,
        author = esc(&b.metadata.author),
        github = esc(&b.metadata.github),
        gitlab = esc(&b.metadata.gitlab),
        hf = esc(&b.metadata.huggingface),
    )
}

const CSS: &str = r#"
:root{--bg:#0d1117;--panel:#151b23;--line:#232c38;--text:#e6edf3;--muted:#8b949e;--green:#3fb950;--red:#f85149;--accent:#58a6ff;--gold:#d29922}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--text);font:15px/1.55 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif}
header{display:flex;justify-content:space-between;align-items:flex-end;gap:24px;padding:40px clamp(18px,5vw,64px) 24px;border-bottom:1px solid var(--line);background:radial-gradient(900px 220px at 10% -40%,#1f6feb33,transparent)}
h1{margin:4px 0;font-size:clamp(24px,3vw,36px);letter-spacing:-.02em}
h2{font-size:18px;letter-spacing:.01em;margin:0 0 12px}
.kicker{color:var(--accent);font-weight:700;letter-spacing:.16em;text-transform:uppercase;font-size:12px;margin:0}
.verdict{font-weight:800;font-size:26px;letter-spacing:.08em;padding:10px 18px;border-radius:10px;border:1px solid}
.verdict.pass{color:var(--green);border-color:#3fb95066;background:#3fb95014}
.verdict.fail{color:var(--red);border-color:#f8514966;background:#f8514914}
section{padding:28px clamp(18px,5vw,64px);border-bottom:1px solid var(--line)}
.muted{color:var(--muted);margin:6px 0 14px}
.overall{color:var(--gold);max-width:640px;margin:8px 0 0;font-size:14px}
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(180px,1fr));gap:12px;margin:16px 0 20px}
.card{background:var(--panel);border:1px solid var(--line);border-radius:12px;padding:14px 16px}
.card span{display:block;color:var(--muted);font-size:12px;text-transform:uppercase;letter-spacing:.08em}
.card strong{display:block;font-size:26px;font-variant-numeric:tabular-nums;margin-top:2px}
.card small{color:var(--muted)}
table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums}
.grid th,.grid td{padding:7px 10px;border-bottom:1px solid var(--line);text-align:right}
.grid th:first-child,.grid td:first-child,.grid th.left,.grid td.left{text-align:left}
.grid.tight{max-width:420px}
thead th{color:var(--muted);font-weight:600;font-size:12px;text-transform:uppercase;letter-spacing:.06em}
.pos{color:var(--green)}.neg{color:var(--red)}
.heat{font-size:12px}
.heat th,.heat td{padding:5px 6px;text-align:center;border:1px solid var(--line);border-radius:2px}
.heat td.hot{background:#1f6f3f}.heat td.warm{background:#173d28}
.heat td.cool{background:#3d1f26}.heat td.cold{background:#6e2530}
.heat td.empty{background:#10151c;color:#30363d}
.heat td.ytd{font-weight:700;background:#10151c}
svg{width:100%;height:auto;display:block;background:#0b0f15;border:1px solid var(--line);border-radius:12px}
svg .grid{stroke:#1d2530;stroke-width:1}
svg .axis{fill:#8b949e;font-size:11px}
svg .strat{fill:none;stroke:#58a6ff;stroke-width:2}
svg .bench{fill:none;stroke:#8b949e;stroke-width:1.4;stroke-dasharray:5 4}
svg .dd{fill:#f8514938;stroke:#f85149;stroke-width:1.6}
.legend{color:var(--muted);font-size:13px}
.legend i{display:inline-block;width:22px;height:3px;margin:0 6px 3px 12px;vertical-align:middle}
.legend i.strat{background:#58a6ff}.legend i.bench{background:#8b949e}
footer{padding:28px clamp(18px,5vw,64px) 48px;color:var(--muted)}
a{color:var(--accent);text-decoration:none}a:hover{text-decoration:underline}
tr.cash td{font-style:italic;color:var(--muted)}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_is_safe() {
        assert_eq!(esc("<script>"), "&lt;script&gt;");
    }
}
