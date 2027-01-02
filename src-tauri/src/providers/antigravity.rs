use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use chrono::Utc;
use serde::Deserialize;
use crate::models::{AppSettings, CliDiagnostic, ProviderSnapshot, QuotaBucket, QuotaGroup};
use crate::providers::{
    build_cli_command, format_display_path, is_executable_file, resolve_cli_binary, user_home_dir,
    UsageProvider,
};

pub struct AntigravityProvider;

#[derive(Debug, Deserialize)]
struct AgyUsageResponse {
    status: Option<String>,
    response: Option<String>,
    command: Option<AgyCommand>,
}

#[derive(Debug, Deserialize)]
struct AgyCommand {
    data: Option<AgyUsageData>,
}

#[derive(Debug, Deserialize)]
struct AgyUsageData {
    description: Option<String>,
    groups: Option<Vec<AgyUsageGroup>>,
}

#[derive(Debug, Deserialize)]
struct AgyUsageGroup {
    name: String,
    description: Option<String>,
    buckets: Option<Vec<AgyUsageBucket>>,
}

#[derive(Debug, Deserialize)]
struct AgyUsageBucket {
    id: String,
    name: String,
    description: Option<String>,
    window: Option<String>,
    remaining_fraction: Option<f64>,
    reset_time: Option<String>,
}

fn resolve_agy_binary(settings: &AppSettings) -> PathBuf {
    let mut candidates = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                PathBuf::from(&local_app_data)
                    .join("agy")
                    .join("bin")
                    .join("agy.exe"),
            );
        }
        if let Some(home) = user_home_dir() {
            candidates.push(
                home.join(".gemini")
                    .join("antigravity-cli")
                    .join("bin")
                    .join("agy.exe"),
            );
            candidates.push(home.join(".local").join("bin").join("agy.exe"));
        }
        if let Ok(app_data) = std::env::var("APPDATA") {
            candidates.push(PathBuf::from(app_data).join("npm").join("agy.cmd"));
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = user_home_dir() {
            candidates.push(
                home.join(".gemini")
                    .join("antigravity-cli")
                    .join("bin")
                    .join("agy"),
            );
            candidates.push(home.join(".local").join("bin").join("agy"));
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin/agy"));
        candidates.push(PathBuf::from("/usr/local/bin/agy"));
    }

    resolve_cli_binary(settings.agy_path_override.as_deref(), "agy", &candidates)
}

pub fn detect_agy_diagnostic(settings: &AppSettings) -> CliDiagnostic {
    let bin = resolve_agy_binary(settings);
    let found = is_executable_file(&bin);
    CliDiagnostic {
        id: "antigravity".to_string(),
        label: "Antigravity CLI (agy)".to_string(),
        found,
        resolved_path: found.then(|| format_display_path(&bin)),
    }
}

fn slugify(input: &str) -> String {
    input
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// Converts one reported limit. A missing or invalid number becomes "unknown", never 0%.
fn bucket_from_raw(raw: AgyUsageBucket) -> QuotaBucket {
    let reading = raw.remaining_fraction.filter(|f| f.is_finite());
    let window = raw.window.unwrap_or_else(|| "custom".to_string());
    let is_long_window = QuotaBucket::classify_long_window(&window, &raw.name);
    QuotaBucket {
        id: raw.id,
        name: raw.name,
        description: raw.description,
        window,
        remaining_fraction: reading.unwrap_or(0.0).clamp(0.0, 1.0),
        reset_time: raw.reset_time.filter(|s| !s.trim().is_empty()),
        expired: false,
        unknown: reading.is_none(),
        stale: false,
        is_long_window,
    }
}

fn parse_tsv_fallback(tsv: &str) -> Vec<QuotaGroup> {
    let mut groups: Vec<QuotaGroup> = Vec::new();
    for line in tsv.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let group_name = parts[0].trim().to_string();
        let bucket_name = parts[1].trim().to_string();
        let pct_str = parts[2].trim().trim_end_matches('%');
        let reading = pct_str
            .parse::<f64>()
            .ok()
            .filter(|p| p.is_finite())
            .map(|p| (p / 100.0).clamp(0.0, 1.0));
        let reset_time = parts
            .get(3)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let lower_name = bucket_name.to_lowercase();
        let window = if lower_name.contains("five")
            || lower_name.contains("5h")
            || lower_name.contains("5-hour")
            || lower_name.contains("5 hour")
        {
            "5h".to_string()
        } else if lower_name.contains("week") {
            "weekly".to_string()
        } else {
            "custom".to_string()
        };

        let is_long_window = QuotaBucket::classify_long_window(&window, &bucket_name);
        let bucket = QuotaBucket {
            id: format!("{}-{}", slugify(&group_name), window),
            name: bucket_name,
            description: None,
            window,
            remaining_fraction: reading.unwrap_or(0.0),
            reset_time,
            expired: false,
            unknown: reading.is_none(),
            stale: false,
            is_long_window,
        };

        if let Some(existing) = groups.iter_mut().find(|g| g.name == group_name) {
            existing.buckets.push(bucket);
        } else {
            groups.push(QuotaGroup {
                id: slugify(&group_name),
                name: group_name,
                description: None,
                buckets: vec![bucket],
            });
        }
    }
    groups
}

async fn fetch_antigravity(settings: &AppSettings) -> ProviderSnapshot {
    let now = Utc::now().to_rfc3339();
    let binary = resolve_agy_binary(settings);

    let mut cmd = build_cli_command(&binary, ["usage", "--json"]);
    cmd.kill_on_drop(true);

    let output_result = tokio::time::timeout(Duration::from_secs(15), cmd.output()).await;

    let output = match output_result {
        Ok(Ok(out)) => out,
        Ok(Err(err)) => {
            return ProviderSnapshot {
                id: "antigravity".to_string(),
                name: "Antigravity".to_string(),
                kind: "live".to_string(),
                status: "error".to_string(),
                badge: Some("OFFLINE".to_string()),
                source_label: Some("Official agy usage CLI".to_string()),
                error: Some(format!(
                    "Unable to run `{}` ({}). Ensure Antigravity CLI is installed or set its path in Settings.",
                    binary.display(),
                    err
                )),
                description: None,
                accent_color: "#10b981".to_string(),
                groups: Vec::new(),
                metrics: Vec::new(),
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: now,
            };
        }
        Err(_) => {
            return ProviderSnapshot {
                id: "antigravity".to_string(),
                name: "Antigravity".to_string(),
                kind: "live".to_string(),
                status: "error".to_string(),
                badge: Some("TIMEOUT".to_string()),
                source_label: Some("Official agy usage CLI".to_string()),
                error: Some("Timed out waiting for `agy usage --json` (15s).".to_string()),
                description: None,
                accent_color: "#10b981".to_string(),
                groups: Vec::new(),
                metrics: Vec::new(),
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: now,
            };
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() {
        let msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("`agy usage --json` exited with status {}", output.status)
        };
        return ProviderSnapshot {
            id: "antigravity".to_string(),
            name: "Antigravity".to_string(),
            kind: "live".to_string(),
            status: "error".to_string(),
            badge: Some("ERROR".to_string()),
            source_label: Some("Official `agy usage` CLI".to_string()),
            error: Some(msg),
            description: None,
            accent_color: "#10b981".to_string(),
            groups: Vec::new(),
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
            updated_at: now,
        };
    }

    // Extract JSON line (in case CLI prints any prefix warning)
    let json_slice = stdout
        .find('{')
        .map(|idx| &stdout[idx..])
        .unwrap_or(&stdout);

    match serde_json::from_str::<AgyUsageResponse>(json_slice) {
        Ok(parsed) => {
            if let Some(status) = &parsed.status {
                if status != "SUCCESS" {
                    return ProviderSnapshot {
                        id: "antigravity".to_string(),
                        name: "Antigravity".to_string(),
                        kind: "live".to_string(),
                        status: "error".to_string(),
                        badge: Some("ERROR".to_string()),
                        source_label: Some("Official agy usage CLI".to_string()),
                        error: Some(format!("Antigravity returned status: {}", status)),
                        description: None,
                        accent_color: "#10b981".to_string(),
                        groups: Vec::new(),
                        metrics: Vec::new(),
                        daily_activity: Vec::new(),
                        last_ok_at: None,
                        token_usage: None,
                        updated_at: now,
                    };
                }
            }

            let mut description = None;
            let mut groups: Vec<QuotaGroup> = Vec::new();

            if let Some(cmd_data) = parsed.command.and_then(|c| c.data) {
                description = cmd_data.description;
                if let Some(raw_groups) = cmd_data.groups {
                    for rg in raw_groups {
                        let gid = slugify(&rg.name);
                        let mut buckets = Vec::new();
                        if let Some(raw_buckets) = rg.buckets {
                            for rb in raw_buckets {
                                buckets.push(bucket_from_raw(rb));
                            }
                        }
                        // Sort 5h before weekly for crisp at-a-glance scanning
                        buckets.sort_by_key(|b| match b.window.as_str() {
                            "5h" => 0,
                            "weekly" => 1,
                            _ => 2,
                        });
                        let display_name = if rg.name.to_lowercase().contains("claude") {
                            "Partner Models (via Antigravity)".to_string()
                        } else {
                            rg.name
                        };
                        groups.push(QuotaGroup {
                            id: gid,
                            name: display_name,
                            description: rg.description,
                            buckets,
                        });
                    }
                }
            } else if let Some(tsv) = parsed.response {
                groups = parse_tsv_fallback(&tsv);
            }

            ProviderSnapshot {
                id: "antigravity".to_string(),
                name: "Antigravity".to_string(),
                kind: "live".to_string(),
                status: "ok".to_string(),
                badge: Some("LIVE CLI".to_string()),
                source_label: Some("Official agy usage CLI".to_string()),
                error: None,
                description,
                accent_color: "#10b981".to_string(),
                groups,
                metrics: Vec::new(),
                daily_activity: Vec::new(),
                last_ok_at: None,
                token_usage: None,
                updated_at: now,
            }
        }
        Err(err) => ProviderSnapshot {
            id: "antigravity".to_string(),
            name: "Antigravity".to_string(),
            kind: "live".to_string(),
            status: "error".to_string(),
            badge: Some("PARSE ERR".to_string()),
            source_label: Some("Official `agy usage` CLI".to_string()),
            error: Some(format!("Failed to parse Antigravity usage JSON: {}", err)),
            description: None,
            accent_color: "#10b981".to_string(),
            groups: Vec::new(),
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
            updated_at: now,
        },
    }
}

impl UsageProvider for AntigravityProvider {
    fn id(&self) -> &'static str {
        "antigravity"
    }

    fn fetch<'a>(
        &'a self,
        settings: &'a AppSettings,
    ) -> Pin<Box<dyn Future<Output = ProviderSnapshot> + Send + 'a>> {
        Box::pin(fetch_antigravity(settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_reading_is_unknown_not_zero_percent() {
        let raw: AgyUsageBucket =
            serde_json::from_str(r#"{"id":"gemini-5h","name":"Five Hour"}"#).unwrap();
        let bucket = bucket_from_raw(raw);
        assert!(bucket.unknown);
        assert!(!bucket.has_reading());

        let raw: AgyUsageBucket =
            serde_json::from_str(r#"{"id":"gemini-5h","name":"Five Hour","remaining_fraction":0}"#)
                .unwrap();
        assert!(bucket_from_raw(raw).has_reading(), "a reported 0 is a real reading");

        let groups = parse_tsv_fallback("Gemini\tFive Hour\tn/a\nGemini\tWeekly\t40%");
        assert!(groups[0].buckets[0].unknown);
        assert!(groups[0].buckets[1].has_reading());
    }

    #[test]
    fn parses_tsv_fallback_cleanly() {
        let sample = "Gemini Models\tWeekly Limit Remaining\t99%\t2026-12-27T13:03:23Z\n\
                      Gemini Models\tFive Hour Limit Remaining\t98%\t2026-12-25T21:14:34Z\n";
        let groups = parse_tsv_fallback(sample);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].buckets.len(), 2);
        assert!((groups[0].buckets[0].remaining_fraction - 0.99).abs() < 0.001);
        assert!((groups[0].buckets[1].remaining_fraction - 0.98).abs() < 0.001);
    }

    #[test]
    fn parses_agy_json_fixture() {
        let fixture = r#"{
            "status": "SUCCESS",
            "command": {
                "name": "usage",
                "data": {
                    "groups": [
                        {
                            "name": "Gemini Models",
                            "buckets": [
                                {"id": "gemini-weekly", "name": "Weekly Limit Remaining", "window": "weekly", "remaining_fraction": 0.92},
                                {"id": "gemini-5h", "name": "Five Hour Limit Remaining", "window": "5h", "remaining_fraction": 0.81}
                            ]
                        }
                    ]
                }
            }
        }"#;
        let parsed: AgyUsageResponse = serde_json::from_str(fixture).unwrap();
        assert_eq!(parsed.status.as_deref(), Some("SUCCESS"));
        let groups = parsed.command.unwrap().data.unwrap().groups.unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].buckets.as_ref().unwrap().len(), 2);
    }

    #[test]
    fn tsv_window_classifier_does_not_misclassify_arbitrary_digit_five() {
        let tsv = "Burst\t15m Burst Cap\t80%\nGemini\t5-Hour Rolling\t70%\n";
        let groups = parse_tsv_fallback(tsv);
        assert_eq!(groups[0].buckets[0].window, "custom");
        assert_eq!(groups[1].buckets[0].window, "5h");
    }

    #[tokio::test]
    #[ignore = "Requires local Antigravity CLI login; run with cargo test -- --ignored"]
    async fn live_antigravity_cli_fetch_returns_snapshot() {
        let snap = fetch_antigravity(&AppSettings::default()).await;
        assert_eq!(snap.id, "antigravity");
        assert_eq!(
            snap.status, "ok",
            "Expected ok status, got error: {:?}",
            snap.error
        );
        assert!(
            !snap.groups.is_empty(),
            "Expected quota groups from agy usage"
        );
    }
}

