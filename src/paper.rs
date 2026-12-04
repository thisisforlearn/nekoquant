//! Alpaca **paper** trading bridge.
//!
//! Safety properties:
//! - credentials come only from the environment or a gitignored `.env`;
//! - the endpoint is parsed and must be exactly `https://paper-api.alpaca.markets`;
//!   there is no live-trading override in this binary;
//! - orders are market/notional, long-only, and capped by account equity;
//! - the rebalance command is a dry run unless `--execute` is passed.

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

pub const PAPER_URL: &str = "https://paper-api.alpaca.markets";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Account {
    pub id: String,
    pub status: String,
    pub currency: String,
    pub equity: String,
    pub cash: String,
    pub buying_power: String,
    pub portfolio_value: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Position {
    pub symbol: String,
    pub qty: String,
    pub side: String,
    pub market_value: String,
    pub current_price: String,
    pub avg_entry_price: String,
    pub unrealized_pl: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Order {
    pub id: String,
    pub symbol: String,
    pub side: String,
    pub qty: Option<String>,
    pub notional: Option<String>,
    pub status: String,
    pub submitted_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RebalanceLeg {
    pub symbol: String,
    pub target_weight: f64,
    pub target_notional: f64,
    pub current_notional: f64,
    pub delta_notional: f64,
    pub action: &'static str,
}

pub struct PaperClient {
    http: reqwest::blocking::Client,
    base: String,
    key: String,
    secret: String,
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

/// Accept exactly the paper endpoint: https, the paper host, no credentials,
/// query, fragment or extra path. This is intentionally stricter than a
/// substring check, which would accept `paper-api.alpaca.markets.evil.example`.
pub fn validate_base(configured: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(configured)
        .with_context(|| format!("invalid APCA_API_BASE_URL {configured:?}"))?;
    let paper_host = reqwest::Url::parse(PAPER_URL)
        .expect("PAPER_URL is a valid constant")
        .host_str()
        .expect("PAPER_URL has a host")
        .to_string();
    let valid = parsed.scheme() == "https"
        && parsed.host_str() == Some(paper_host.as_str())
        && parsed.port().is_none_or(|p| p == 443)
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && matches!(parsed.path(), "" | "/");
    if !valid {
        bail!(
            "refusing endpoint {configured:?}: this build only trades the Alpaca paper API at {PAPER_URL}"
        );
    }
    Ok(())
}

/// Map an internal ticker to the Alpaca symbol. Crypto pairs are USD-quoted.
pub fn alpaca_symbol(ticker: &str) -> String {
    match ticker {
        "BTC" => "BTC/USD".to_string(),
        "ETH" => "ETH/USD".to_string(),
        other => other.to_string(),
    }
}

/// Build the close-position path. The slash in `BTC/USD` must be encoded or
/// Alpaca interprets it as two path segments and returns 404.
pub fn position_path(symbol: &str) -> String {
    format!("/v2/positions/{}", symbol.replace('/', "%2F"))
}

impl PaperClient {
    /// Build a client. Loads `.env` from the current directory first, then the
    /// process environment. Panics are avoided: a missing key is a clear error.
    ///
    /// The endpoint is restricted to the paper host. This project deliberately
    /// has no live-trading path: an `APCA_ALLOW_LIVE=1` environment variable is
    /// not enough to send real orders.
    pub fn from_env() -> Result<Self> {
        // Only the current directory, never a parent directory that the user
        // may not control. Existing process environment still wins.
        let _ = dotenvy::from_filename(".env");
        let key = std::env::var("APCA_API_KEY_ID")
            .context("APCA_API_KEY_ID is not set (put it in .env or the environment)")?;
        let secret = std::env::var("APCA_API_SECRET_KEY")
            .context("APCA_API_SECRET_KEY is not set (put it in .env or the environment)")?;
        let configured = env_or("APCA_API_BASE_URL", PAPER_URL);
        validate_base(&configured)?;
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(25))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("nekoquant/0.1 (paper)")
            .build()
            .context("build HTTP client")?;
        Ok(Self {
            http,
            base: PAPER_URL.to_string(),
            key,
            secret,
        })
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::blocking::RequestBuilder {
        self.http
            .request(method, format!("{}{}", self.base, path))
            .header("APCA-API-KEY-ID", &self.key)
            .header("APCA-API-SECRET-KEY", &self.secret)
            .header("Accept", "application/json")
    }

    fn parse<T: for<'de> Deserialize<'de>>(
        &self,
        resp: reqwest::blocking::Response,
        what: &str,
    ) -> Result<T> {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        if !status.is_success() {
            bail!("Alpaca {what} failed with {status}: {body}");
        }
        serde_json::from_str(&body).with_context(|| format!("decode {what}: {body}"))
    }

    pub fn account(&self) -> Result<Account> {
        let resp = self
            .request(reqwest::Method::GET, "/v2/account")
            .send()
            .context("GET account")?;
        self.parse(resp, "account")
    }

    pub fn positions(&self) -> Result<Vec<Position>> {
        let resp = self
            .request(reqwest::Method::GET, "/v2/positions")
            .send()
            .context("GET positions")?;
        self.parse(resp, "positions")
    }

    pub fn orders(&self, status: &str) -> Result<Vec<Order>> {
        if !matches!(status, "open" | "closed" | "all") {
            bail!("order status must be one of: open, closed, all");
        }
        let path = format!("/v2/orders?status={status}&limit=100&direction=desc");
        let resp = self
            .request(reqwest::Method::GET, &path)
            .send()
            .context("GET orders")?;
        self.parse(resp, "orders")
    }

    /// Submit a long-only market order for a dollar amount.
    pub fn submit_notional(&self, ticker: &str, notional: f64, side: &str) -> Result<Order> {
        self.submit_notional_with_id(ticker, notional, side, None)
    }

    /// Submit with an optional deterministic client order id. Reusing an id is
    /// rejected by Alpaca, which makes a repeated rebalance plan idempotent.
    pub fn submit_notional_with_id(
        &self,
        ticker: &str,
        notional: f64,
        side: &str,
        client_order_id: Option<&str>,
    ) -> Result<Order> {
        if !(side == "buy" || side == "sell") {
            bail!("side must be buy or sell");
        }
        if !(notional.is_finite() && notional > 0.0) {
            bail!("notional must be positive and finite");
        }
        let symbol = alpaca_symbol(ticker);
        let is_crypto = symbol.contains('/');
        let mut body = serde_json::json!({
            "symbol": symbol,
            "notional": format!("{:.2}", notional),
            "side": side,
            "type": "market",
            "time_in_force": if is_crypto { "gtc" } else { "day" },
        });
        if let Some(id) = client_order_id {
            body["client_order_id"] = serde_json::Value::String(id.to_string());
        }
        let resp = self
            .request(reqwest::Method::POST, "/v2/orders")
            .json(&body)
            .send()
            .context("POST order")?;
        self.parse(resp, "order")
    }

    pub fn close_position(&self, ticker: &str) -> Result<()> {
        let symbol = alpaca_symbol(ticker);
        let resp = self
            .request(reqwest::Method::DELETE, &position_path(&symbol))
            .send()
            .context("DELETE position")?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().unwrap_or_default();
            bail!("close {symbol} failed with {status}: {body}");
        }
        Ok(())
    }

    pub fn cancel_all(&self) -> Result<()> {
        let resp = self
            .request(reqwest::Method::DELETE, "/v2/orders")
            .send()
            .context("DELETE orders")?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().unwrap_or_default();
            bail!("cancel all failed with {status}: {body}");
        }
        Ok(())
    }
}

/// Compare the strategy's target weights with current market values.
///
/// `weights` must be fractions of equity and sum to at most 1. Everything not
/// allocated is treated as cash and invested in `cash_ticker` (SHY).
pub fn plan_rebalance(
    equity: f64,
    weights: &BTreeMap<String, f64>,
    cash_ticker: &str,
    positions: &[Position],
) -> Vec<RebalanceLeg> {
    let mut current: BTreeMap<String, f64> = BTreeMap::new();
    for p in positions {
        let symbol = p.symbol.to_ascii_uppercase();
        let ticker = match symbol.as_str() {
            "BTC/USD" => "BTC".to_string(),
            "ETH/USD" => "ETH".to_string(),
            other => other.to_string(),
        };
        current.insert(ticker, p.market_value.parse::<f64>().unwrap_or(0.0));
    }

    let mut targets = weights.clone();
    let invested: f64 = weights.values().filter(|v| v.is_finite()).sum();
    *targets.entry(cash_ticker.to_string()).or_insert(0.0) += (1.0 - invested).max(0.0);

    let mut legs = Vec::new();
    for (ticker, w) in &targets {
        if !w.is_finite() || *w <= 1e-9 {
            continue;
        }
        let target = equity * w;
        let now = current.get(ticker).copied().unwrap_or(0.0);
        let delta = target - now;
        let action = if delta.abs() < 25.0 {
            "hold"
        } else if delta > 0.0 {
            "buy"
        } else {
            "sell"
        };
        legs.push(RebalanceLeg {
            symbol: alpaca_symbol(ticker),
            target_weight: *w,
            target_notional: target,
            current_notional: now,
            delta_notional: delta,
            action,
        });
    }
    // Any holding whose target is absent or ~0 must be closed, otherwise a
    // sleeve that turns off keeps trading indefinitely.
    for (ticker, now) in current {
        if targets.get(&ticker).copied().unwrap_or(0.0) <= 1e-9 && now.abs() > 1.0 {
            legs.push(RebalanceLeg {
                symbol: alpaca_symbol(&ticker),
                target_weight: 0.0,
                target_notional: 0.0,
                current_notional: now,
                delta_notional: -now,
                action: "close",
            });
        }
    }
    legs.sort_by(|a, b| a.symbol.cmp(&b.symbol));
    legs
}

/// Execute a plan. Closes and sells run before buys so cash is available.
///
/// The function is best-effort but not silent: every failure is collected and
/// returned. If a close or sell fails, buys are **not** submitted, because the
/// account would otherwise need margin. A deterministic client order id derived
/// from the plan makes an immediate retry idempotent at the broker.
pub fn execute_plan(client: &PaperClient, legs: &[RebalanceLeg]) -> Result<Vec<String>> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut plan_hasher = DefaultHasher::new();
    for leg in legs {
        leg.symbol.hash(&mut plan_hasher);
        leg.action.hash(&mut plan_hasher);
        leg.delta_notional.to_bits().hash(&mut plan_hasher);
    }
    let plan_id = format!("nq{:016x}", plan_hasher.finish());

    let mut log = Vec::new();
    let mut errors = Vec::new();
    for phase in ["close", "sell", "buy"] {
        // Never buy with money that a failed sale was supposed to raise.
        if phase == "buy" && !errors.is_empty() {
            errors.push("buys skipped because a close or sell failed".to_string());
            break;
        }
        for leg in legs.iter().filter(|l| l.action == phase) {
            let ticker = match leg.symbol.as_str() {
                "BTC/USD" => "BTC",
                "ETH/USD" => "ETH",
                other => other,
            };
            let order_id = format!("{plan_id}-{phase}-{}", leg.symbol.replace('/', ""));
            let result = match phase {
                "close" => client
                    .close_position(ticker)
                    .map(|()| format!("closed {}", leg.symbol)),
                "sell" => client
                    .submit_notional_with_id(ticker, -leg.delta_notional, "sell", Some(&order_id))
                    .map(|_| format!("sold ${:.2} {}", -leg.delta_notional, leg.symbol)),
                _ => client
                    .submit_notional_with_id(ticker, leg.delta_notional, "buy", Some(&order_id))
                    .map(|_| format!("bought ${:.2} {}", leg.delta_notional, leg.symbol)),
            };
            match result {
                Ok(line) => log.push(line),
                Err(err) => errors.push(format!("{} {}: {err:#}", phase, leg.symbol)),
            }
        }
    }
    if errors.is_empty() {
        Ok(log)
    } else {
        Err(anyhow!(
            "paper rebalance completed partially; submitted: [{}]; failures: [{}]",
            log.join("; "),
            errors.join("; ")
        ))
    }
}

/// Human-readable account summary. The account id is masked because account
/// UUIDs are routinely pasted into issues, screenshots and CI logs.
pub fn format_account(a: &Account) -> String {
    let eq: f64 = a.equity.parse().unwrap_or(0.0);
    let cash: f64 = a.cash.parse().unwrap_or(0.0);
    let masked = if a.id.len() > 8 {
        format!("{}…{}", &a.id[..4], &a.id[a.id.len() - 4..])
    } else {
        "…".to_string()
    };
    format!(
        "Alpaca paper account {masked} [{}]\n  equity ${:.2}\n  cash ${:.2}\n  buying power ${:.2}",
        a.status,
        eq,
        cash,
        a.buying_power.parse::<f64>().unwrap_or(0.0)
    )
}

/// Refuse obviously impossible orders before they reach the broker.
pub fn sanity_check(legs: &[RebalanceLeg], equity: f64) -> Result<()> {
    if !(equity.is_finite() && equity > 0.0) {
        return Err(anyhow!("account equity is not positive"));
    }
    let buys: f64 = legs
        .iter()
        .filter(|l| l.action == "buy")
        .map(|l| l.delta_notional)
        .sum();
    let sells: f64 = legs
        .iter()
        .filter(|l| l.action == "sell")
        .map(|l| -l.delta_notional)
        .sum();
    if sells > equity * 1.01 {
        bail!("sell notional {sells:.2} exceeds equity {equity:.2}");
    }
    if buys > equity + sells + 1.0 {
        bail!("buy notional {buys:.2} exceeds equity plus sale proceeds");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crypto_symbols_are_pairs() {
        assert_eq!(alpaca_symbol("BTC"), "BTC/USD");
        assert_eq!(alpaca_symbol("QQQ"), "QQQ");
    }

    #[test]
    fn endpoint_guard_rejects_lookalikes_and_http() {
        assert!(validate_base(PAPER_URL).is_ok());
        assert!(validate_base("https://paper-api.alpaca.markets/").is_ok());
        for bad in [
            "http://paper-api.alpaca.markets",
            "https://paper-api.alpaca.markets.evil.example",
            "https://evil.example/paper-api.alpaca.markets",
            "https://user:pass@paper-api.alpaca.markets",
            "https://paper-api.alpaca.markets/v2/account",
            "https://paper-api.alpaca.markets?x=1",
            "https://api.alpaca.markets",
        ] {
            assert!(validate_base(bad).is_err(), "should reject {bad}");
        }
    }

    #[test]
    fn crypto_position_path_is_encoded() {
        assert_eq!(position_path("BTC/USD"), "/v2/positions/BTC%2FUSD");
        assert_eq!(position_path("QQQ"), "/v2/positions/QQQ");
    }

    #[test]
    fn account_id_is_masked() {
        let a = Account {
            id: "244db1c5-d018-4fb2-99c7-c5f950df76f5".into(),
            status: "ACTIVE".into(),
            currency: "USD".into(),
            equity: "100000".into(),
            cash: "100000".into(),
            buying_power: "200000".into(),
            portfolio_value: "100000".into(),
        };
        let text = format_account(&a);
        assert!(!text.contains("244db1c5-d018"));
        assert!(text.contains("244d…76f5"));
    }

    #[test]
    fn rebalance_plan_uses_cash_and_closes_stale() {
        let positions = vec![Position {
            symbol: "QQQ".into(),
            qty: "10".into(),
            side: "long".into(),
            market_value: "5000".into(),
            current_price: "500".into(),
            avg_entry_price: "400".into(),
            unrealized_pl: "1000".into(),
        }];
        let mut w = BTreeMap::new();
        w.insert("QQQ".to_string(), 0.80);
        let legs = plan_rebalance(10_000.0, &w, "SHY", &positions);
        let qqq = legs.iter().find(|l| l.symbol == "QQQ").unwrap();
        assert_eq!(qqq.action, "buy");
        assert!((qqq.target_notional - 8000.0).abs() < 1e-6);
        let shy = legs.iter().find(|l| l.symbol == "SHY").unwrap();
        assert!((shy.target_notional - 2000.0).abs() < 1e-6);
    }

    #[test]
    fn zero_target_closes_existing_position() {
        let positions = vec![Position {
            symbol: "QQQ".into(),
            qty: "10".into(),
            side: "long".into(),
            market_value: "5000".into(),
            current_price: "500".into(),
            avg_entry_price: "400".into(),
            unrealized_pl: "1000".into(),
        }];
        let mut w = BTreeMap::new();
        w.insert("QQQ".to_string(), 0.0);
        let legs = plan_rebalance(10_000.0, &w, "SHY", &positions);
        assert!(legs
            .iter()
            .any(|l| l.symbol == "QQQ" && l.action == "close"));
    }

    #[test]
    fn sanity_rejects_overbuying() {
        let legs = vec![RebalanceLeg {
            symbol: "QQQ".into(),
            target_weight: 2.0,
            target_notional: 20_000.0,
            current_notional: 0.0,
            delta_notional: 20_000.0,
            action: "buy",
        }];
        assert!(sanity_check(&legs, 10_000.0).is_err());
    }
}
