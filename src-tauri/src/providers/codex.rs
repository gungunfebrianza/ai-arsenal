use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

use crate::models::{AppSettings, ProviderMetric, ProviderSnapshot, QuotaBucket, QuotaGroup};
use crate::providers::UsageProvider;

pub struct CodexProvider;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpcResponse {
    id: Option<Value>,
    result: Option<Value>,
    error: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateLimitsResponse {
    rate_limits: Option<RateLimitSnapshot>,
    rate_limits_by_limit_id: Option<HashMap<String, RateLimitSnapshot>>,
    ordinary_usage_allowed: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateLimitSnapshot {
    limit_id: Option<String>,
    limit_name: Option<String>,
    plan_type: Option<String>,
    primary: Option<RateLimitWindow>,
    secondary: Option<RateLimitWindow>,
    credits: Option<CreditsSnapshot>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateLimitWindow {
    used_percent: i32,
    window_duration_mins: Option<i64>,
    resets_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreditsSnapshot {
    has_credits: bool,
    unlimited: bool,
    balance: Option<String>,
}

/// Persistent `codex app-server --stdio` client reused across polls (<50ms per read)
/// instead of cold-spawning a new process every minute. Automatically reconnects on EOF/error.
struct PersistentCodexConn {
    binary: PathBuf,
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    next_id: u64,
}

static CODEX_CONN: OnceLock<Mutex<Option<PersistentCodexConn>>> = OnceLock::new();

fn codex_conn_lock() -> &'static Mutex<Option<PersistentCodexConn>> {
    CODEX_CONN.get_or_init(|| Mutex::new(None))
}

/// Cleanly terminates any persistent `codex app-server` child process before app exit
/// so no orphan background process survives `app.exit(0)`.
pub async fn shutdown_codex_client() {
    if let Some(lock) = CODEX_CONN.get() {
        let mut guard = lock.lock().await;
        if let Some(mut conn) = guard.take() {
            let _ = conn.child.kill().await;
        }
    }
}

pub fn shutdown_codex_client_sync() {
    if let Some(lock) = CODEX_CONN.get() {
        if let Ok(mut guard) = lock.try_lock() {
            if let Some(mut conn) = guard.take() {
                let _ = conn.child.start_kill();
            }
        }
    }
}

fn resolve_codex_binary(settings: &AppSettings) -> PathBuf {
    if let Some(ref custom) = settings.codex_path_override {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let candidate = PathBuf::from(&local_app_data)
            .join("Programs")
            .join("OpenAI")
            .join("Codex")
            .join("bin")
            .join("codex.exe");
        if candidate.exists() {
            return candidate;
        }
    }

    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let candidate = PathBuf::from(&user_profile)
            .join(".local")
            .join("bin")
            .join("codex.exe");
        if candidate.exists() {
            return candidate;
        }
    }

    PathBuf::from("codex")
}

async fn connect_codex(binary: &PathBuf) -> Result<PersistentCodexConn, String> {
    let mut cmd = Command::new(binary);
    cmd.args(["app-server", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "Unable to start `{}` ({}). Ensure Codex CLI is installed.",
            binary.display(),
            e
        )
    })?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Failed to open Codex stdin".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to open Codex stdout".to_string())?;

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "clientInfo": {
                "name": "ai-arsenal",
                "title": "AI Arsenal",
                "version": "0.1.0"
            }
        }
    });
    let mut line_bytes = serde_json::to_vec(&init_req).map_err(|e| e.to_string())?;
    line_bytes.push(b'\n');
    stdin
        .write_all(&line_bytes)
        .await
        .map_err(|e| format!("Failed to write initialize request: {}", e))?;
    stdin.flush().await.map_err(|e| e.to_string())?;

    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<RpcResponse>(trimmed) else {
            continue;
        };
        if msg.id == Some(json!(1)) {
            if let Some(err) = msg.error {
                return Err(format!("Codex initialize failed: {}", err));
            }
            let initialized_notif =
                serde_json::to_string(&json!({ "jsonrpc": "2.0", "method": "initialized" }))
                    .map_err(|e| e.to_string())?;
            stdin
                .write_all(format!("{}\n", initialized_notif).as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            stdin.flush().await.map_err(|e| e.to_string())?;

            return Ok(PersistentCodexConn {
                binary: binary.clone(),
                child,
                stdin,
                lines,
                next_id: 2,
            });
        }
    }

    Err("Codex app-server closed during initialize. Try `codex login`.".to_string())
}

async fn read_rate_limits_over_conn(
    conn: &mut PersistentCodexConn,
) -> Result<RateLimitsResponse, String> {
    let req_id = conn.next_id;
    conn.next_id += 1;

    let rate_req = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "method": "account/rateLimits/read",
        "params": {}
    }))
    .map_err(|e| e.to_string())?;

    conn.stdin
        .write_all(format!("{}\n", rate_req).as_bytes())
        .await
        .map_err(|e| format!("Codex RPC write failed: {}", e))?;
    conn.stdin.flush().await.map_err(|e| e.to_string())?;

    while let Ok(Some(line)) = conn.lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<RpcResponse>(trimmed) else {
            continue;
        };
        if msg.id == Some(json!(req_id)) {
            if let Some(err) = msg.error {
                return Err(format!("Codex rateLimits error: {}", err));
            }
            let result_val = msg
                .result
                .ok_or_else(|| "Codex returned empty rateLimits payload".to_string())?;
            return serde_json::from_value::<RateLimitsResponse>(result_val)
                .map_err(|e| format!("Failed to parse Codex rateLimits: {}", e));
        }
    }

    Err("Codex app-server stream closed unexpectedly".to_string())
}

async fn query_codex_rpc(binary: &PathBuf) -> Result<RateLimitsResponse, String> {
    let mut guard = codex_conn_lock().lock().await;

    // Drop cached connection if binary path changed
    if let Some(ref conn) = *guard {
        if conn.binary != *binary {
            *guard = None;
        }
    }

    // Try existing persistent connection first
    if let Some(ref mut conn) = *guard {
        match read_rate_limits_over_conn(conn).await {
            Ok(res) => return Ok(res),
            Err(_) => {
                // Connection died — drop and reconnect cleanly once
                *guard = None;
            }
        }
    }

    let mut fresh = connect_codex(binary).await?;
    let res = read_rate_limits_over_conn(&mut fresh).await;
    if res.is_ok() {
        *guard = Some(fresh);
    }
    res
}

fn epoch_to_rfc3339(ts: Option<i64>) -> Option<String> {
    ts.and_then(|secs| DateTime::<Utc>::from_timestamp(secs, 0))
        .map(|dt| dt.to_rfc3339())
}

fn window_meta(mins: Option<i64>, fallback_window: &str, fallback_name: &str) -> (String, String) {
    match mins {
        Some(m) if m >= 9000 => ("weekly".to_string(), "Weekly Limit Remaining".to_string()),
        Some(m) if (240..=360).contains(&m) => {
            ("5h".to_string(), "Five Hour Limit Remaining".to_string())
        }
        Some(m) if m > 0 && m % 60 == 0 => {
            let h = m / 60;
            (format!("{}h", h), format!("{}-Hour Limit Remaining", h))
        }
        Some(m) if m > 0 => (format!("{}m", m), format!("{}-Min Limit Remaining", m)),
        _ => (fallback_window.to_string(), fallback_name.to_string()),
    }
}

fn format_plan_label(plan: &str) -> String {
    match plan.to_lowercase().as_str() {
        "plus" => "ChatGPT Plus".to_string(),
        "pro" => "ChatGPT Pro".to_string(),
        "promax" => "ChatGPT Pro Max".to_string(),
        "prolite" => "ChatGPT Pro Lite".to_string(),
        "team" => "Team".to_string(),
        "business" => "Business".to_string(),
        "enterprise" => "Enterprise".to_string(),
        "free" => "Free".to_string(),
        other => other.to_uppercase(),
    }
}

fn snapshot_to_group(key: &str, snap: &RateLimitSnapshot) -> QuotaGroup {
    let mut buckets = Vec::new();
    let slug = snap
        .limit_id
        .as_deref()
        .unwrap_or(key)
        .to_lowercase()
        .replace(|c: char| !c.is_ascii_alphanumeric(), "-");

    if let Some(ref primary) = snap.primary {
        let (win, name) = window_meta(
            primary.window_duration_mins,
            "5h",
            "Five Hour Limit Remaining",
        );
        let rem = (1.0 - (primary.used_percent as f64 / 100.0)).clamp(0.0, 1.0);
        buckets.push(QuotaBucket {
            id: format!("{}-{}", slug, win),
            name,
            description: None,
            window: win,
            remaining_fraction: rem,
            reset_time: epoch_to_rfc3339(primary.resets_at),
            expired: false,
        });
    }

    if let Some(ref secondary) = snap.secondary {
        let (win, name) = window_meta(
            secondary.window_duration_mins,
            "weekly",
            "Weekly Limit Remaining",
        );
        let rem = (1.0 - (secondary.used_percent as f64 / 100.0)).clamp(0.0, 1.0);
        buckets.push(QuotaBucket {
            id: format!("{}-{}", slug, win),
            name,
            description: None,
            window: win,
            remaining_fraction: rem,
            reset_time: epoch_to_rfc3339(secondary.resets_at),
            expired: false,
        });
    }

    let group_name = snap
        .limit_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if slug == "codex" {
                "Codex Quota".to_string()
            } else {
                format!("Codex ({})", key)
            }
        });

    let plan_desc = snap
        .plan_type
        .as_deref()
        .map(|p| format!("Plan: {}", format_plan_label(p)));

    QuotaGroup {
        id: format!("codex-group-{}", slug),
        name: group_name,
        description: plan_desc,
        buckets,
    }
}

async fn fetch_codex(settings: &AppSettings) -> ProviderSnapshot {
    let now = Utc::now().to_rfc3339();
    let binary = resolve_codex_binary(settings);

    let result = tokio::time::timeout(Duration::from_secs(12), query_codex_rpc(&binary)).await;

    let data = match result {
        Ok(Ok(parsed)) => parsed,
        Ok(Err(err)) => {
            return ProviderSnapshot {
                id: "codex".to_string(),
                name: "OpenAI Codex".to_string(),
                kind: "live".to_string(),
                status: "error".to_string(),
                badge: Some("OFFLINE".to_string()),
                source_label: Some("Official `codex app-server` RPC".to_string()),
                error: Some(err),
                description: None,
                accent_color: "#06b6d4".to_string(),
                groups: Vec::new(),
                metrics: Vec::new(),
                updated_at: now,
            };
        }
        Err(_) => {
            // Clear stalled connection on timeout
            *codex_conn_lock().lock().await = None;
            return ProviderSnapshot {
                id: "codex".to_string(),
                name: "OpenAI Codex".to_string(),
                kind: "live".to_string(),
                status: "error".to_string(),
                badge: Some("TIMEOUT".to_string()),
                source_label: Some("Official `codex app-server` RPC".to_string()),
                error: Some("Timed out waiting for Codex app-server (12s).".to_string()),
                description: None,
                accent_color: "#06b6d4".to_string(),
                groups: Vec::new(),
                metrics: Vec::new(),
                updated_at: now,
            };
        }
    };

    let mut groups: Vec<QuotaGroup> = Vec::new();
    let mut plan_label: Option<String> = None;
    let mut credits_label: Option<String> = None;

    if let Some(ref by_id) = data.rate_limits_by_limit_id {
        let mut keys: Vec<&String> = by_id.keys().collect();
        keys.sort();
        for k in keys {
            if let Some(snap) = by_id.get(k) {
                if plan_label.is_none() {
                    plan_label = snap.plan_type.as_deref().map(format_plan_label);
                }
                if credits_label.is_none() {
                    if let Some(ref c) = snap.credits {
                        if c.unlimited {
                            credits_label = Some("Unlimited".to_string());
                        } else if c.has_credits {
                            credits_label = c.balance.clone();
                        }
                    }
                }
                let grp = snapshot_to_group(k, snap);
                if !grp.buckets.is_empty() {
                    groups.push(grp);
                }
            }
        }
    }

    if groups.is_empty() {
        if let Some(ref snap) = data.rate_limits {
            plan_label = snap.plan_type.as_deref().map(format_plan_label);
            if let Some(ref c) = snap.credits {
                if c.unlimited {
                    credits_label = Some("Unlimited".to_string());
                } else if c.has_credits {
                    credits_label = c.balance.clone();
                }
            }
            let grp = snapshot_to_group("codex", snap);
            if !grp.buckets.is_empty() {
                groups.push(grp);
            }
        }
    }

    let mut metrics = Vec::new();
    if let Some(ref plan) = plan_label {
        metrics.push(ProviderMetric {
            label: "Plan".to_string(),
            value: plan.clone(),
        });
    }
    if let Some(credits) = credits_label {
        metrics.push(ProviderMetric {
            label: "Credits".to_string(),
            value: credits,
        });
    }
    if let Some(allowed) = data.ordinary_usage_allowed {
        metrics.push(ProviderMetric {
            label: "Access".to_string(),
            value: if allowed {
                "Active".to_string()
            } else {
                "Paused".to_string()
            },
        });
    }

    ProviderSnapshot {
        id: "codex".to_string(),
        name: "OpenAI Codex".to_string(),
        kind: "live".to_string(),
        status: "ok".to_string(),
        badge: Some(
            plan_label
                .as_deref()
                .map(|p| p.to_uppercase())
                .unwrap_or_else(|| "LIVE RPC".to_string()),
        ),
        source_label: Some("Persistent `codex app-server` RPC".to_string()),
        error: None,
        description: None,
        accent_color: "#06b6d4".to_string(),
        groups,
        metrics,
        updated_at: now,
    }
}

impl UsageProvider for CodexProvider {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn fetch<'a>(
        &'a self,
        settings: &'a AppSettings,
    ) -> Pin<Box<dyn Future<Output = ProviderSnapshot> + Send + 'a>> {
        Box::pin(fetch_codex(settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codex_rate_limits_fixture() {
        let fixture = r#"{
            "ordinaryUsageAllowed": true,
            "rateLimits": {
                "limitId": "codex",
                "planType": "plus",
                "primary": { "usedPercent": 15, "windowDurationMins": 300, "resetsAt": 1800000000 },
                "secondary": { "usedPercent": 45, "windowDurationMins": 10080, "resetsAt": 1800500000 }
            }
        }"#;
        let parsed: RateLimitsResponse = serde_json::from_str(fixture).unwrap();
        let snap = parsed.rate_limits.unwrap();
        let grp = snapshot_to_group("codex", &snap);
        assert_eq!(grp.buckets.len(), 2);
        assert_eq!(grp.buckets[0].id, "codex-5h");
        assert!((grp.buckets[0].remaining_fraction - 0.85).abs() < 0.001);
        assert_eq!(grp.buckets[1].id, "codex-weekly");
        assert!((grp.buckets[1].remaining_fraction - 0.55).abs() < 0.001);
    }

    #[tokio::test]
    #[ignore = "Requires local Codex CLI login; run with cargo test -- --ignored"]
    async fn live_codex_rpc_fetch_returns_snapshot() {
        let snap1 = fetch_codex(&AppSettings::default()).await;
        assert_eq!(snap1.id, "codex");
        assert_eq!(
            snap1.status, "ok",
            "Expected Codex ok status, got error: {:?}",
            snap1.error
        );
        assert!(!snap1.groups.is_empty(), "Expected Codex quota groups");

        let snap2 = fetch_codex(&AppSettings::default()).await;
        assert_eq!(snap2.status, "ok");
        shutdown_codex_client().await;
    }
}
