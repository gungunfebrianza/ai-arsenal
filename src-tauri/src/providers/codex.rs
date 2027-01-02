use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{oneshot, Mutex, Notify};
use tokio::task::JoinHandle;

use crate::models::{
    AppSettings, CliDiagnostic, ProviderMetric, ProviderSnapshot, QuotaBucket, QuotaGroup,
};
use crate::providers::{
    build_cli_command, format_display_path, is_executable_file, resolve_cli_binary, user_home_dir,
    UsageProvider,
};

pub struct CodexProvider;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpcResponse {
    id: Option<Value>,
    method: Option<String>,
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
    #[serde(default)]
    used_percent: Option<f64>,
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

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;
type StderrTail = Arc<Mutex<VecDeque<String>>>;

const MAX_STDERR_LINES: usize = 6;

async fn format_stderr_hint(stderr_tail: &StderrTail) -> String {
    let guard = stderr_tail.lock().await;
    if guard.is_empty() {
        return String::new();
    }
    let joined: Vec<&str> = guard.iter().map(|s| s.as_str()).collect();
    format!(" ({})", joined.join(" | "))
}

/// Persistent `codex app-server --stdio` client with dedicated background stdout/stderr
/// reader tasks that continuously drain unsolicited notifications (preventing OS pipe
/// buffer stalls), capture recent stderr diagnostics, and route RPC responses by `id`.
struct PersistentCodexConn {
    binary: PathBuf,
    child: Child,
    stdin: ChildStdin,
    pending: PendingMap,
    stderr_tail: StderrTail,
    reader_task: JoinHandle<()>,
    stderr_task: JoinHandle<()>,
    next_id: u64,
}

impl PersistentCodexConn {
    async fn send_rpc(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let req_id = self.next_id;
        self.next_id += 1;

        let (tx, rx) = oneshot::channel();
        {
            let mut map = self.pending.lock().await;
            map.insert(req_id, tx);
        }

        let payload = serde_json::to_string(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": method,
            "params": params
        }))
        .map_err(|e| e.to_string())?;

        if let Err(e) = self.stdin.write_all(format!("{}\n", payload).as_bytes()).await {
            self.pending.lock().await.remove(&req_id);
            return Err(format!("Codex RPC write failed: {}", e));
        }
        if let Err(e) = self.stdin.flush().await {
            self.pending.lock().await.remove(&req_id);
            return Err(format!("Codex RPC flush failed: {}", e));
        }

        match rx.await {
            Ok(result) => result,
            Err(_) => {
                let hint = format_stderr_hint(&self.stderr_tail).await;
                Err(format!("Codex app-server stream closed unexpectedly{}", hint))
            }
        }
    }

    async fn close(mut self) {
        self.reader_task.abort();
        self.stderr_task.abort();
        let _ = self.child.kill().await;
    }

    fn close_sync(&mut self) {
        self.reader_task.abort();
        self.stderr_task.abort();
        let _ = self.child.start_kill();
    }
}

impl Drop for PersistentCodexConn {
    fn drop(&mut self) {
        self.reader_task.abort();
        self.stderr_task.abort();
        let _ = self.child.start_kill();
    }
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
        if let Some(conn) = guard.take() {
            conn.close().await;
        }
    }
}

pub fn shutdown_codex_client_sync() {
    if let Some(lock) = CODEX_CONN.get() {
        for _ in 0..10 {
            if let Ok(mut guard) = lock.try_lock() {
                if let Some(mut conn) = guard.take() {
                    conn.close_sync();
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn resolve_codex_binary(settings: &AppSettings) -> PathBuf {
    let mut candidates = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                PathBuf::from(&local_app_data)
                    .join("Programs")
                    .join("OpenAI")
                    .join("Codex")
                    .join("bin")
                    .join("codex.exe"),
            );
        }
        if let Some(home) = user_home_dir() {
            candidates.push(home.join(".local").join("bin").join("codex.exe"));
            candidates.push(home.join(".bun").join("bin").join("codex.exe"));
            candidates.push(home.join("scoop").join("shims").join("codex.exe"));
        }
        if let Ok(app_data) = std::env::var("APPDATA") {
            candidates.push(PathBuf::from(app_data).join("npm").join("codex.cmd"));
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = user_home_dir() {
            candidates.push(home.join(".local").join("bin").join("codex"));
            candidates.push(
                home.join(".codex")
                    .join("packages")
                    .join("standalone")
                    .join("current")
                    .join("bin")
                    .join("codex"),
            );
            candidates.push(home.join(".npm-global").join("bin").join("codex"));
            candidates.push(home.join(".bun").join("bin").join("codex"));
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin/codex"));
        candidates.push(PathBuf::from("/usr/local/bin/codex"));
        #[cfg(target_os = "macos")]
        candidates.push(PathBuf::from("/Applications/Codex.app/Contents/Resources/codex"));
    }

    resolve_cli_binary(
        settings.codex_path_override.as_deref(),
        "codex",
        &candidates,
    )
}

pub fn detect_codex_diagnostic(settings: &AppSettings) -> CliDiagnostic {
    let bin = resolve_codex_binary(settings);
    let found = is_executable_file(&bin);
    CliDiagnostic {
        id: "codex".to_string(),
        label: "OpenAI Codex CLI (codex)".to_string(),
        found,
        resolved_path: found.then(|| format_display_path(&bin)),
    }
}

async fn connect_codex(binary: &std::path::Path) -> Result<PersistentCodexConn, String> {
    let mut cmd = build_cli_command(binary, ["app-server", "--stdio"]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "Unable to start `{}` ({}). Ensure Codex CLI is installed.",
            binary.display(),
            e
        )
    })?;

    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Failed to open Codex stdin".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to open Codex stdout".to_string())?;
    let stderr = child.stderr.take();

    let stderr_tail: StderrTail = Arc::new(Mutex::new(VecDeque::with_capacity(MAX_STDERR_LINES)));
    let stderr_finished = Arc::new(AtomicBool::new(false));
    let stderr_done = Arc::new(Notify::new());

    let stderr_for_reader = stderr_tail.clone();
    let stderr_finished_writer = stderr_finished.clone();
    let stderr_done_writer = stderr_done.clone();
    let stderr_task = tokio::spawn(async move {
        if let Some(stderr) = stderr {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let clipped: String = trimmed.chars().take(240).collect();
                let mut guard = stderr_for_reader.lock().await;
                if guard.len() >= MAX_STDERR_LINES {
                    guard.pop_front();
                }
                guard.push_back(clipped);
            }
        }
        stderr_finished_writer.store(true, Ordering::Release);
        stderr_done_writer.notify_waiters();
    });

    let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
    let pending_for_reader = pending.clone();
    let stderr_for_eof = stderr_tail.clone();
    let stderr_finished_eof = stderr_finished.clone();
    let stderr_done_eof = stderr_done.clone();

    // Continuously drain stdout in background so server notifications never fill the OS pipe
    let reader_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<RpcResponse>(trimmed) else {
                continue;
            };
            if let Some((id_num, outcome)) = extract_rpc_response_outcome(msg) {
                let sender = pending_for_reader.lock().await.remove(&id_num);
                if let Some(tx) = sender {
                    let _ = tx.send(outcome);
                }
            }
        }
        // Stream EOF: wait briefly for stderr_task to flush any crash message before failing RPCs
        let notified = stderr_done_eof.notified();
        if !stderr_finished_eof.load(Ordering::Acquire) {
            let _ = tokio::time::timeout(Duration::from_millis(100), notified).await;
        }
        let hint = format_stderr_hint(&stderr_for_eof).await;
        let err_msg = format!("Codex app-server closed{}", hint);
        let mut map = pending_for_reader.lock().await;
        for (_, tx) in map.drain() {
            let _ = tx.send(Err(err_msg.clone()));
        }
    });

    let mut conn = PersistentCodexConn {
        binary: binary.to_path_buf(),
        child,
        stdin,
        pending,
        stderr_tail,
        reader_task,
        stderr_task,
        next_id: 1,
    };

    let init_res = conn
        .send_rpc(
            "initialize",
            json!({
                "clientInfo": {
                    "name": "ai-arsenal",
                    "title": "AI Arsenal",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )
        .await;

    if let Err(e) = init_res {
        conn.close().await;
        return Err(format!("Codex initialize failed: {}", e));
    }

    let initialized_notif =
        serde_json::to_string(&json!({ "jsonrpc": "2.0", "method": "initialized" }))
            .map_err(|e| e.to_string())?;
    if let Err(e) = conn
        .stdin
        .write_all(format!("{}\n", initialized_notif).as_bytes())
        .await
    {
        conn.close().await;
        return Err(e.to_string());
    }
    let _ = conn.stdin.flush().await;

    Ok(conn)
}

async fn read_rate_limits_over_conn(
    conn: &mut PersistentCodexConn,
) -> Result<RateLimitsResponse, String> {
    let val = conn.send_rpc("account/rateLimits/read", json!({})).await?;
    serde_json::from_value::<RateLimitsResponse>(val)
        .map_err(|e| format!("Failed to parse Codex rateLimits: {}", e))
}

async fn query_codex_rpc(binary: &PathBuf) -> Result<RateLimitsResponse, String> {
    let mut guard = codex_conn_lock().lock().await;

    if let Some(ref conn) = *guard {
        if conn.binary != *binary {
            if let Some(old) = guard.take() {
                old.close().await;
            }
        }
    }

    if let Some(ref mut conn) = *guard {
        match read_rate_limits_over_conn(conn).await {
            Ok(res) => return Ok(res),
            Err(_) => {
                if let Some(old) = guard.take() {
                    old.close().await;
                }
            }
        }
    }

    let mut fresh = connect_codex(binary).await?;
    let res = read_rate_limits_over_conn(&mut fresh).await;
    if res.is_ok() {
        *guard = Some(fresh);
    } else {
        fresh.close().await;
    }
    res
}

fn epoch_to_rfc3339(ts: Option<i64>) -> Option<String> {
    ts.and_then(|secs| DateTime::<Utc>::from_timestamp(secs, 0))
        .map(|dt| dt.to_rfc3339())
}

fn extract_rpc_response_outcome(msg: RpcResponse) -> Option<(u64, Result<Value, String>)> {
    // Server-initiated requests carry both `id` and `method`; never treat them as responses.
    if msg.method.is_some() {
        return None;
    }
    let id_num = msg.id.and_then(|v| v.as_u64())?;
    let outcome = if let Some(err) = msg.error {
        Err(format!("Codex RPC error: {}", err))
    } else if let Some(res) = msg.result {
        Ok(res)
    } else {
        Err("Codex returned empty RPC payload".to_string())
    };
    Some((id_num, outcome))
}

fn window_meta(mins: Option<i64>, fallback_window: &str, fallback_name: &str) -> (String, String) {
    match mins {
        Some(m) if m >= 9000 => ("weekly".to_string(), "Weekly Limit Remaining".to_string()),
        Some(m) if (285..=315).contains(&m) => {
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
        let reading = primary
            .used_percent
            .filter(|v| v.is_finite())
            .map(|u| (1.0 - (u / 100.0)).clamp(0.0, 1.0));
        let is_long_window = QuotaBucket::classify_long_window(&win, &name);
        buckets.push(QuotaBucket {
            id: format!("{}-{}", slug, win),
            name,
            description: None,
            window: win,
            remaining_fraction: reading.unwrap_or(0.0),
            reset_time: epoch_to_rfc3339(primary.resets_at),
            expired: false,
            unknown: reading.is_none(),
            stale: false,
            is_long_window,
        });
    }

    if let Some(ref secondary) = snap.secondary {
        let (win, name) = window_meta(
            secondary.window_duration_mins,
            "weekly",
            "Weekly Limit Remaining",
        );
        let reading = secondary
            .used_percent
            .filter(|v| v.is_finite())
            .map(|u| (1.0 - (u / 100.0)).clamp(0.0, 1.0));
        let is_long_window = QuotaBucket::classify_long_window(&win, &name);
        buckets.push(QuotaBucket {
            id: format!("{}-{}", slug, win),
            name,
            description: None,
            window: win,
            remaining_fraction: reading.unwrap_or(0.0),
            reset_time: epoch_to_rfc3339(secondary.resets_at),
            expired: false,
            unknown: reading.is_none(),
            stale: false,
            is_long_window,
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
                source_label: Some("Persistent codex app-server RPC".to_string()),
                error: Some(err),
                description: None,
                accent_color: "#06b6d4".to_string(),
                groups: Vec::new(),
                metrics: Vec::new(),
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: now,
            };
        }
        Err(_) => {
            shutdown_codex_client().await;
            return ProviderSnapshot {
                id: "codex".to_string(),
                name: "OpenAI Codex".to_string(),
                kind: "live".to_string(),
                status: "error".to_string(),
                badge: Some("TIMEOUT".to_string()),
                source_label: Some("Persistent codex app-server RPC".to_string()),
                error: Some("Timed out waiting for Codex app-server (12s).".to_string()),
                description: None,
                accent_color: "#06b6d4".to_string(),
                groups: Vec::new(),
                metrics: Vec::new(),
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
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
        source_label: Some("Persistent codex app-server RPC".to_string()),
        error: None,
        description: None,
        accent_color: "#06b6d4".to_string(),
        groups,
        metrics,
        daily_activity: Vec::new(),
        last_ok_at: None,
        token_usage: None,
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

    #[test]
    fn float_and_null_used_percent_do_not_fail_payload() {
        let fixture = r#"{
            "rateLimits": {
                "limitId": "codex",
                "primary": { "usedPercent": 12.5, "windowDurationMins": 300 },
                "secondary": { "usedPercent": null, "windowDurationMins": 10080 }
            }
        }"#;
        let parsed: RateLimitsResponse = serde_json::from_str(fixture).unwrap();
        let grp = snapshot_to_group("codex", &parsed.rate_limits.unwrap());
        assert_eq!(grp.buckets.len(), 2);
        assert!(!grp.buckets[0].unknown);
        assert!((grp.buckets[0].remaining_fraction - 0.875).abs() < 0.001);
        assert!(grp.buckets[1].unknown);
        assert!(!grp.buckets[1].has_reading());
    }

    #[test]
    fn window_meta_distinguishes_4h_5h_6h_weekly_and_minutes() {
        assert_eq!(window_meta(Some(240), "5h", "x").0, "4h");
        assert_eq!(window_meta(Some(300), "5h", "x").0, "5h");
        assert_eq!(window_meta(Some(360), "5h", "x").0, "6h");
        assert_eq!(window_meta(Some(10080), "weekly", "x").0, "weekly");
        assert_eq!(window_meta(Some(45), "5h", "x").0, "45m");
        assert_eq!(window_meta(None, "5h", "fallback").0, "5h");
    }

    #[test]
    fn rpc_response_routing_ignores_server_requests_with_method() {
        let req: RpcResponse =
            serde_json::from_str(r#"{"id": 1, "method": "server/ping", "params": {}}"#).unwrap();
        assert!(extract_rpc_response_outcome(req).is_none());

        let ok: RpcResponse = serde_json::from_str(r#"{"id": 2, "result": {"ok": true}}"#).unwrap();
        let (id, outcome) = extract_rpc_response_outcome(ok).unwrap();
        assert_eq!(id, 2);
        assert!(outcome.is_ok());

        let err: RpcResponse = serde_json::from_str(r#"{"id": 3, "error": {"code": -1}}"#).unwrap();
        let (id, outcome) = extract_rpc_response_outcome(err).unwrap();
        assert_eq!(id, 3);
        assert!(outcome.is_err());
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
