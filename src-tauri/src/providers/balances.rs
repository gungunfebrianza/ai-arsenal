use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

use chrono::Utc;

use crate::models::{AppSettings, ProviderMetric, ProviderSnapshot, QuotaBucket, QuotaGroup};
use crate::providers::manual_sync::{
    fetch_manual_api_balance, load_api_key_status, ApiBalanceReading, KeyLoadStatus,
};

pub const LIVE_DEEPSEEK_KEY_ID: &str = "live-deepseek";
pub const LIVE_OPENROUTER_KEY_ID: &str = "live-openrouter";

/// Minimum cadence between background balance API polls (manual refreshes bypass this).
pub const BALANCE_MIN_POLL_SECS: u64 = 120;

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub(crate) fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(2)
            .user_agent(concat!("AI-Arsenal/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

/// Bucket id whose gauge is scaled against the highest balance seen.
const DEEPSEEK_BUCKET_ID: &str = "deepseek-balance";

pub struct BalanceFetch {
    pub snapshot: ProviderSnapshot,
    /// Peak-tracking key (provider + currency) and current amount, when the API reports
    /// a bare balance without a total to compare it to.
    pub bare_balance: Option<(String, f64)>,
}

/// Results of polling optional live API balance cards, plus per-key readings so linked
/// Vault cards sharing the same API key reuse the response without a second network call.
pub struct BalanceBatch {
    pub fetches: Vec<BalanceFetch>,
    /// Ids of balance providers that currently have a configured (or locked) key.
    pub configured_ids: HashSet<String>,
    /// Fresh readings keyed by `(api_provider, api_key)`.
    pub readings_by_key: HashMap<(String, String), Result<ApiBalanceReading, String>>,
}

/// Raises the stored peak if needed and scales the gauge against it, so spending can
/// only ever move the gauge down. Returns `true` if the peak changed.
pub fn apply_balance_peak(fetch: &mut BalanceFetch, peaks: &mut HashMap<String, f64>) -> bool {
    let Some((key, amount)) = fetch.bare_balance.clone() else {
        return false;
    };
    let previous = peaks
        .get(&key)
        .copied()
        .filter(|p| p.is_finite())
        .unwrap_or(0.0);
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

fn resolve_key_status(key_id: &str, legacy_fallback: Option<&str>) -> KeyLoadStatus {
    match load_api_key_status(key_id) {
        KeyLoadStatus::Found(k) => KeyLoadStatus::Found(k),
        KeyLoadStatus::Locked => KeyLoadStatus::Locked,
        KeyLoadStatus::Missing => match legacy_fallback
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(k) => KeyLoadStatus::Found(k.to_string()),
            None => KeyLoadStatus::Missing,
        },
    }
}

fn locked_balance_snapshot(id: &str, name: &str, accent_color: &str, source_label: &str) -> ProviderSnapshot {
    ProviderSnapshot {
        id: id.to_string(),
        name: name.to_string(),
        kind: "api_balance".to_string(),
        status: "error".to_string(),
        badge: Some("LOCKED".to_string()),
        source_label: Some(source_label.to_string()),
        error: Some("Your login keyring is locked. Unlock it to sync this balance.".to_string()),
        description: None,
        accent_color: accent_color.to_string(),
        groups: Vec::new(),
        metrics: Vec::new(),
        daily_activity: Vec::new(),
        last_ok_at: None,
        token_usage: None,
        updated_at: Utc::now().to_rfc3339(),
    }
}

pub(crate) fn deepseek_snapshot_from_reading(
    result: &Result<ApiBalanceReading, String>,
) -> BalanceFetch {
    let now = Utc::now().to_rfc3339();
    match result {
        Ok(reading) => {
            let currency = reading
                .currency
                .clone()
                .unwrap_or_else(|| "USD".to_string());
            let sym = if currency.eq_ignore_ascii_case("CNY") {
                "¥"
            } else {
                "$"
            };
            let total = reading.remaining;
            let mut metrics = vec![ProviderMetric {
                label: "Balance".to_string(),
                value: format!("{}{:.2} {}", sym, total, currency),
            }];
            if let Some(topped) = reading.topped_up {
                metrics.push(ProviderMetric {
                    label: "Topped Up".to_string(),
                    value: format!("{}{:.2}", sym, topped),
                });
            }
            if let Some(granted) = reading.granted {
                metrics.push(ProviderMetric {
                    label: "Granted".to_string(),
                    value: format!("{}{:.2}", sym, granted),
                });
            }
            metrics.push(ProviderMetric {
                label: "Status".to_string(),
                value: if reading.is_available.unwrap_or(total > 0.0) {
                    "Available".to_string()
                } else {
                    "Depleted".to_string()
                },
            });

            BalanceFetch {
                snapshot: ProviderSnapshot {
                    id: "deepseek-api".to_string(),
                    name: "DeepSeek API".to_string(),
                    kind: "api_balance".to_string(),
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
                            stale: false,
                            is_long_window: false,
                        }],
                    }],
                    metrics,
                    daily_activity: Vec::new(),
                    last_ok_at: None,
                    token_usage: None,
                    updated_at: now,
                },
                bare_balance: Some((format!("deepseek:{}", currency.to_ascii_uppercase()), total)),
            }
        }
        Err(err) => {
            let badge = if err.starts_with("HTTP ") {
                err.split(':').next().unwrap_or("HTTP ERR").to_string()
            } else if err.starts_with("Invalid JSON") || err.contains("Missing ") || err.contains("Invalid DeepSeek") {
                "PARSE ERR".to_string()
            } else {
                "OFFLINE".to_string()
            };
            BalanceFetch {
                snapshot: ProviderSnapshot {
                    id: "deepseek-api".to_string(),
                    name: "DeepSeek API".to_string(),
                    kind: "api_balance".to_string(),
                    status: "error".to_string(),
                    badge: Some(badge),
                    source_label: Some("Official DeepSeek balance API".to_string()),
                    error: Some(err.clone()),
                    description: None,
                    accent_color: "#3b82f6".to_string(),
                    groups: Vec::new(),
                    metrics: Vec::new(),
                    daily_activity: Vec::new(),
                    last_ok_at: None,
                    token_usage: None,
                    updated_at: now,
                },
                bare_balance: None,
            }
        }
    }
}

pub(crate) fn openrouter_snapshot_from_reading(
    result: &Result<ApiBalanceReading, String>,
) -> BalanceFetch {
    let now = Utc::now().to_rfc3339();
    match result {
        Ok(reading) => {
            let total_credits = reading.total.unwrap_or(0.0);
            let total_usage = reading.spent.unwrap_or(0.0);
            let remaining = reading.remaining;
            let frac = if total_credits > 0.0 {
                (remaining / total_credits).clamp(0.0, 1.0)
            } else {
                0.0
            };

            BalanceFetch {
                snapshot: ProviderSnapshot {
                    id: "openrouter-api".to_string(),
                    name: "OpenRouter".to_string(),
                    kind: "api_balance".to_string(),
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
                            stale: false,
                            is_long_window: false,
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
                },
                bare_balance: None,
            }
        }
        Err(err) => {
            let badge = if err.starts_with("HTTP ") {
                err.split(':').next().unwrap_or("HTTP ERR").to_string()
            } else if err.starts_with("Invalid JSON") || err.contains("Missing ") {
                "PARSE ERR".to_string()
            } else {
                "OFFLINE".to_string()
            };
            BalanceFetch {
                snapshot: ProviderSnapshot {
                    id: "openrouter-api".to_string(),
                    name: "OpenRouter".to_string(),
                    kind: "api_balance".to_string(),
                    status: "error".to_string(),
                    badge: Some(badge),
                    source_label: Some("Official OpenRouter `/credits` API".to_string()),
                    error: Some(err.clone()),
                    description: None,
                    accent_color: "#8b5cf6".to_string(),
                    groups: Vec::new(),
                    metrics: Vec::new(),
                    daily_activity: Vec::new(),
                    last_ok_at: None,
                    token_usage: None,
                    updated_at: now,
                },
                bare_balance: None,
            }
        }
    }
}

pub async fn fetch_optional_api_balances(
    settings: &AppSettings,
    skip_ids: &HashSet<String>,
) -> BalanceBatch {
    let fallback_ds = settings.deepseek_api_key.clone();
    let fallback_or = settings.openrouter_api_key.clone();

    let (ds_status, or_status) = tokio::task::spawn_blocking(move || {
        let ds = resolve_key_status(LIVE_DEEPSEEK_KEY_ID, fallback_ds.as_deref());
        let or = resolve_key_status(LIVE_OPENROUTER_KEY_ID, fallback_or.as_deref());
        (ds, or)
    })
    .await
    .unwrap_or((KeyLoadStatus::Missing, KeyLoadStatus::Missing));

    let mut configured_ids = HashSet::new();
    if ds_status != KeyLoadStatus::Missing {
        configured_ids.insert("deepseek-api".to_string());
    }
    if or_status != KeyLoadStatus::Missing {
        configured_ids.insert("openrouter-api".to_string());
    }

    let skip_ds = skip_ids.contains("deepseek-api");
    let skip_or = skip_ids.contains("openrouter-api");

    let deepseek_fut = async {
        if skip_ds {
            return None;
        }
        match ds_status {
            KeyLoadStatus::Found(key) => {
                let res = fetch_manual_api_balance("deepseek", &key).await;
                let fetch = deepseek_snapshot_from_reading(&res);
                Some((fetch, Some((("deepseek".to_string(), key), res))))
            }
            KeyLoadStatus::Locked => Some((
                BalanceFetch {
                    snapshot: locked_balance_snapshot(
                        "deepseek-api",
                        "DeepSeek API",
                        "#3b82f6",
                        "Official DeepSeek balance API",
                    ),
                    bare_balance: None,
                },
                None,
            )),
            KeyLoadStatus::Missing => None,
        }
    };

    let openrouter_fut = async {
        if skip_or {
            return None;
        }
        match or_status {
            KeyLoadStatus::Found(key) => {
                let res = fetch_manual_api_balance("openrouter", &key).await;
                let fetch = openrouter_snapshot_from_reading(&res);
                Some((fetch, Some((("openrouter".to_string(), key), res))))
            }
            KeyLoadStatus::Locked => Some((
                BalanceFetch {
                    snapshot: locked_balance_snapshot(
                        "openrouter-api",
                        "OpenRouter",
                        "#8b5cf6",
                        "Official OpenRouter `/credits` API",
                    ),
                    bare_balance: None,
                },
                None,
            )),
            KeyLoadStatus::Missing => None,
        }
    };

    let (ds, or) = tokio::join!(deepseek_fut, openrouter_fut);
    let mut fetches = Vec::new();
    let mut readings_by_key = HashMap::new();
    for item in [ds, or].into_iter().flatten() {
        fetches.push(item.0);
        if let Some((k, v)) = item.1 {
            readings_by_key.insert(k, v);
        }
    }

    BalanceBatch {
        fetches,
        configured_ids,
        readings_by_key,
    }
}

/// Fetches a single optional live API balance provider on demand (used by per-card Refresh / Retry).
pub async fn fetch_single_api_balance(
    provider_id: &str,
    settings: &AppSettings,
) -> Option<BalanceFetch> {
    let mut skip = HashSet::new();
    match provider_id {
        "deepseek-api" => {
            skip.insert("openrouter-api".to_string());
        }
        "openrouter-api" => {
            skip.insert("deepseek-api".to_string());
        }
        _ => return None,
    }
    fetch_optional_api_balances(settings, &skip)
        .await
        .fetches
        .into_iter()
        .next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deepseek_fetch(amount: f64) -> BalanceFetch {
        BalanceFetch {
            snapshot: ProviderSnapshot {
                id: "deepseek-api".to_string(),
                name: "DeepSeek API".to_string(),
                kind: "api_balance".to_string(),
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
                        stale: false,
                        is_long_window: false,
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

    #[test]
    fn unified_balance_snapshot_surfaces_parse_errors_consistently() {
        let err = Err("Missing total_credits in OpenRouter response".to_string());
        let or_fetch = openrouter_snapshot_from_reading(&err);
        assert_eq!(or_fetch.snapshot.status, "error");
        assert_eq!(or_fetch.snapshot.badge.as_deref(), Some("PARSE ERR"));

        let ds_err = Err("Invalid DeepSeek balance value: nope".to_string());
        let ds_fetch = deepseek_snapshot_from_reading(&ds_err);
        assert_eq!(ds_fetch.snapshot.status, "error");
        assert_eq!(ds_fetch.snapshot.badge.as_deref(), Some("PARSE ERR"));
    }
}
