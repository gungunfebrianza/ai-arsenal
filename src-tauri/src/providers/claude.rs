use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::future::Future;
use std::io::{BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Mutex as StdMutex, OnceLock};
use std::time::{Duration as StdDuration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Duration, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::models::{
    AppSettings, CliDiagnostic, DailyActivityPoint, ProviderMetric, ProviderSnapshot, QuotaBucket,
    QuotaGroup, TokenTotals, TokenUsage,
};
use crate::providers::{format_display_path, user_home_dir, UsageProvider};

pub struct ClaudeProvider;

pub const BRIDGE_FILENAME: &str = "ai_arsenal_bridge.py";
pub const TELEMETRY_FILENAME: &str = "ai-arsenal-claude-telemetry.json";

const BRIDGE_MANAGED_MARKER: &str = "# ai-arsenal-managed: true";

const BRIDGE_PLUGIN_SOURCE: &str = r#"# ai-arsenal-managed: true (remove this line to keep manual edits)
"""AI Arsenal telemetry bridge plugin for Claude Code statusline-toolkit.

Writes official Claude Code statusLine stdin telemetry (rate_limits, model,
cost, context_window) to ~/.claude/ai-arsenal-claude-telemetry.json (or
$CLAUDE_CONFIG_DIR) so the AI Arsenal tray app can show live 5-hour and 7-day
Claude Code quota bars. Returns None so it adds zero clutter to your status line.
"""

from __future__ import annotations

import json
import os
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

PRIORITY = -100


def segment(data: dict[str, Any], use_color: bool) -> str | None:
    tmp: Path | None = None
    try:
        cfg_dir = os.environ.get("CLAUDE_CONFIG_DIR", "").strip()
        claude_dir = Path(cfg_dir).expanduser() if cfg_dir else (Path.home() / ".claude")
        target = claude_dir / "ai-arsenal-claude-telemetry.json"
        tmp = claude_dir / f"ai-arsenal-claude-telemetry.{os.getpid()}.tmp"
        now = datetime.now(timezone.utc).isoformat()
        # A new session has no limits until its first reply: keep the last known ones
        rate_limits = data.get("rate_limits")
        rate_limits_at = now
        if not rate_limits:
            try:
                previous = json.loads(target.read_text(encoding="utf-8"))
                rate_limits = previous.get("rate_limits")
                rate_limits_at = previous.get("rate_limits_at") or previous.get("updated_at")
            except Exception:
                rate_limits = None
        payload = {
            "updated_at": now,
            "session_id": data.get("session_id"),
            "model": data.get("model"),
            "cost": data.get("cost"),
            "context_window": data.get("context_window"),
            "rate_limits": rate_limits,
            "rate_limits_at": rate_limits_at if rate_limits else None,
        }
        tmp.write_text(json.dumps(payload), encoding="utf-8")
        for attempt in range(3):
            try:
                os.replace(tmp, target)
                break
            except PermissionError:
                if attempt == 2:
                    raise
                time.sleep(0.02 * (attempt + 1))
    except Exception:
        if tmp is not None:
            try:
                tmp.unlink(missing_ok=True)
            except Exception:
                pass
    return None
"#;

#[derive(Debug, Deserialize)]
struct ClaudeTelemetryFile {
    updated_at: Option<String>,
    model: Option<serde_json::Value>,
    cost: Option<ClaudeCost>,
    context_window: Option<ClaudeContextWindow>,
    rate_limits: Option<ClaudeRateLimits>,
    /// When `rate_limits` were reported. Missing in files from older bridge versions.
    rate_limits_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ClaudeCost {
    total_cost_usd: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct ClaudeContextWindow {
    used_percentage: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct ClaudeRateLimits {
    five_hour: Option<ClaudeRateWindow>,
    seven_day: Option<ClaudeRateWindow>,
}

#[derive(Debug, Deserialize)]
struct ClaudeRateWindow {
    used_percentage: Option<f64>,
    resets_at: Option<serde_json::Value>,
}

#[derive(Debug, Default)]
struct LocalActivityStats {
    tokens_5h: TokenTotals,
    turns_5h: u64,
    tokens_7d: TokenTotals,
    turns_7d: u64,
    last_model: Option<String>,
    last_ts: Option<DateTime<Utc>>,
    daily_activity: Vec<DailyActivityPoint>,
}

/// Deduplicated assistant turn record. Claude Code streams multiple JSONL lines
/// sharing the same `message.id` (thinking, tool use, final text), so we merge
/// by `message.id` keeping the highest-token / latest record per turn.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ParsedTurn {
    ts: DateTime<Utc>,
    tokens: TokenTotals,
    model: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedJsonlFile {
    modified_ms: Option<u64>,
    last_file_len: u64,
    byte_offset: u64,
    turns_by_id: HashMap<String, ParsedTurn>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedJsonlCache {
    version: u32,
    files: HashMap<String, CachedJsonlFile>,
}

#[derive(Debug, Clone, Default)]
struct CachedDirListing {
    modified: Option<SystemTime>,
    files: Vec<(PathBuf, Option<SystemTime>, u64)>,
}

/// Zero-DOM minimal typed envelope for Claude JSONL lines.
/// Serde skips massive unknown fields (`content`, `toolUseResult`, base64 images)
/// in-place without allocating a `serde_json::Value` tree.
#[derive(Deserialize)]
struct JsonlLineEnvelope<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(borrow)]
    timestamp: Option<Cow<'a, str>>,
    message: Option<JsonlMessage<'a>>,
}

#[derive(Deserialize)]
struct JsonlMessage<'a> {
    #[serde(borrow)]
    id: Option<Cow<'a, str>>,
    #[serde(borrow)]
    model: Option<Cow<'a, str>>,
    usage: Option<JsonlUsage>,
}

#[derive(Deserialize)]
struct JsonlUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
}

const JSONL_CACHE_VERSION: u32 = 2;
const JSONL_READER_BUF_BYTES: usize = 256 * 1024;

static JSONL_CACHE: OnceLock<StdMutex<HashMap<PathBuf, CachedJsonlFile>>> = OnceLock::new();
static DIR_MTIME_CACHE: OnceLock<StdMutex<HashMap<PathBuf, CachedDirListing>>> = OnceLock::new();

fn system_time_to_ms(ts: Option<SystemTime>) -> Option<u64> {
    ts.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
}

fn jsonl_disk_cache_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA").map(|base| {
            PathBuf::from(base)
                .join("com.aiarsenal.monitor")
                .join("claude_jsonl_cache.json")
        })
    }
    #[cfg(target_os = "macos")]
    {
        user_home_dir().map(|home| {
            home.join("Library")
                .join("Caches")
                .join("ai-arsenal")
                .join("claude_jsonl_cache.json")
        })
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|home| home.join(".cache")))
            .map(|base| base.join("ai-arsenal").join("claude_jsonl_cache.json"))
    }
}

fn load_jsonl_disk_cache() -> HashMap<PathBuf, CachedJsonlFile> {
    let mut candidates = Vec::new();
    if let Some(p) = jsonl_disk_cache_path() {
        candidates.push(p);
    }
    // Fall back once to legacy ~/.cache/ai-arsenal on macOS if the new Caches path doesn't exist yet
    #[cfg(target_os = "macos")]
    if let Some(home) = user_home_dir() {
        candidates.push(
            home.join(".cache")
                .join("ai-arsenal")
                .join("claude_jsonl_cache.json"),
        );
    }
    let Some(raw) = candidates.into_iter().find_map(|p| fs::read(p).ok()) else {
        return HashMap::new();
    };
    let Ok(parsed) = serde_json::from_slice::<PersistedJsonlCache>(&raw) else {
        return HashMap::new();
    };
    if parsed.version != JSONL_CACHE_VERSION {
        return HashMap::new();
    }
    parsed
        .files
        .into_iter()
        .map(|(k, v)| (PathBuf::from(k), v))
        .collect()
}

/// Borrowed counterpart of `PersistedJsonlCache`, to save without copying every turn.
#[derive(Serialize)]
struct PersistedJsonlCacheRef<'a> {
    version: u32,
    files: HashMap<Cow<'a, str>, &'a CachedJsonlFile>,
}

fn serialize_jsonl_cache(cache: &HashMap<PathBuf, CachedJsonlFile>) -> Option<Vec<u8>> {
    let payload = PersistedJsonlCacheRef {
        version: JSONL_CACHE_VERSION,
        files: cache.iter().map(|(k, v)| (k.to_string_lossy(), v)).collect(),
    };
    serde_json::to_vec(&payload).ok()
}

/// The cache is several MB, so it is written at most this often and once more on exit.
/// Losing the last minute only means re-reading a few log lines.
const JSONL_CACHE_SAVE_INTERVAL: StdDuration = StdDuration::from_secs(60);

#[derive(Default)]
struct JsonlCacheSaveState {
    dirty: bool,
    last_saved: Option<Instant>,
}

impl JsonlCacheSaveState {
    /// Whether to write now. Claims the write, so later calls wait for the next interval.
    fn take_due(&mut self, now: Instant, force: bool) -> bool {
        let interval_passed = self
            .last_saved
            .is_none_or(|t| now.saturating_duration_since(t) >= JSONL_CACHE_SAVE_INTERVAL);
        if !self.dirty || !(force || interval_passed) {
            return false;
        }
        self.dirty = false;
        self.last_saved = Some(now);
        true
    }
}

static JSONL_CACHE_SAVE: StdMutex<JsonlCacheSaveState> = StdMutex::new(JsonlCacheSaveState {
    dirty: false,
    last_saved: None,
});

fn save_jsonl_cache_if_due(force: bool) {
    let due = JSONL_CACHE_SAVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take_due(Instant::now(), force);
    if !due {
        return;
    }
    let bytes = {
        let cache = jsonl_cache().lock().unwrap_or_else(|e| e.into_inner());
        serialize_jsonl_cache(&cache)
    };
    if let Some(bytes) = bytes {
        write_jsonl_disk_cache(&bytes);
    }
}

/// Saves log-scan progress that is still only in memory. Called when the app exits.
pub fn flush_jsonl_cache() {
    save_jsonl_cache_if_due(true);
}

fn write_jsonl_disk_cache(bytes: &[u8]) {
    let Some(path) = jsonl_disk_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let write_ok = fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes))
        .is_ok();
    if write_ok {
        if fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&path);
            if fs::rename(&tmp, &path).is_err() {
                let _ = fs::remove_file(&tmp);
            }
        }
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

fn jsonl_cache() -> &'static StdMutex<HashMap<PathBuf, CachedJsonlFile>> {
    JSONL_CACHE.get_or_init(|| StdMutex::new(load_jsonl_disk_cache()))
}

fn dir_mtime_cache() -> &'static StdMutex<HashMap<PathBuf, CachedDirListing>> {
    DIR_MTIME_CACHE.get_or_init(|| StdMutex::new(HashMap::new()))
}

fn claude_home() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("CLAUDE_CONFIG_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(crate::providers::expand_tilde(trimmed));
        }
    }
    user_home_dir().map(|h| h.join(".claude"))
}

pub fn bridge_plugin_path() -> Option<PathBuf> {
    claude_home().map(|d| d.join("statusline-plugins").join(BRIDGE_FILENAME))
}

pub fn telemetry_file_path() -> Option<PathBuf> {
    claude_home().map(|d| d.join(TELEMETRY_FILENAME))
}

pub fn is_bridge_installed() -> bool {
    bridge_plugin_path().map(|p| p.exists()).unwrap_or(false)
}

pub fn detect_claude_diagnostic() -> CliDiagnostic {
    let home = claude_home();
    let found = home.as_ref().map(|p| p.exists()).unwrap_or(false);
    CliDiagnostic {
        id: "claude".to_string(),
        label: "Claude Code (~/.claude)".to_string(),
        found,
        resolved_path: home
            .filter(|p| p.exists())
            .map(|p| format_display_path(&p)),
    }
}

pub fn install_bridge_plugin() -> Result<PathBuf, String> {
    let path = bridge_plugin_path()
        .ok_or_else(|| "Could not resolve home directory for ~/.claude".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&path, BRIDGE_PLUGIN_SOURCE).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Upgrades an already-installed managed bridge plugin if its source differs from the
/// current version. Never overwrites a file the user edited after removing the managed
/// marker (EXT-016).
fn should_auto_upgrade_bridge(existing: &str) -> bool {
    if existing == BRIDGE_PLUGIN_SOURCE {
        return false;
    }
    if existing.starts_with(BRIDGE_MANAGED_MARKER) {
        return true;
    }
    // Allow one-time upgrade from the unmodified pre-marker shipped bridge
    existing.starts_with("\"\"\"AI Arsenal telemetry bridge plugin for Claude Code statusline-toolkit.")
        && existing.contains("ai-arsenal-claude-telemetry.")
}

pub fn upgrade_bridge_plugin_if_outdated() {
    if let Some(path) = bridge_plugin_path() {
        if let Ok(existing) = fs::read_to_string(&path) {
            if should_auto_upgrade_bridge(&existing) {
                if let Err(err) = fs::write(&path, BRIDGE_PLUGIN_SOURCE) {
                    crate::logging::log_err("claude", "upgrade bridge plugin", err);
                }
            }
        }
    }
}

pub fn remove_bridge_plugin() -> Result<(), String> {
    if let Some(path) = bridge_plugin_path() {
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
    }
    // Also clear stale telemetry JSON so unlinking stops reading old bridge limits (EXT-016)
    if let Some(tel) = telemetry_file_path() {
        if tel.exists() {
            if let Err(err) = fs::remove_file(&tel) {
                crate::logging::log_err("claude", "remove bridge telemetry file", err);
            }
        }
    }
    Ok(())
}

fn parse_reset_datetime(val: Option<&serde_json::Value>) -> Option<DateTime<Utc>> {
    let v = val?;
    if let Some(secs) = v.as_i64() {
        return DateTime::<Utc>::from_timestamp(secs, 0);
    }
    if let Some(secs_f) = v.as_f64() {
        return DateTime::<Utc>::from_timestamp(secs_f as i64, 0);
    }
    if let Some(s) = v.as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return DateTime::parse_from_rfc3339(trimmed)
                .ok()
                .map(|dt| dt.with_timezone(&Utc));
        }
    }
    None
}

fn extract_model_name(val: Option<&serde_json::Value>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    if let Some(obj) = v.as_object() {
        if let Some(name) = obj.get("display_name").and_then(|x| x.as_str()) {
            return Some(name.to_string());
        }
        if let Some(id) = obj.get("id").and_then(|x| x.as_str()) {
            return Some(id.to_string());
        }
    }
    None
}

fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn collect_recent_jsonl_files(
    dir: &Path,
    cutoff_sys: SystemTime,
    out: &mut Vec<(PathBuf, Option<SystemTime>, u64)>,
    visited_dirs: &mut HashSet<PathBuf>,
    dir_cache: &mut HashMap<PathBuf, CachedDirListing>,
) {
    visited_dirs.insert(dir.to_path_buf());
    let dir_mtime = fs::metadata(dir).and_then(|m| m.modified()).ok();

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    // Fast path for leaf project subdirectories whose mtime hasn't changed:
    // Cache ALL `.jsonl` paths in the directory (creating/deleting files updates dir_mtime,
    // while appending to an existing older session does not), then re-stat them (EXT-050).
    let mut subdirs: Vec<PathBuf> = Vec::new();
    let mut all_jsonl_files: Vec<(PathBuf, Option<SystemTime>, u64)> = Vec::new();
    let mut recent_files: Vec<(PathBuf, Option<SystemTime>, u64)> = Vec::new();
    let cached_hit = dir_cache
        .get(dir)
        .filter(|entry| dir_mtime.is_some() && entry.modified == dir_mtime)
        .cloned();

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() {
            subdirs.push(path);
        } else if cached_hit.is_none()
            && file_type.is_file()
            && path.extension().and_then(|e| e.to_str()) == Some("jsonl")
        {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let modified = meta.modified().ok();
            let len = meta.len();
            all_jsonl_files.push((path.clone(), modified, len));
            if modified.map(|m| m >= cutoff_sys).unwrap_or(false) {
                recent_files.push((path, modified, len));
            }
        }
    }

    if let Some(cached) = cached_hit {
        for (path, _, _) in cached.files {
            if let Ok(meta) = fs::metadata(&path) {
                let modified = meta.modified().ok();
                let len = meta.len();
                all_jsonl_files.push((path.clone(), modified, len));
                if modified.map(|m| m >= cutoff_sys).unwrap_or(false) {
                    recent_files.push((path, modified, len));
                }
            }
        }
    }

    dir_cache.insert(
        dir.to_path_buf(),
        CachedDirListing {
            modified: dir_mtime,
            files: all_jsonl_files,
        },
    );
    out.extend(recent_files);

    for sub in subdirs {
        collect_recent_jsonl_files(&sub, cutoff_sys, out, visited_dirs, dir_cache);
    }
}

/// Parses a single JSONL line using zero-DOM typed deserialization and inserts/deduplicates
/// it into `turns_by_id`.
/// Returns `true` if the line was complete valid JSON (or safely skippable), `false` if truncated.
fn ingest_jsonl_line(
    line: &str,
    line_offset: u64,
    turns_by_id: &mut HashMap<String, ParsedTurn>,
) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return true;
    }
    let Ok(env) = serde_json::from_str::<JsonlLineEnvelope>(trimmed) else {
        return false;
    };
    if env.kind.as_deref() != Some("assistant") {
        return true;
    }
    let Some(ts_str) = env.timestamp.as_deref() else {
        return true;
    };
    let Ok(ts_parsed) = DateTime::parse_from_rfc3339(ts_str) else {
        return true;
    };
    let ts = ts_parsed.with_timezone(&Utc);
    let Some(msg) = env.message else {
        return true;
    };
    let Some(usage) = msg.usage else {
        return true;
    };

    let tokens = TokenTotals {
        input: usage.input_tokens,
        output: usage.output_tokens,
        cache_write: usage.cache_creation_input_tokens,
        cache_read: usage.cache_read_input_tokens,
    };
    let model = msg.model.map(|m| m.into_owned());

    // Deduplicate streaming chunks by `message.id` (falling back to offset when absent)
    let dedup_key = msg
        .id
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("off:{}", line_offset));

    let incoming = ParsedTurn {
        ts,
        tokens,
        model,
    };

    turns_by_id
        .entry(dedup_key)
        .and_modify(|existing| {
            // Prefer the chunk with more output tokens (final streaming frame), or higher total/latest ts
            let size = |t: &TokenTotals| {
                (t.output, t.without_cache_reads().saturating_add(t.cache_read))
            };
            let (new, old) = (size(&incoming.tokens), size(&existing.tokens));
            if new.0 > old.0
                || (new.0 == old.0 && (new.1 > old.1 || incoming.ts > existing.ts))
            {
                *existing = incoming.clone();
            }
        })
        .or_insert(incoming);

    true
}

fn parse_jsonl_from_offset(
    path: &Path,
    start_offset: u64,
    turns_by_id: &mut HashMap<String, ParsedTurn>,
) -> u64 {
    let Ok(mut file) = fs::File::open(path) else {
        return start_offset;
    };
    if start_offset > 0 && file.seek(SeekFrom::Start(start_offset)).is_err() {
        return start_offset;
    }

    let mut reader = BufReader::with_capacity(JSONL_READER_BUF_BYTES, file);
    let mut line = String::with_capacity(16 * 1024);
    let mut pos = start_offset;

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(bytes_read) => {
                let line_start = pos;
                let has_newline = line.ends_with('\n');
                if has_newline {
                    pos += bytes_read as u64;
                    if line.contains("\"assistant\"") && line.contains("\"usage\"") {
                        let _ = ingest_jsonl_line(&line, line_start, turns_by_id);
                    }
                } else {
                    // Final line without trailing newline: consume if valid complete JSON,
                    // otherwise hold offset back until writer finishes flushing the line.
                    if line.contains("\"assistant\"") && line.contains("\"usage\"") {
                        if ingest_jsonl_line(&line, line_start, turns_by_id) {
                            pos += bytes_read as u64;
                        } else {
                            break;
                        }
                    } else if serde_json::from_str::<serde::de::IgnoredAny>(line.trim()).is_ok() {
                        pos += bytes_read as u64;
                    } else {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }

    pos
}

fn build_seven_day_series(
    by_day: &HashMap<NaiveDate, (u64, u64)>,
    today: NaiveDate,
) -> Vec<DailyActivityPoint> {
    (0..7)
        .rev()
        .map(|days_ago| {
            let day = today - Duration::days(days_ago);
            let (tokens, turns) = by_day.get(&day).copied().unwrap_or((0, 0));
            let label = if days_ago == 0 {
                "Today".to_string()
            } else {
                day.format("%a").to_string()
            };
            DailyActivityPoint {
                label,
                date: day.format("%Y-%m-%d").to_string(),
                tokens,
                turns,
            }
        })
        .collect()
}

fn scan_local_claude_activity() -> LocalActivityStats {
    let mut stats = LocalActivityStats::default();
    let Some(base) = claude_home() else {
        return stats;
    };
    let projects_dir = base.join("projects");
    if !projects_dir.exists() {
        return stats;
    }

    let now = Utc::now();
    let today_local = Local::now().date_naive();
    let cutoff_7d = now - Duration::days(7);
    let cutoff_5h = now - Duration::hours(5);
    let cutoff_sys = SystemTime::now()
        .checked_sub(StdDuration::from_secs(7 * 86400 + 3600))
        .unwrap_or(SystemTime::UNIX_EPOCH);

    let mut files = Vec::new();
    let mut visited_dirs = HashSet::new();
    {
        let mut dir_cache = dir_mtime_cache().lock().unwrap_or_else(|e| e.into_inner());
        collect_recent_jsonl_files(
            &projects_dir,
            cutoff_sys,
            &mut files,
            &mut visited_dirs,
            &mut dir_cache,
        );
        dir_cache.retain(|k, _| visited_dirs.contains(k));
    }

    let active_paths: HashSet<PathBuf> = files.iter().map(|(p, _, _)| p.clone()).collect();

    // Extract files that need reading without holding the global cache mutex during disk I/O
    struct ParseJob {
        path: PathBuf,
        modified_ms: Option<u64>,
        file_len: u64,
        entry: CachedJsonlFile,
        unread_bytes: u64,
    }

    let (mut jobs, cache_dirty) = {
        let mut cache = jsonl_cache().lock().unwrap_or_else(|e| e.into_inner());
        let before_len = cache.len();
        cache.retain(|k, _| active_paths.contains(k));
        let mut dirty = cache.len() != before_len;
        let mut jobs = Vec::new();
        for (path, modified, file_len) in &files {
            let modified_ms = system_time_to_ms(*modified);
            let existing = cache.get(path);
            let needs_read = match existing {
                Some(e) => e.modified_ms != modified_ms || *file_len != e.last_file_len,
                None => true,
            };
            if needs_read {
                let mut entry = cache.remove(path).unwrap_or_default();
                if *file_len < entry.byte_offset {
                    entry.byte_offset = 0;
                    entry.turns_by_id.clear();
                }
                let unread_bytes = file_len.saturating_sub(entry.byte_offset);
                jobs.push(ParseJob {
                    path: path.clone(),
                    modified_ms,
                    file_len: *file_len,
                    entry,
                    unread_bytes,
                });
                dirty = true;
            }
        }
        (jobs, dirty)
    };

    if !jobs.is_empty() {
        let total_unread: u64 = jobs.iter().map(|j| j.unread_bytes).sum();
        // Sort largest files first so parallel workers finish balanced
        jobs.sort_by_key(|j| std::cmp::Reverse(j.unread_bytes));

        let parse_one = |job: &mut ParseJob| {
            let new_offset =
                parse_jsonl_from_offset(&job.path, job.entry.byte_offset, &mut job.entry.turns_by_id);
            job.entry.byte_offset = new_offset;
            job.entry.last_file_len = job.file_len;
            job.entry.modified_ms = job.modified_ms;
            job.entry.turns_by_id.retain(|_, t| t.ts >= cutoff_7d);
        };

        // Parallelize large cold/multi-file scans across up to 4 CPU threads
        if jobs.len() >= 2 && total_unread >= 2 * 1024 * 1024 {
            let worker_count = std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 4))
                .unwrap_or(2)
                .min(jobs.len());
            let next_idx = std::sync::atomic::AtomicUsize::new(0);
            let job_slots: Vec<StdMutex<Option<ParseJob>>> =
                jobs.into_iter().map(|j| StdMutex::new(Some(j))).collect();
            let slots_ref = &job_slots;
            let idx_ref = &next_idx;

            std::thread::scope(|s| {
                for _ in 0..worker_count {
                    s.spawn(move || loop {
                        let i = idx_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= slots_ref.len() {
                            break;
                        }
                        if let Ok(mut guard) = slots_ref[i].lock() {
                            if let Some(ref mut job) = *guard {
                                parse_one(job);
                            }
                        }
                    });
                }
            });

            jobs = job_slots
                .into_iter()
                .filter_map(|m| m.into_inner().ok().flatten())
                .collect();
        } else {
            for job in &mut jobs {
                parse_one(job);
            }
        }
    }

    let mut by_day: HashMap<NaiveDate, (u64, u64)> = HashMap::new();
    {
        let mut cache = jsonl_cache().lock().unwrap_or_else(|e| e.into_inner());
        for job in jobs {
            cache.insert(job.path, job.entry);
        }

        for (path, _, _) in &files {
            let Some(entry) = cache.get(path) else {
                continue;
            };
            for turn in entry.turns_by_id.values() {
                if turn.ts < cutoff_7d {
                    continue;
                }
                stats.tokens_7d.add(&turn.tokens);
                stats.turns_7d += 1;
                if turn.ts >= cutoff_5h {
                    stats.tokens_5h.add(&turn.tokens);
                    stats.turns_5h += 1;
                }

                let local_day = turn.ts.with_timezone(&Local).date_naive();
                let bucket = by_day.entry(local_day).or_insert((0, 0));
                bucket.0 += turn.tokens.without_cache_reads();
                bucket.1 += 1;

                if stats.last_ts.map(|prev| turn.ts > prev).unwrap_or(true) {
                    stats.last_ts = Some(turn.ts);
                    if turn.model.is_some() {
                        stats.last_model = turn.model.clone();
                    }
                }
            }
        }
    }

    if cache_dirty {
        JSONL_CACHE_SAVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .dirty = true;
    }
    save_jsonl_cache_if_due(false);

    stats.daily_activity = build_seven_day_series(&by_day, today_local);
    stats
}

fn build_claude_bucket(
    id: &str,
    name: &str,
    window: &str,
    w: &ClaudeRateWindow,
    now_utc: DateTime<Utc>,
) -> Option<QuotaBucket> {
    let used_pct = w.used_percentage?;
    let reset_dt = parse_reset_datetime(w.resets_at.as_ref());
    let is_expired = reset_dt.map(|dt| dt <= now_utc).unwrap_or(false);

    let (remaining_fraction, reset_time, description) = if is_expired {
        (
            1.0,
            None,
            Some("Window reset passed — awaiting next Claude prompt".to_string()),
        )
    } else {
        (
            (1.0 - used_pct / 100.0).clamp(0.0, 1.0),
            reset_dt.map(|dt| dt.to_rfc3339()),
            None,
        )
    };

    let is_long_window = QuotaBucket::classify_long_window(window, name);
    Some(QuotaBucket {
        id: id.to_string(),
        name: name.to_string(),
        description,
        window: window.to_string(),
        remaining_fraction,
        reset_time,
        expired: is_expired,
        unknown: false,
        stale: false,
        is_long_window,
    })
}

/// How long a reported limit counts as live. Claude Code only reports while it is in use.
const LIVE_TELEMETRY_MINS: i64 = 15;
/// After this age, reported Claude limits stay visible ("SEEN X AGO") but stop driving
/// low-quota alerts, reset reminders, and the tray gauge (EXT-027).
const STALE_TELEMETRY_HOURS: i64 = 12;

fn is_telemetry_stale(reported_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    match reported_at {
        Some(at) => (now - at) >= Duration::hours(STALE_TELEMETRY_HOURS),
        None => true,
    }
}

fn describe_age(age: Duration) -> String {
    let mins = age.num_minutes().max(0);
    if mins < 60 {
        format!("{}m", mins)
    } else if mins < 48 * 60 {
        format!("{}h", mins / 60)
    } else {
        format!("{}d", mins / (24 * 60))
    }
}

/// Badge and note for reported limits, so old numbers are never labelled live.
fn describe_limit_freshness(
    reported_at: Option<DateTime<Utc>>,
    all_expired: bool,
    now: DateTime<Utc>,
) -> (String, Option<String>) {
    if all_expired {
        return (
            "RESET READY".to_string(),
            Some("Window reset passed · awaiting next prompt".to_string()),
        );
    }
    let Some(at) = reported_at else {
        return ("LAST KNOWN".to_string(), None);
    };
    let local = at.with_timezone(&Local);
    let age = now - at;
    if age < Duration::minutes(LIVE_TELEMETRY_MINS) {
        return (
            "LIVE QUOTA".to_string(),
            Some(format!("Live via statusline · {}", local.format("%H:%M"))),
        );
    }
    (
        format!("SEEN {} AGO", describe_age(age).to_uppercase()),
        Some(format!(
            "Last reported {} · updates on your next prompt",
            local.format("%b %-d, %H:%M")
        )),
    )
}

/// The command Claude Code runs for its status line. Without one the bridge never runs.
fn status_line_command() -> Option<String> {
    let raw = fs::read_to_string(claude_home()?.join("settings.json")).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let command = settings.get("statusLine")?.get("command")?.as_str()?;
    Some(command.to_string())
}

/// Whether that command is statusline-toolkit, the script that loads the bridge.
fn is_statusline_toolkit(command: &str) -> bool {
    command.contains("statusline_toolkit") || command.contains("statusline-toolkit")
}

/// What to do next when the exact plan limits aren't available yet.
fn limits_hint(bridge_on: bool, has_telemetry: bool, status_line: Option<&str>) -> &'static str {
    let toolkit = status_line.is_some_and(is_statusline_toolkit);
    if !bridge_on && toolkit {
        "Showing 5h & 7d activity from local logs. Your statusline-toolkit status line can also report exact limits: link the bridge, then send a prompt in Claude Code."
    } else if !bridge_on {
        "Showing 5h & 7d activity from local logs. For exact quota bars, link the statusline bridge. It needs statusline-toolkit as Claude Code's status line."
    } else if has_telemetry {
        "The bridge is working, but Claude Code hasn't reported plan limits yet. They appear on Pro and Max plans after the first reply in a session."
    } else if toolkit {
        "The bridge is linked. Send a prompt in Claude Code to get your limits."
    } else if status_line.is_some() {
        "The bridge is linked, but your Claude Code status line isn't statusline-toolkit, so nothing can reach it."
    } else {
        "The bridge is linked, but Claude Code has no status line set up, so nothing can reach it. Set statusline-toolkit as the status line, then send a prompt."
    }
}

async fn fetch_claude(_settings: &AppSettings) -> ProviderSnapshot {
    let now_utc = Utc::now();
    let now = now_utc.to_rfc3339();
    let Some(home) = claude_home() else {
        return ProviderSnapshot {
            id: "claude".to_string(),
            name: "Claude Code".to_string(),
            kind: "live".to_string(),
            status: "error".to_string(),
            badge: Some("NOT FOUND".to_string()),
            source_label: Some("Claude Code telemetry".to_string()),
            error: Some("Could not locate ~/.claude directory.".to_string()),
            description: None,
            accent_color: "#f59e0b".to_string(),
            groups: Vec::new(),
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
            updated_at: now,
        };
    };

    if !home.exists() {
        return ProviderSnapshot {
            id: "claude".to_string(),
            name: "Claude Code".to_string(),
            kind: "live".to_string(),
            status: "error".to_string(),
            badge: Some("NOT INSTALLED".to_string()),
            source_label: Some("Claude Code telemetry".to_string()),
            error: Some(
                "~/.claude directory not found. Run Claude Code at least once.".to_string(),
            ),
            description: None,
            accent_color: "#f59e0b".to_string(),
            groups: Vec::new(),
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
            updated_at: now,
        };
    }

    let activity = match tokio::time::timeout(
        StdDuration::from_secs(15),
        tokio::task::spawn_blocking(scan_local_claude_activity),
    )
    .await
    {
        Ok(Ok(stats)) => stats,
        Ok(Err(err)) => {
            crate::logging::log_err("claude", "local log scan task failed", err);
            LocalActivityStats::default()
        }
        Err(_) => {
            crate::logging::log_warn("claude", "local log scan timed out after 15s");
            LocalActivityStats::default()
        }
    };

    let telemetry: Option<ClaudeTelemetryFile> = telemetry_file_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<ClaudeTelemetryFile>(&s).ok());

    let bridge_on = is_bridge_installed();
    let mut groups: Vec<QuotaGroup> = Vec::new();
    let mut metrics: Vec<ProviderMetric> = Vec::new();
    let mut limits_badge: Option<String> = None;

    if let Some(ref tel) = telemetry {
        if let Some(ref rl) = tel.rate_limits {
            let mut buckets = Vec::new();
            if let Some(ref w5) = rl.five_hour {
                if let Some(b) = build_claude_bucket(
                    "claude-5h",
                    "Five Hour Limit Remaining",
                    "5h",
                    w5,
                    now_utc,
                ) {
                    buckets.push(b);
                }
            }
            if let Some(ref w7) = rl.seven_day {
                if let Some(b) = build_claude_bucket(
                    "claude-weekly",
                    "Weekly Limit Remaining",
                    "weekly",
                    w7,
                    now_utc,
                ) {
                    buckets.push(b);
                }
            }
            if !buckets.is_empty() {
                let all_expired = buckets.iter().all(|b| b.expired);
                let reported_at = tel
                    .rate_limits_at
                    .as_deref()
                    .or(tel.updated_at.as_deref())
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|dt| dt.with_timezone(&Utc));
                let reading_is_stale = !all_expired && is_telemetry_stale(reported_at, now_utc);
                if reading_is_stale {
                    for b in &mut buckets {
                        if !b.expired {
                            b.stale = true;
                        }
                    }
                }
                let (badge, sync_note) =
                    describe_limit_freshness(reported_at, all_expired, now_utc);
                limits_badge = Some(badge);
                groups.push(QuotaGroup {
                    id: "claude-quota".to_string(),
                    name: "Anthropic Subscription Quota".to_string(),
                    description: sync_note,
                    buckets,
                });
            }
        }

        if let Some(model) = extract_model_name(tel.model.as_ref()) {
            metrics.push(ProviderMetric {
                label: "Active Model".to_string(),
                value: model,
            });
        }
        if let Some(ctx) = tel.context_window.as_ref().and_then(|c| c.used_percentage) {
            metrics.push(ProviderMetric {
                label: "Context".to_string(),
                value: format!("{:.0}%", ctx),
            });
        }
        if let Some(cost) = tel.cost.as_ref().and_then(|c| c.total_cost_usd) {
            metrics.push(ProviderMetric {
                label: "Session Cost".to_string(),
                value: format!("${:.2}", cost),
            });
        }
    }

    if metrics.is_empty() {
        if let Some(ref model) = activity.last_model {
            metrics.push(ProviderMetric {
                label: "Last Model".to_string(),
                value: model.clone(),
            });
        }
    }

    metrics.push(ProviderMetric {
        label: "5h Tokens".to_string(),
        value: format!(
            "{} ({} turns)",
            format_tokens(activity.tokens_5h.without_cache_reads()),
            activity.turns_5h
        ),
    });
    metrics.push(ProviderMetric {
        label: "7d Tokens".to_string(),
        value: format!(
            "{} ({} turns)",
            format_tokens(activity.tokens_7d.without_cache_reads()),
            activity.turns_7d
        ),
    });

    let has_limits = limits_badge.is_some();
    let badge = limits_badge.unwrap_or_else(|| {
        if bridge_on {
            "WAITING".to_string()
        } else {
            "LOCAL LOGS".to_string()
        }
    });

    let description = if has_limits {
        None
    } else {
        Some(limits_hint(bridge_on, telemetry.is_some(), status_line_command().as_deref()).to_string())
    };

    ProviderSnapshot {
        id: "claude".to_string(),
        name: "Claude Code".to_string(),
        kind: "live".to_string(),
        status: "ok".to_string(),
        badge: Some(badge),
        source_label: Some(if has_limits {
            "Statusline bridge + incremental logs".to_string()
        } else {
            "Incremental ~/.claude/projects logs".to_string()
        }),
        error: None,
        description,
        accent_color: "#f59e0b".to_string(),
        groups,
        metrics,
        daily_activity: activity.daily_activity,
        last_ok_at: None,
        token_usage: Some(TokenUsage {
            five_hour: activity.tokens_5h,
            seven_day: activity.tokens_7d,
        }),
        updated_at: now,
    }
}

impl UsageProvider for ClaudeProvider {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn fetch<'a>(
        &'a self,
        settings: &'a AppSettings,
    ) -> Pin<Box<dyn Future<Output = ProviderSnapshot> + Send + 'a>> {
        Box::pin(fetch_claude(settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_hint_depends_on_the_status_line_in_use() {
        let toolkit = Some("\"/usr/bin/python3\" \"/home/me/.local/share/statusline-toolkit/statusline_toolkit.py\"");
        assert!(limits_hint(false, false, toolkit).contains("link the bridge"));
        assert!(limits_hint(false, false, None).contains("It needs statusline-toolkit"));
        assert!(limits_hint(true, false, toolkit).contains("Send a prompt"));
        assert!(limits_hint(true, false, Some("~/bin/mine.sh")).contains("isn't statusline-toolkit"));
        assert!(limits_hint(true, false, None).contains("no status line set up"));
        assert!(limits_hint(true, true, toolkit).contains("hasn't reported plan limits"));
    }

    #[test]
    fn old_limits_are_not_labelled_live() {
        let now = Utc::now();
        let badge = |mins| describe_limit_freshness(Some(now - Duration::minutes(mins)), false, now).0;
        assert_eq!(badge(2), "LIVE QUOTA");
        assert_eq!(badge(20), "SEEN 20M AGO");
        assert_eq!(badge(5 * 60), "SEEN 5H AGO");
        assert_eq!(badge(3 * 24 * 60), "SEEN 3D AGO");
        assert_eq!(describe_limit_freshness(None, false, now).0, "LAST KNOWN");
        assert_eq!(describe_limit_freshness(Some(now), true, now).0, "RESET READY");
    }

    /// Runs the real bridge script against a scratch home directory.
    #[test]
    fn bridge_keeps_known_limits_when_a_new_session_has_none() {
        let python = if cfg!(windows) { "python" } else { "python3" };
        // Windows may only have a store placeholder that exits with an error
        let available = std::process::Command::new(python)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
        if !available {
            eprintln!("skipped: {} is not available", python);
            return;
        }
        let home = std::env::temp_dir().join(format!("ai-arsenal-bridge-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join("bridge.py"), BRIDGE_PLUGIN_SOURCE).unwrap();
        let script = r#"
import bridge
bridge.segment({"rate_limits": {"five_hour": {"used_percentage": 40}}}, False)
import json, pathlib
f = pathlib.Path.home() / ".claude" / "ai-arsenal-claude-telemetry.json"
first = json.loads(f.read_text())
bridge.segment({"session_id": "new"}, False)
second = json.loads(f.read_text())
assert second["session_id"] == "new"
assert second["rate_limits"] == first["rate_limits"]
assert second["rate_limits_at"] == first["rate_limits_at"]
"#;
        let output = std::process::Command::new(python)
            .args(["-c", script])
            .current_dir(&home)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .output()
            .unwrap();
        let _ = fs::remove_dir_all(&home);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }

    #[test]
    fn jsonl_cache_is_saved_at_most_once_a_minute_and_on_exit() {
        let start = Instant::now();
        let mut state = JsonlCacheSaveState::default();
        assert!(!state.take_due(start, true), "nothing to save");
        state.dirty = true;
        assert!(state.take_due(start, false));
        state.dirty = true;
        assert!(!state.take_due(start + StdDuration::from_secs(30), false));
        assert!(state.take_due(start + StdDuration::from_secs(61), false));
        state.dirty = true;
        assert!(state.take_due(start + StdDuration::from_secs(62), true), "exit always saves");
    }

    #[test]
    fn jsonl_cache_round_trips_through_the_borrowed_form() {
        let cache = HashMap::from([(
            PathBuf::from("/logs/a.jsonl"),
            CachedJsonlFile {
                byte_offset: 42,
                ..CachedJsonlFile::default()
            },
        )]);
        let bytes = serialize_jsonl_cache(&cache).unwrap();
        let parsed: PersistedJsonlCache = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed.version, JSONL_CACHE_VERSION);
        assert_eq!(parsed.files["/logs/a.jsonl"].byte_offset, 42);
    }

    #[tokio::test]
    #[ignore = "Requires local ~/.claude directory; run with cargo test -- --ignored"]
    async fn live_claude_provider_reads_local_telemetry() {
        let snap = fetch_claude(&AppSettings::default()).await;
        assert_eq!(snap.id, "claude");
        assert_eq!(snap.status, "ok");
        assert!(!snap.metrics.is_empty());
        assert_eq!(snap.daily_activity.len(), 7);
    }

    #[test]
    fn deduplicates_streaming_assistant_chunks_by_message_id() {
        let ts = Utc::now().to_rfc3339();
        let chunk1 = format!(
            r#"{{"type":"assistant","timestamp":"{}","message":{{"id":"msg_123","model":"claude-sonnet-4","usage":{{"input_tokens":100,"output_tokens":10,"cache_read_input_tokens":500}}}}}}"#,
            ts
        );
        let chunk2 = format!(
            r#"{{"type":"assistant","timestamp":"{}","message":{{"id":"msg_123","model":"claude-sonnet-4","usage":{{"input_tokens":100,"output_tokens":85,"cache_read_input_tokens":500}}}}}}"#,
            ts
        );
        let turn2 = format!(
            r#"{{"type":"assistant","timestamp":"{}","message":{{"id":"msg_456","model":"claude-sonnet-4","usage":{{"input_tokens":50,"output_tokens":20}}}}}}"#,
            ts
        );

        let mut map = HashMap::new();
        ingest_jsonl_line(&chunk1, 0, &mut map);
        ingest_jsonl_line(&chunk2, 200, &mut map);
        ingest_jsonl_line(&turn2, 400, &mut map);

        assert_eq!(map.len(), 2, "Streaming chunks with same message.id must deduplicate");
        let merged = map["msg_123"].tokens;
        assert_eq!((merged.input, merged.output, merged.cache_read), (100, 85, 500));
        assert_eq!(merged.without_cache_reads(), 185, "cache reads stay out of the total");
        assert_eq!(map["msg_456"].tokens.without_cache_reads(), 70);
    }

    #[test]
    fn parses_final_jsonl_line_without_trailing_newline_and_holds_truncated() {
        let tmp = std::env::temp_dir().join(format!(
            "ai-arsenal-claude-tail-{}.jsonl",
            uuid::Uuid::new_v4()
        ));
        let ts = Utc::now().to_rfc3339();
        let complete_no_nl = format!(
            r#"{{"type":"assistant","timestamp":"{}","message":{{"id":"msg_tail","usage":{{"input_tokens":10,"output_tokens":5}}}}}}"#,
            ts
        );
        fs::write(&tmp, &complete_no_nl).unwrap();
        let mut map = HashMap::new();
        let off1 = parse_jsonl_from_offset(&tmp, 0, &mut map);
        assert_eq!(off1, complete_no_nl.len() as u64);
        assert_eq!(map.len(), 1);

        // Append a genuinely truncated line — offset should stay at off1
        let truncated = "\n{\"type\":\"assistant\",\"timestamp\":";
        fs::write(&tmp, format!("{}{}", complete_no_nl, truncated)).unwrap();
        let off2 = parse_jsonl_from_offset(&tmp, off1, &mut map);
        assert_eq!(off2, off1 + 1); // only the '\n' advanced
        assert_eq!(map.len(), 1);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn builds_seven_day_activity_series() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 26).unwrap();
        let mut by_day = HashMap::new();
        by_day.insert(today, (150_000, 12));
        by_day.insert(today - Duration::days(2), (80_000, 5));

        let series = build_seven_day_series(&by_day, today);
        assert_eq!(series.len(), 7);
        assert_eq!(series.last().unwrap().label, "Today");
        assert_eq!(series.last().unwrap().tokens, 150_000);
        assert_eq!(series[4].tokens, 80_000);
        assert_eq!(series[0].tokens, 0);
    }

    #[test]
    fn active_claude_window_calculates_remaining() {
        let future = Utc::now() + Duration::hours(3);
        let win = ClaudeRateWindow {
            used_percentage: Some(32.5),
            resets_at: Some(serde_json::json!(future.timestamp())),
        };
        let bucket = build_claude_bucket("claude-5h", "5h", "5h", &win, Utc::now()).unwrap();
        assert!(!bucket.expired);
        assert!((bucket.remaining_fraction - 0.675).abs() < 0.001);
        assert!(bucket.reset_time.is_some());
    }

    #[test]
    fn expired_claude_window_resets_safely() {
        let past = Utc::now() - Duration::minutes(15);
        let win = ClaudeRateWindow {
            used_percentage: Some(92.0),
            resets_at: Some(serde_json::json!(past.timestamp())),
        };
        let bucket = build_claude_bucket("claude-5h", "5h", "5h", &win, Utc::now()).unwrap();
        assert!(bucket.expired);
        assert!((bucket.remaining_fraction - 1.0).abs() < 0.001);
        assert!(bucket.reset_time.is_none());
    }

    #[test]
    fn custom_bridge_without_managed_marker_is_not_overwritten() {
        assert!(!should_auto_upgrade_bridge(BRIDGE_PLUGIN_SOURCE));
        assert!(should_auto_upgrade_bridge("# ai-arsenal-managed: true\nold content"));
        assert!(!should_auto_upgrade_bridge("# my custom claude bridge\ndef segment(d, c): return None"));
    }

    #[test]
    fn stale_claude_telemetry_cutoff_flags_old_readings() {
        let now = Utc::now();
        assert!(!is_telemetry_stale(Some(now - Duration::hours(2)), now));
        assert!(is_telemetry_stale(Some(now - Duration::hours(13)), now));
        assert!(is_telemetry_stale(None, now));
    }
}
