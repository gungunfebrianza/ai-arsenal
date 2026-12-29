use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use chrono::Utc;
use serde::Deserialize;

use crate::models::{AppSettings, ProviderMetric, ProviderSnapshot, QuotaBucket, QuotaGroup};
use crate::providers::manual_sync::load_api_key;

pub const LIVE_DEEPSEEK_KEY_ID: &str = "live-deepseek";
pub const LIVE_OPENROUTER_KEY_ID: &str = "live-openrouter";

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub(crate) fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(2)
            .user_agent("AI-Arsenal/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

#[derive(Debug, Deserialize)]
struct DeepSeekBalanceResponse {
    is_available: Option<bool>,
    balance_infos: Option<Vec<DeepSeekBalanceInfo>>,
}

#[derive(Debug, Deserialize)]
struct DeepSeekBalanceInfo {
    currency: Option<String>,
    total_balance: Option<String>,
    granted_balance: Option<String>,
    topped_up_balance: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenRouterCreditsResponse {
    data: Option<OpenRouterCreditsData>,
}

#[derive(Debug, Deserialize)]
struct OpenRouterCreditsData {
    total_credits: Option<f64>,
    total_usage: Option<f64>,
}

/// Bucket id whose gauge is scaled against the highest balance seen.
const DEEPSEEK_BUCKET_ID: &str = "deepseek-balance";

pub struct BalanceFetch {
    pub snapshot: ProviderSnapshot,
    /// Peak-tracking key (provider + currency) and current amount, when the API reports
    /// a bare balance without a total to compare it to.
    pub bare_balance: Option<(String, f64)>,
}

/// Raises the stored peak if needed and scales the gauge against it, so spending can
/// only ever move the gauge down. Returns `true` if the peak changed.
pub fn apply_balance_peak(fetch: &mut BalanceFetch, peaks: &mut HashMap<String, f64>) -> bool {
    let Some((key, amount)) = fetch.bare_balance.clone() else {
        return false;
    };
    let previous = peaks.get(&key).copied().filter(|p| p.is_finite()).unwrap_or(0.0);
    let peak = previous.max(amount);
    let fraction = if peak > 0.0 {
        (amount / peak).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for group in &mut fetch.snapshot.groups {
        for bucket in &mut group.buckets {
            if bucket.id == DEEPSEEK_BUCKET_ID {
                bucket.remaining_fraction = fraction;
                let symbol = if key.ends_with(":CNY") { "¥" } else { "$" };
                group.description = Some(format!("Highest balance seen {}{:.2}", symbol, peak));
            }
        }
    }
    if peak > previous {
        peaks.insert(key, peak);
        return true;
    }
    false
}

pub async fn fetch_optional_api_balances(settings: &AppSettings) -> Vec<BalanceFetch> {
    let fallback_ds = settings
        .deepseek_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let fallback_or = settings
        .openrouter_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let (deepseek_key, openrouter_key) = tokio::task::spawn_blocking(move || {
        let ds = load_api_key(LIVE_DEEPSEEK_KEY_ID).or(fallback_ds);
        let or = load_api_key(LIVE_OPENROUTER_KEY_ID).or(fallback_or);
        (ds, or)
    })
    .await
    .unwrap_or((None, None));

    let deepseek_fut = async {
        match deepseek_key.as_deref() {
            Some(key) => Some(fetch_deepseek_balance(key).await),
            None => None,
        }
    };
    let openrouter_fut = async {
        match openrouter_key.as_deref() {
            Some(key) => Some(BalanceFetch {
                snapshot: fetch_openrouter_credits(key).await,
                bare_balance: None,
            }),
            None => None,
        }
    };

    let (ds, or) = tokio::join!(deepseek_fut, openrouter_fut);
    [ds, or].into_iter().flatten().collect()
}

async fn fetch_deepseek_balance(api_key: &str) -> BalanceFetch {
    let mut bare_balance = None;
    let snapshot = fetch_deepseek_snapshot(api_key, &mut bare_balance).await;
    BalanceFetch {
        snapshot,
        bare_balance,
    }
}

async fn fetch_deepseek_snapshot(
    api_key: &str,
    bare_balance: &mut Option<(String, f64)>,
) -> ProviderSnapshot {
    let now = Utc::now().to_rfc3339();
    let res = http_client()
        .get("https://api.deepseek.com/user/balance")
        .bearer_auth(api_key)
        .send()
        .await;

    let resp = match res {
        Ok(r) => r,
        Err(err) => {
            return ProviderSnapshot {
                id: "deepseek-api".to_string(),
                name: "DeepSeek API".to_string(),
                kind: "live".to_string(),
                status: "error".to_string(),
                badge: Some("OFFLINE".to_string()),
                source_label: Some("Official DeepSeek balance API".to_string()),
                error: Some(format!("DeepSeek balance request failed: {}", err)),
                description: None,
                accent_color: "#3b82f6".to_string(),
                groups: Vec::new(),
                metrics: Vec::new(),
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: now,
            };
        }
    };

    if !resp.status().is_success() {
        let code = resp.status();
        return ProviderSnapshot {
            id: "deepseek-api".to_string(),
            name: "DeepSeek API".to_string(),
            kind: "live".to_string(),
            status: "error".to_string(),
            badge: Some(format!("HTTP {}", code.as_u16())),
            source_label: Some("Official DeepSeek balance API".to_string()),
            error: Some(format!(
                "DeepSeek API returned {}. Verify your API key in Settings.",
                code
            )),
            description: None,
            accent_color: "#3b82f6".to_string(),
            groups: Vec::new(),
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
            updated_at: now,
        };
    }

    match resp.json::<DeepSeekBalanceResponse>().await {
        Ok(parsed) => {
            let infos = parsed.balance_infos.unwrap_or_default();
            let chosen = infos
                .iter()
                .find(|i| {
                    i.currency
                        .as_deref()
                        .map(|c| c.eq_ignore_ascii_case("USD"))
                        .unwrap_or(false)
                })
                .or_else(|| infos.first());

            let currency = chosen
                .and_then(|c| c.currency.clone())
                .unwrap_or_else(|| "USD".to_string());
            let sym = if currency.eq_ignore_ascii_case("CNY") {
                "¥"
            } else {
                "$"
            };
            let total: f64 = chosen
                .and_then(|c| c.total_balance.as_deref())
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
            let topped: f64 = chosen
                .and_then(|c| c.topped_up_balance.as_deref())
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
            let granted: f64 = chosen
                .and_then(|c| c.granted_balance.as_deref())
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);

            let mut metrics = vec![ProviderMetric {
                label: "Balance".to_string(),
                value: format!("{}{:.2} {}", sym, total, currency),
            }];
            if topped > 0.0 {
                metrics.push(ProviderMetric {
                    label: "Topped Up".to_string(),
                    value: format!("{}{:.2}", sym, topped),
                });
            }
            if granted > 0.0 {
                metrics.push(ProviderMetric {
                    label: "Granted".to_string(),
                    value: format!("{}{:.2}", sym, granted),
                });
            }
            metrics.push(ProviderMetric {
                label: "Status".to_string(),
                value: if parsed.is_available.unwrap_or(total > 0.0) {
                    "Available".to_string()
                } else {
                    "Depleted".to_string()
                },
            });

            *bare_balance = Some((
                format!("deepseek:{}", currency.to_ascii_uppercase()),
                total,
            ));

            ProviderSnapshot {
                id: "deepseek-api".to_string(),
                name: "DeepSeek API".to_string(),
                kind: "live".to_string(),
                status: "ok".to_string(),
                badge: Some(format!("{}{:.2}", sym, total)),
                source_label: Some("Live DeepSeek `/user/balance` API".to_string()),
                error: None,
                description: None,
                accent_color: "#3b82f6".to_string(),
                groups: vec![QuotaGroup {
                    id: "deepseek-balance-group".to_string(),
                    name: "Prepaid API Pool".to_string(),
                    description: None,
                    buckets: vec![QuotaBucket {
                        id: DEEPSEEK_BUCKET_ID.to_string(),
                        name: format!("Balance ({}{:.2} {})", sym, total, currency),
                        description: None,
                        window: "prepaid".to_string(),
                        remaining_fraction: 1.0,
                        reset_time: None,
                        expired: false,
                        unknown: false,
                    }],
                }],
                metrics,
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: now,
            }
        }
        Err(err) => ProviderSnapshot {
            id: "deepseek-api".to_string(),
            name: "DeepSeek API".to_string(),
            kind: "live".to_string(),
            status: "error".to_string(),
            badge: Some("PARSE ERR".to_string()),
            source_label: Some("Official DeepSeek balance API".to_string()),
            error: Some(format!("Failed to parse DeepSeek balance JSON: {}", err)),
            description: None,
            accent_color: "#3b82f6".to_string(),
            groups: Vec::new(),
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
            updated_at: now,
        },
    }
}

async fn fetch_openrouter_credits(api_key: &str) -> ProviderSnapshot {
    let now = Utc::now().to_rfc3339();
    let res = http_client()
        .get("https://openrouter.ai/api/v1/credits")
        .bearer_auth(api_key)
        .send()
        .await;

    let resp = match res {
        Ok(r) => r,
        Err(err) => {
            return ProviderSnapshot {
                id: "openrouter-api".to_string(),
                name: "OpenRouter".to_string(),
                kind: "live".to_string(),
                status: "error".to_string(),
                badge: Some("OFFLINE".to_string()),
                source_label: Some("Official OpenRouter `/credits` API".to_string()),
                error: Some(format!("OpenRouter credits request failed: {}", err)),
                description: None,
                accent_color: "#8b5cf6".to_string(),
                groups: Vec::new(),
                metrics: Vec::new(),
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: now,
            };
        }
    };

    if !resp.status().is_success() {
        let code = resp.status();
        return ProviderSnapshot {
            id: "openrouter-api".to_string(),
            name: "OpenRouter".to_string(),
            kind: "live".to_string(),
            status: "error".to_string(),
            badge: Some(format!("HTTP {}", code.as_u16())),
            source_label: Some("Official OpenRouter `/credits` API".to_string()),
            error: Some(format!(
                "OpenRouter API returned {}. Verify your API key in Settings.",
                code
            )),
            description: None,
            accent_color: "#8b5cf6".to_string(),
            groups: Vec::new(),
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
            updated_at: now,
        };
    }

    match resp.json::<OpenRouterCreditsResponse>().await {
        Ok(parsed) => {
            let total_credits = parsed
                .data
                .as_ref()
                .and_then(|d| d.total_credits)
                .unwrap_or(0.0);
            let total_usage = parsed
                .data
                .as_ref()
                .and_then(|d| d.total_usage)
                .unwrap_or(0.0);
            let remaining = (total_credits - total_usage).max(0.0);
            let frac = if total_credits > 0.0 {
                (remaining / total_credits).clamp(0.0, 1.0)
            } else {
                0.0
            };

            ProviderSnapshot {
                id: "openrouter-api".to_string(),
                name: "OpenRouter".to_string(),
                kind: "live".to_string(),
                status: "ok".to_string(),
                badge: Some(format!("${:.2}", remaining)),
                source_label: Some("Live OpenRouter `/credits` API".to_string()),
                error: None,
                description: None,
                accent_color: "#8b5cf6".to_string(),
                groups: vec![QuotaGroup {
                    id: "openrouter-credits-group".to_string(),
                    name: "Unified Credit Pool".to_string(),
                    description: Some(format!("${:.2} used of ${:.2}", total_usage, total_credits)),
                    buckets: vec![QuotaBucket {
                        id: "openrouter-balance".to_string(),
                        name: format!("Remaining (${:.2} / ${:.2})", remaining, total_credits),
                        description: None,
                        window: "prepaid".to_string(),
                        remaining_fraction: frac,
                        reset_time: None,
                        expired: false,
                        unknown: false,
                    }],
                }],
                metrics: vec![
                    ProviderMetric {
                        label: "Remaining".to_string(),
                        value: format!("${:.2}", remaining),
                    },
                    ProviderMetric {
                        label: "Spent".to_string(),
                        value: format!("${:.2}", total_usage),
                    },
                ],
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: now,
            }
        }
        Err(err) => ProviderSnapshot {
            id: "openrouter-api".to_string(),
            name: "OpenRouter".to_string(),
            kind: "live".to_string(),
            status: "error".to_string(),
            badge: Some("PARSE ERR".to_string()),
            source_label: Some("Official OpenRouter `/credits` API".to_string()),
            error: Some(format!("Failed to parse OpenRouter credits JSON: {}", err)),
            description: None,
            accent_color: "#8b5cf6".to_string(),
            groups: Vec::new(),
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
            updated_at: now,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deepseek_fetch(amount: f64) -> BalanceFetch {
        BalanceFetch {
            snapshot: ProviderSnapshot {
                id: "deepseek-api".to_string(),
                name: "DeepSeek API".to_string(),
                kind: "live".to_string(),
                status: "ok".to_string(),
                badge: None,
                source_label: None,
                error: None,
                description: None,
                accent_color: String::new(),
                groups: vec![QuotaGroup {
                    id: "g".to_string(),
                    name: "g".to_string(),
                    description: None,
                    buckets: vec![QuotaBucket {
                        id: DEEPSEEK_BUCKET_ID.to_string(),
                        name: String::new(),
                        description: None,
                        window: "prepaid".to_string(),
                        remaining_fraction: 1.0,
                        reset_time: None,
                        expired: false,
                        unknown: false,
                    }],
                }],
                metrics: Vec::new(),
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: String::new(),
            },
            bare_balance: Some(("deepseek:USD".to_string(), amount)),
        }
    }

    #[test]
    fn deepseek_gauge_never_rises_while_spending() {
        let mut peaks = HashMap::new();
        let mut previous = f64::INFINITY;
        for amount in [80.0, 50.0, 49.99, 20.0, 19.99, 0.0] {
            let mut fetch = deepseek_fetch(amount);
            apply_balance_peak(&mut fetch, &mut peaks);
            let fraction = fetch.snapshot.groups[0].buckets[0].remaining_fraction;
            assert!(fraction < previous, "{} -> {}", amount, fraction);
            previous = fraction;
        }
        assert_eq!(peaks["deepseek:USD"], 80.0);
        assert_eq!(previous, 0.0);
    }
}
