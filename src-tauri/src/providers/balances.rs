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

pub async fn fetch_optional_api_balances(settings: &AppSettings) -> Vec<ProviderSnapshot> {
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
            Some(key) => Some(fetch_openrouter_credits(key).await),
            None => None,
        }
    };

    let (ds, or) = tokio::join!(deepseek_fut, openrouter_fut);
    [ds, or].into_iter().flatten().collect()
}

async fn fetch_deepseek_balance(api_key: &str) -> ProviderSnapshot {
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

            // Normalize balance ratio cleanly against a reference scale so the health gauge works
            let scale = if total >= 50.0 {
                100.0
            } else if total >= 20.0 {
                50.0
            } else {
                20.0
            };
            let frac = (total / scale).clamp(0.0, 1.0);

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
                    description: Some(format!("Ref scale {}{:.0}", sym, scale)),
                    buckets: vec![QuotaBucket {
                        id: "deepseek-balance".to_string(),
                        name: format!("Balance ({}{:.2} {})", sym, total, currency),
                        description: None,
                        window: "prepaid".to_string(),
                        remaining_fraction: frac,
                        reset_time: None,
                        expired: false,
                    }],
                }],
                metrics,
                daily_activity: Vec::new(),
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
            updated_at: now,
        },
    }
}
