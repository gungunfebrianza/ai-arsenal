use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use chrono::{DateTime, Duration, Utc};
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::models::{
    AppSettings, BurnRateStats, CachedSnapshotFile, HistorySample, ManualService,
    ProviderSnapshot, ResetReminderState,
};

/// Per-bucket cap prevents a fast-changing bucket from evicting other providers'
/// 7-day sparkline & burn-rate history (288 samples/day at 5-min heartbeat -> ~3.5–7d).
const MAX_SAMPLES_PER_BUCKET: usize = 1_000;
const HISTORY_RETENTION_DAYS: i64 = 7;
/// Minimum interval before re-recording an unchanged quota reading.
const HISTORY_HEARTBEAT_SECS: i64 = 300;
/// Compact the append-only JSONL history log after this many delta appends.
const HISTORY_COMPACT_EVERY: usize = 60;

#[derive(Default)]
struct StorageIoState {
    last_history_rev: u64,
    appends_since_compact: usize,
    last_snapshot_sig: Option<u64>,
    last_snapshot_written_at: Option<std::time::Instant>,
}

#[derive(Clone)]
pub struct AppStorage {
    base_dir: PathBuf,
    /// Serializes disk writes across `spawn_blocking` tasks so concurrent saves
    /// never race on the target file, its `.bak` snapshot, or history revisions.
    io_state: Arc<StdMutex<StorageIoState>>,
    /// Strictly monotonic sequence generator for history writes & clears.
    history_seq: Arc<AtomicU64>,
}

impl AppStorage {
    pub fn new(base_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&base_dir);
        Self::migrate_legacy_dir_if_needed(&base_dir);
        Self::cleanup_stale_tmp_files(&base_dir);
        Self {
            base_dir,
            io_state: Arc::new(StdMutex::new(StorageIoState::default())),
            history_seq: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn next_history_seq(&self) -> u64 {
        self.history_seq.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Removes orphaned `.*.tmp` staging files older than 5 minutes left behind by
    /// an unexpected crash or power loss.
    fn cleanup_stale_tmp_files(dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let now = std::time::SystemTime::now();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if !(name_str.starts_with('.') && name_str.ends_with(".tmp")) {
                continue;
            }
            let is_stale = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|mtime| now.duration_since(mtime).ok())
                .map(|age| age >= std::time::Duration::from_secs(300))
                .unwrap_or(false);
            if is_stale {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Seamlessly migrates user files from legacy `com.aiarsenal.app` data dir
    /// to `com.aiarsenal.monitor` if present and destination files do not exist yet.
    fn migrate_legacy_dir_if_needed(new_dir: &Path) {
        let Some(parent) = new_dir.parent() else {
            return;
        };
        let legacy_dir = parent.join("com.aiarsenal.app");
        if legacy_dir == new_dir || !legacy_dir.exists() {
            return;
        }
        for name in [
            "settings.json",
            "manual_services.json",
            "history.json",
            "notification_state.json",
        ] {
            let src = legacy_dir.join(name);
            let dst = new_dir.join(name);
            if src.exists() && !dst.exists() {
                let _ = fs::copy(&src, &dst);
            }
        }
    }

    fn settings_path(&self) -> PathBuf {
        self.base_dir.join("settings.json")
    }

    fn manual_services_path(&self) -> PathBuf {
        self.base_dir.join("manual_services.json")
    }

    fn history_path(&self) -> PathBuf {
        self.base_dir.join("history.json")
    }

    fn history_jsonl_path(&self) -> PathBuf {
        self.base_dir.join("history.jsonl")
    }

    fn last_snapshot_path(&self) -> PathBuf {
        self.base_dir.join("last_snapshot.json")
    }

    fn notification_state_path(&self) -> PathBuf {
        self.base_dir.join("notification_state.json")
    }

    fn stale_checkins_path(&self) -> PathBuf {
        self.base_dir.join("stale_checkins.json")
    }

    fn backup_path(path: &Path) -> PathBuf {
        let mut os = path.as_os_str().to_os_string();
        os.push(".bak");
        PathBuf::from(os)
    }

    fn unique_tmp_path(path: &Path) -> PathBuf {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("data.json");
        let unique_name = format!(
            ".{}.{}.{}.tmp",
            file_name,
            std::process::id(),
            Uuid::new_v4().simple()
        );
        match path.parent() {
            Some(parent) => parent.join(unique_name),
            None => PathBuf::from(unique_name),
        }
    }

    /// Writes JSON crash-safely via a unique sibling temp file + `sync_all()` +
    /// atomic rename, optionally preserving a rolling `.bak` copy of the last
    /// known-good file for user-authored data (`settings.json`, `manual_services.json`).
    fn write_json_atomic<T: serde::Serialize>(
        path: &Path,
        value: &T,
        pretty: bool,
        keep_backup: bool,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let data = if pretty {
            serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?
        } else {
            serde_json::to_vec(value).map_err(|e| e.to_string())?
        };

        let tmp_path = Self::unique_tmp_path(path);
        {
            let mut file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
            file.write_all(&data).map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                e.to_string()
            })?;
            file.sync_all().map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                e.to_string()
            })?;
        }

        if keep_backup && path.exists() {
            let bak_path = Self::backup_path(path);
            let bak_tmp = Self::unique_tmp_path(&bak_path);
            if fs::copy(path, &bak_tmp).is_ok() {
                if let Ok(f) = fs::File::open(&bak_tmp) {
                    let _ = f.sync_all();
                }
                if fs::rename(&bak_tmp, &bak_path).is_err() {
                    let _ = fs::remove_file(&bak_tmp);
                }
            } else {
                let _ = fs::remove_file(&bak_tmp);
            }
        }

        // Retry briefly on Windows in case Defender/indexers transiently lock the target file
        let mut last_err = None;
        for attempt in 0..4 {
            match fs::rename(&tmp_path, path) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    last_err = Some(e);
                    if attempt < 3 {
                        std::thread::sleep(std::time::Duration::from_millis(15 * (attempt + 1)));
                    }
                }
            }
        }
        let _ = fs::remove_file(&tmp_path);
        Err(last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "Failed to save file".to_string()))
    }

    /// Loads JSON with automatic `.bak` fallback and corrupt-file quarantine so a
    /// truncated or hand-edited malformed file is never silently wiped on the next save.
    fn load_json_with_recovery<T: DeserializeOwned + Default>(
        path: &Path,
        quarantine_on_corrupt: bool,
    ) -> T {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(parsed) = serde_json::from_str::<T>(&raw) {
                return parsed;
            }
            if quarantine_on_corrupt && !raw.trim().is_empty() {
                let stamp = Utc::now().format("%Y%m%d-%H%M%S");
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("data");
                let corrupt_name = format!("{}.corrupt.{}.json", stem, stamp);
                let corrupt_path = match path.parent() {
                    Some(parent) => parent.join(corrupt_name),
                    None => PathBuf::from(corrupt_name),
                };
                // Move (not copy) the corrupt primary away so the next save cannot
                // accidentally copy the corrupt primary over our known-good `.bak` file.
                if fs::rename(path, &corrupt_path).is_err() {
                    let _ = fs::copy(path, &corrupt_path);
                    let _ = fs::remove_file(path);
                }
            } else {
                let _ = fs::remove_file(path);
            }
        }

        let bak_path = Self::backup_path(path);
        if let Ok(bak_raw) = fs::read_to_string(&bak_path) {
            if let Ok(recovered) = serde_json::from_str::<T>(&bak_raw) {
                return recovered;
            }
        }

        T::default()
    }

    pub fn load_settings(&self) -> AppSettings {
        Self::load_json_with_recovery(&self.settings_path(), true)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let _guard = self.io_state.lock().unwrap_or_else(|e| e.into_inner());
        Self::write_json_atomic(&self.settings_path(), settings, true, true)
    }

    pub async fn save_settings_async(&self, settings: AppSettings) -> Result<(), String> {
        let storage = self.clone();
        tokio::task::spawn_blocking(move || storage.save_settings(&settings))
            .await
            .map_err(|e| format!("Storage task failed: {}", e))?
    }

    pub fn load_manual_services(&self) -> Vec<ManualService> {
        Self::load_json_with_recovery(&self.manual_services_path(), true)
    }

    pub fn save_manual_services(&self, services: &[ManualService]) -> Result<(), String> {
        let _guard = self.io_state.lock().unwrap_or_else(|e| e.into_inner());
        Self::write_json_atomic(&self.manual_services_path(), &services, true, true)
    }

    pub async fn save_manual_services_async(
        &self,
        services: Vec<ManualService>,
    ) -> Result<(), String> {
        let storage = self.clone();
        tokio::task::spawn_blocking(move || storage.save_manual_services(&services))
            .await
            .map_err(|e| format!("Storage task failed: {}", e))?
    }

    pub fn load_last_snapshot(&self) -> Option<CachedSnapshotFile> {
        let raw = fs::read_to_string(self.last_snapshot_path()).ok()?;
        serde_json::from_str::<CachedSnapshotFile>(&raw).ok()
    }

    pub fn save_last_snapshot(&self, snap: &CachedSnapshotFile) -> Result<(), String> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for p in &snap.providers {
            p.id.hash(&mut hasher);
            p.status.hash(&mut hasher);
            p.badge.hash(&mut hasher);
            p.error.hash(&mut hasher);
            for g in &p.groups {
                g.id.hash(&mut hasher);
                for b in &g.buckets {
                    b.id.hash(&mut hasher);
                    ((b.remaining_fraction * 10_000.0).round() as i64).hash(&mut hasher);
                    b.reset_time.hash(&mut hasher);
                    b.expired.hash(&mut hasher);
                }
            }
            for m in &p.metrics {
                m.label.hash(&mut hasher);
                m.value.hash(&mut hasher);
            }
        }
        let sig = hasher.finish();

        let mut guard = self.io_state.lock().unwrap_or_else(|e| e.into_inner());
        let unchanged_recently = guard.last_snapshot_sig == Some(sig)
            && guard
                .last_snapshot_written_at
                .map(|t| t.elapsed() < std::time::Duration::from_secs(300))
                .unwrap_or(false);
        if unchanged_recently {
            return Ok(());
        }

        Self::write_json_atomic(&self.last_snapshot_path(), snap, false, false)?;
        guard.last_snapshot_sig = Some(sig);
        guard.last_snapshot_written_at = Some(std::time::Instant::now());
        Ok(())
    }

    pub async fn save_last_snapshot_async(&self, snap: CachedSnapshotFile) -> Result<(), String> {
        let storage = self.clone();
        tokio::task::spawn_blocking(move || storage.save_last_snapshot(&snap))
            .await
            .map_err(|e| format!("Snapshot cache task failed: {}", e))?
    }

    pub fn load_history(&self) -> Vec<HistorySample> {
        let jsonl_path = self.history_jsonl_path();
        let mut samples: Vec<HistorySample> = if jsonl_path.exists() {
            let mut out = Vec::new();
            if let Ok(file) = fs::File::open(&jsonl_path) {
                let reader = BufReader::new(file);
                for line in reader.lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(mut sample) = serde_json::from_str::<HistorySample>(trimmed) {
                        ensure_ts_ms(&mut sample);
                        if sample.ts_ms > 0 {
                            out.push(sample);
                        }
                    }
                }
            }
            out
        } else {
            let mut legacy: Vec<HistorySample> =
                Self::load_json_with_recovery(&self.history_path(), false);
            for sample in &mut legacy {
                ensure_ts_ms(sample);
            }
            legacy.retain(|s| s.ts_ms > 0);
            legacy
        };

        let cutoff_ms = (Utc::now() - Duration::days(HISTORY_RETENTION_DAYS)).timestamp_millis();
        samples.retain(|s| s.ts_ms >= cutoff_ms);
        enforce_per_bucket_cap(&mut samples, MAX_SAMPLES_PER_BUCKET);
        samples
    }

    /// Updates `history` in memory with changed readings (or a 5-minute heartbeat),
    /// pruning expired samples and enforcing per-bucket retention. Returns newly
    /// appended samples (empty if unchanged) for fast delta persistence.
    pub fn record_snapshot_history(
        history: &mut Vec<HistorySample>,
        providers: &[ProviderSnapshot],
    ) -> Vec<HistorySample> {
        let now = Utc::now();
        let now_ms = now.timestamp_millis();
        let now_str = now.to_rfc3339();
        let cutoff_ms = (now - Duration::days(HISTORY_RETENTION_DAYS)).timestamp_millis();
        let heartbeat_ms = HISTORY_HEARTBEAT_SECS * 1_000;

        // Build map of most recent sample per bucket_id using integer `ts_ms` (zero RFC3339 parsing)
        let mut latest_by_bucket: HashMap<&str, (i64, f64)> = HashMap::new();
        for sample in history.iter() {
            let ts = sample_ts_ms(sample);
            if ts <= 0 {
                continue;
            }
            latest_by_bucket
                .entry(sample.bucket_id.as_str())
                .and_modify(|prev| {
                    if ts > prev.0 {
                        *prev = (ts, sample.remaining_fraction);
                    }
                })
                .or_insert((ts, sample.remaining_fraction));
        }

        let mut added: Vec<HistorySample> = Vec::new();
        for provider in providers {
            if provider.status != "ok" {
                continue;
            }
            for group in &provider.groups {
                for bucket in &group.buckets {
                    if bucket.expired {
                        continue;
                    }
                    let should_record = match latest_by_bucket.get(bucket.id.as_str()) {
                        None => true,
                        Some((prev_ms, prev_frac)) => {
                            let changed = (bucket.remaining_fraction - prev_frac).abs() >= 0.0005;
                            let heartbeat_due = (now_ms - *prev_ms) >= heartbeat_ms;
                            changed || heartbeat_due
                        }
                    };

                    if should_record {
                        added.push(HistorySample {
                            timestamp: now_str.clone(),
                            ts_ms: now_ms,
                            bucket_id: bucket.id.clone(),
                            remaining_fraction: bucket.remaining_fraction,
                        });
                    }
                }
            }
        }

        if added.is_empty() {
            return added;
        }

        history.extend(added.iter().cloned());
        history.retain(|sample| sample_ts_ms(sample) >= cutoff_ms);
        enforce_per_bucket_cap(history, MAX_SAMPLES_PER_BUCKET);
        added
    }

    fn write_history_jsonl_atomic(path: &Path, history: &[HistorySample]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp_path = Self::unique_tmp_path(path);
        {
            let mut file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
            let mut buf = String::with_capacity(history.len() * 88);
            for sample in history {
                if let Ok(line) = serde_json::to_string(sample) {
                    buf.push_str(&line);
                    buf.push('\n');
                }
            }
            file.write_all(buf.as_bytes()).map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                e.to_string()
            })?;
            file.sync_all().map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                e.to_string()
            })?;
        }
        let mut last_err = None;
        for attempt in 0..4 {
            match fs::rename(&tmp_path, path) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    last_err = Some(e);
                    if attempt < 3 {
                        std::thread::sleep(std::time::Duration::from_millis(15 * (attempt + 1)));
                    }
                }
            }
        }
        let _ = fs::remove_file(&tmp_path);
        Err(last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "Failed to write history log".to_string()))
    }

    pub fn save_history(&self, rev: u64, history: &[HistorySample]) -> Result<(), String> {
        let mut guard = self.io_state.lock().unwrap_or_else(|e| e.into_inner());
        if rev > 0 && rev < guard.last_history_rev {
            return Ok(());
        }
        Self::write_history_jsonl_atomic(&self.history_jsonl_path(), history)?;
        guard.appends_since_compact = 0;
        if rev > guard.last_history_rev {
            guard.last_history_rev = rev;
        }
        Ok(())
    }

    pub fn append_history_delta(
        &self,
        rev: u64,
        delta: &[HistorySample],
        full_snapshot_for_compact: Option<&[HistorySample]>,
    ) -> Result<(), String> {
        let mut guard = self.io_state.lock().unwrap_or_else(|e| e.into_inner());
        if rev > 0 && rev < guard.last_history_rev {
            return Ok(());
        }
        let jsonl_path = self.history_jsonl_path();
        let needs_compact = !jsonl_path.exists()
            || guard.appends_since_compact + delta.len() >= HISTORY_COMPACT_EVERY;
        if needs_compact {
            if let Some(full) = full_snapshot_for_compact {
                Self::write_history_jsonl_atomic(&jsonl_path, full)?;
                let legacy = self.history_path();
                if legacy.exists() {
                    let _ = fs::remove_file(legacy);
                }
                guard.appends_since_compact = 0;
                if rev > guard.last_history_rev {
                    guard.last_history_rev = rev;
                }
                return Ok(());
            }
        }

        if let Some(parent) = jsonl_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&jsonl_path)
            .map_err(|e| e.to_string())?;
        let mut chunk = String::with_capacity(delta.len() * 88);
        for sample in delta {
            if let Ok(line) = serde_json::to_string(sample) {
                chunk.push_str(&line);
                chunk.push('\n');
            }
        }
        file.write_all(chunk.as_bytes()).map_err(|e| e.to_string())?;
        guard.appends_since_compact += delta.len();
        if rev > guard.last_history_rev {
            guard.last_history_rev = rev;
        }
        Ok(())
    }

    pub async fn append_history_delta_async(
        &self,
        rev: u64,
        delta: Vec<HistorySample>,
        full_snapshot_for_compact: Option<Vec<HistorySample>>,
    ) -> Result<(), String> {
        let storage = self.clone();
        tokio::task::spawn_blocking(move || {
            storage.append_history_delta(rev, &delta, full_snapshot_for_compact.as_deref())
        })
        .await
        .map_err(|e| format!("Storage task failed: {}", e))?
    }

    pub async fn save_history_async(
        &self,
        rev: u64,
        history: Vec<HistorySample>,
    ) -> Result<(), String> {
        let storage = self.clone();
        tokio::task::spawn_blocking(move || storage.save_history(rev, &history))
            .await
            .map_err(|e| format!("Storage task failed: {}", e))?
    }

    /// Synchronous helper for tests: records snapshot history and persists if changed.
    #[cfg(test)]
    pub fn append_snapshot_history(
        &self,
        history: &mut Vec<HistorySample>,
        providers: &[ProviderSnapshot],
    ) -> bool {
        let delta = Self::record_snapshot_history(history, providers);
        if !delta.is_empty() {
            let _ = self.append_history_delta(0, &delta, Some(history));
            true
        } else {
            false
        }
    }

    pub fn clear_history(&self, rev: u64) -> Result<(), String> {
        let mut guard = self.io_state.lock().unwrap_or_else(|e| e.into_inner());
        if rev > 0 && rev < guard.last_history_rev {
            return Ok(());
        }
        Self::write_history_jsonl_atomic(&self.history_jsonl_path(), &[])?;
        let legacy = self.history_path();
        if legacy.exists() {
            let _ = fs::remove_file(legacy);
        }
        guard.appends_since_compact = 0;
        if rev > guard.last_history_rev {
            guard.last_history_rev = rev;
        }
        Ok(())
    }

    pub async fn clear_history_async(&self, rev: u64) -> Result<(), String> {
        let storage = self.clone();
        tokio::task::spawn_blocking(move || storage.clear_history(rev))
            .await
            .map_err(|e| format!("Storage task failed: {}", e))?
    }

    pub fn load_reset_reminder_state(&self) -> HashMap<String, ResetReminderState> {
        Self::load_json_with_recovery(&self.notification_state_path(), false)
    }

    pub fn save_reset_reminder_state(
        &self,
        state: &HashMap<String, ResetReminderState>,
    ) -> Result<(), String> {
        let _guard = self.io_state.lock().unwrap_or_else(|e| e.into_inner());
        Self::write_json_atomic(&self.notification_state_path(), state, false, false)
    }

    pub async fn save_reset_reminder_state_async(
        &self,
        state: HashMap<String, ResetReminderState>,
    ) -> Result<(), String> {
        let storage = self.clone();
        tokio::task::spawn_blocking(move || storage.save_reset_reminder_state(&state))
            .await
            .map_err(|e| format!("Storage task failed: {}", e))?
    }

    pub fn load_stale_checkins(&self) -> HashMap<String, i64> {
        Self::load_json_with_recovery(&self.stale_checkins_path(), false)
    }

    pub fn save_stale_checkins(&self, state: &HashMap<String, i64>) -> Result<(), String> {
        let _guard = self.io_state.lock().unwrap_or_else(|e| e.into_inner());
        Self::write_json_atomic(&self.stale_checkins_path(), state, false, false)
    }

    pub async fn save_stale_checkins_async(
        &self,
        state: HashMap<String, i64>,
    ) -> Result<(), String> {
        let storage = self.clone();
        tokio::task::spawn_blocking(move || storage.save_stale_checkins(&state))
            .await
            .map_err(|e| format!("Storage task failed: {}", e))?
    }
}

/// Retains at most `max_per_bucket` newest samples for each `bucket_id` while
/// preserving relative order, so one active bucket never evicts another provider's history.
fn enforce_per_bucket_cap(history: &mut Vec<HistorySample>, max_per_bucket: usize) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for sample in history.iter() {
        *counts.entry(sample.bucket_id.clone()).or_insert(0) += 1;
    }

    if counts.values().all(|&c| c <= max_per_bucket) {
        return;
    }

    let mut to_drop: HashMap<String, usize> = counts
        .into_iter()
        .filter_map(|(k, c)| (c > max_per_bucket).then(|| (k, c - max_per_bucket)))
        .collect();

    history.retain(|sample| {
        if let Some(remaining_drop) = to_drop.get_mut(&sample.bucket_id) {
            if *remaining_drop > 0 {
                *remaining_drop -= 1;
                return false;
            }
        }
        true
    });
}

fn ensure_ts_ms(sample: &mut HistorySample) {
    if sample.ts_ms == 0 {
        if let Ok(dt) = DateTime::parse_from_rfc3339(&sample.timestamp) {
            sample.ts_ms = dt.with_timezone(&Utc).timestamp_millis();
        }
    }
}

fn sample_ts_ms(sample: &HistorySample) -> i64 {
    if sample.ts_ms > 0 {
        sample.ts_ms
    } else {
        DateTime::parse_from_rfc3339(&sample.timestamp)
            .map(|dt| dt.with_timezone(&Utc).timestamp_millis())
            .unwrap_or(0)
    }
}

pub fn compute_burn_rates(history: &[HistorySample]) -> Vec<BurnRateStats> {
    let mut by_bucket: HashMap<&str, Vec<(i64, f64)>> = HashMap::new();
    for sample in history {
        let ts = sample_ts_ms(sample);
        if ts > 0 {
            by_bucket
                .entry(sample.bucket_id.as_str())
                .or_default()
                .push((ts, sample.remaining_fraction));
        }
    }

    let now_ms = Utc::now().timestamp_millis();
    let window_start_ms = now_ms - 3 * 3_600_000;
    let recent_24h_ms = now_ms - 24 * 3_600_000;

    let mut stats = Vec::new();
    for (bucket_id, mut points) in by_bucket {
        points.sort_unstable_by_key(|(ts, _)| *ts);
        let sample_count = points.len();

        let recent_24h: Vec<(i64, f64)> = points
            .iter()
            .copied()
            .filter(|(ts, _)| *ts >= recent_24h_ms)
            .collect();
        let source = if recent_24h.len() >= 2 {
            &recent_24h
        } else {
            &points
        };
        let sparkline = downsample_points(source, 24);

        let recent_window: Vec<(i64, f64)> = points
            .iter()
            .copied()
            .filter(|(ts, _)| *ts >= window_start_ms)
            .collect();

        let mut total_drop_pct = 0.0_f64;
        let mut total_hours = 0.0_f64;
        for pair in recent_window.windows(2) {
            let (t0, f0) = pair[0];
            let (t1, f1) = pair[1];
            let dt_hours = (t1 - t0) as f64 / 3_600_000.0;
            if dt_hours <= 0.0 {
                continue;
            }
            if f1 - f0 > 0.03 {
                continue;
            }
            total_hours += dt_hours;
            if f0 > f1 {
                total_drop_pct += (f0 - f1) * 100.0;
            }
        }

        let percent_per_hour = if total_hours >= 0.005 {
            (total_drop_pct / total_hours).max(0.0)
        } else {
            0.0
        };

        let latest_pct = points.last().map(|(_, f)| f * 100.0).unwrap_or(0.0);
        let estimated_hours_left = if percent_per_hour > 0.15 {
            Some(latest_pct / percent_per_hour)
        } else {
            None
        };

        stats.push(BurnRateStats {
            bucket_id: bucket_id.to_string(),
            percent_per_hour,
            estimated_hours_left,
            sparkline,
            sample_count,
        });
    }

    stats.sort_by(|a, b| a.bucket_id.cmp(&b.bucket_id));
    stats
}

fn downsample_points(points: &[(i64, f64)], max_len: usize) -> Vec<f64> {
    if points.is_empty() {
        return Vec::new();
    }
    if points.len() <= max_len {
        return points.iter().map(|(_, v)| *v).collect();
    }
    let step = (points.len() - 1) as f64 / (max_len - 1) as f64;
    (0..max_len)
        .map(|i| {
            let idx = ((i as f64) * step).round() as usize;
            points[idx.min(points.len() - 1)].1
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burn_rate_ignores_upward_resets() {
        let now = Utc::now();
        let samples = vec![
            HistorySample {
                timestamp: (now - Duration::hours(2)).to_rfc3339(),
                ts_ms: (now - Duration::hours(2)).timestamp_millis(),
                bucket_id: "gemini-5h".to_string(),
                remaining_fraction: 0.40,
            },
            HistorySample {
                timestamp: (now - Duration::hours(1)).to_rfc3339(),
                ts_ms: (now - Duration::hours(1)).timestamp_millis(),
                bucket_id: "gemini-5h".to_string(),
                remaining_fraction: 1.00,
            },
            HistorySample {
                timestamp: now.to_rfc3339(),
                ts_ms: now.timestamp_millis(),
                bucket_id: "gemini-5h".to_string(),
                remaining_fraction: 0.90,
            },
        ];

        let stats = compute_burn_rates(&samples);
        assert_eq!(stats.len(), 1);
        let s = &stats[0];
        assert!((s.percent_per_hour - 10.0).abs() < 0.2);
        assert!(s.estimated_hours_left.unwrap() > 8.5 && s.estimated_hours_left.unwrap() < 9.5);
    }

    #[test]
    fn history_deduplicates_unchanged_samples_within_heartbeat() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "ai-arsenal-storage-test-{}",
            uuid::Uuid::new_v4()
        ));
        let storage = AppStorage::new(tmp_dir.clone());
        let mut history = Vec::new();
        let snap = ProviderSnapshot {
            id: "antigravity".to_string(),
            name: "Antigravity".to_string(),
            kind: "live".to_string(),
            status: "ok".to_string(),
            badge: None,
            source_label: None,
            error: None,
            description: None,
            accent_color: "#10b981".to_string(),
            groups: vec![crate::models::QuotaGroup {
                id: "g".to_string(),
                name: "G".to_string(),
                description: None,
                buckets: vec![crate::models::QuotaBucket {
                    id: "gemini-5h".to_string(),
                    name: "5h".to_string(),
                    description: None,
                    window: "5h".to_string(),
                    remaining_fraction: 0.90,
                    reset_time: None,
                    expired: false,
                }],
            }],
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            updated_at: Utc::now().to_rfc3339(),
        };

        storage.append_snapshot_history(&mut history, &[snap.clone()]);
        assert_eq!(history.len(), 1);

        // Identical sample immediately after should be skipped
        storage.append_snapshot_history(&mut history, &[snap.clone()]);
        assert_eq!(history.len(), 1);

        // Changed sample should be recorded immediately
        let mut changed = snap;
        changed.groups[0].buckets[0].remaining_fraction = 0.85;
        assert!(storage.append_snapshot_history(&mut history, &[changed]));
        assert_eq!(history.len(), 2);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn corrupt_primary_recovers_from_backup_and_quarantines_corrupt_copy() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "ai-arsenal-recovery-test-{}",
            uuid::Uuid::new_v4()
        ));
        let storage = AppStorage::new(tmp_dir.clone());

        let first = AppSettings {
            poll_interval_secs: 120,
            theme: "midnight".to_string(),
            ..AppSettings::default()
        };
        storage.save_settings(&first).unwrap();

        // Second save populates settings.json.bak with `first`
        let second = AppSettings {
            poll_interval_secs: 300,
            theme: "light".to_string(),
            ..AppSettings::default()
        };
        storage.save_settings(&second).unwrap();

        // Corrupt primary settings.json
        fs::write(tmp_dir.join("settings.json"), "{ invalid json").unwrap();

        let loaded = storage.load_settings();
        assert_eq!(loaded.poll_interval_secs, 120);
        assert_eq!(loaded.theme, "midnight");

        // Verify corrupt copy was moved/quarantined and primary is no longer corrupt
        let has_corrupt = fs::read_dir(&tmp_dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
        assert!(has_corrupt, "Expected quarantined corrupt JSON copy");
        assert!(
            !tmp_dir.join("settings.json").exists(),
            "Corrupt primary should be moved away so next save does not overwrite .bak"
        );

        // Next save must NOT overwrite .bak with corrupt bytes
        storage.save_settings(&loaded).unwrap();
        let bak_raw = fs::read_to_string(tmp_dir.join("settings.json.bak")).unwrap();
        let bak_parsed: AppSettings = serde_json::from_str(&bak_raw).unwrap();
        assert_eq!(bak_parsed.poll_interval_secs, 120);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn per_bucket_cap_never_evicts_other_buckets() {
        let now_dt = Utc::now();
        let now = now_dt.to_rfc3339();
        let now_ms = now_dt.timestamp_millis();
        let mut history = Vec::new();
        // Bucket A has 20 samples; Bucket B has 3 samples
        for i in 0..20 {
            history.push(HistorySample {
                timestamp: now.clone(),
                ts_ms: now_ms + i as i64,
                bucket_id: "bucket-a".to_string(),
                remaining_fraction: (i as f64) / 20.0,
            });
        }
        for i in 0..3 {
            history.push(HistorySample {
                timestamp: now.clone(),
                ts_ms: now_ms + i as i64,
                bucket_id: "bucket-b".to_string(),
                remaining_fraction: (i as f64) / 3.0,
            });
        }

        enforce_per_bucket_cap(&mut history, 5);
        let a_samples: Vec<_> = history.iter().filter(|s| s.bucket_id == "bucket-a").collect();
        let b_samples: Vec<_> = history.iter().filter(|s| s.bucket_id == "bucket-b").collect();
        assert_eq!(a_samples.len(), 5);
        assert_eq!(b_samples.len(), 3);
        // Kept newest 5 of bucket-a (15..20)
        assert!((a_samples[0].remaining_fraction - 0.75).abs() < 0.001);
    }

    #[test]
    fn stale_history_revision_write_is_skipped_after_newer_clear() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "ai-arsenal-history-rev-test-{}",
            uuid::Uuid::new_v4()
        ));
        let storage = AppStorage::new(tmp_dir.clone());
        let now_dt = Utc::now();
        let sample = vec![HistorySample {
            timestamp: now_dt.to_rfc3339(),
            ts_ms: now_dt.timestamp_millis(),
            bucket_id: "gemini-5h".to_string(),
            remaining_fraction: 0.75,
        }];

        // Newer clear (rev 10) commits first
        storage.clear_history(10).unwrap();
        // Delayed older poll write (rev 9) arrives late -> must NOT resurrect deleted history
        storage.save_history(9, &sample).unwrap();
        assert!(storage.load_history().is_empty());

        // Newer write (rev 11) succeeds normally
        storage.save_history(11, &sample).unwrap();
        assert_eq!(storage.load_history().len(), 1);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
