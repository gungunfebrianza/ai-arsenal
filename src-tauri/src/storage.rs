use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};

use crate::models::{
    AppSettings, BurnRateStats, HistorySample, ManualService, ProviderSnapshot, ResetReminderState,
};

const MAX_HISTORY_SAMPLES: usize = 3000;
const HISTORY_RETENTION_DAYS: i64 = 7;
/// Minimum interval before re-recording an unchanged quota reading.
const HISTORY_HEARTBEAT_SECS: i64 = 300;

pub struct AppStorage {
    base_dir: PathBuf,
}

impl AppStorage {
    pub fn new(base_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&base_dir);
        Self::migrate_legacy_dir_if_needed(&base_dir);
        Self { base_dir }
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

    fn notification_state_path(&self) -> PathBuf {
        self.base_dir.join("notification_state.json")
    }

    fn write_json_atomic<T: serde::Serialize>(
        path: &Path,
        value: &T,
        pretty: bool,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let data = if pretty {
            serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?
        } else {
            serde_json::to_vec(value).map_err(|e| e.to_string())?
        };
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, data).map_err(|e| e.to_string())?;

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

    pub fn load_settings(&self) -> AppSettings {
        fs::read_to_string(self.settings_path())
            .ok()
            .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        Self::write_json_atomic(&self.settings_path(), settings, true)
    }

    pub fn load_manual_services(&self) -> Vec<ManualService> {
        fs::read_to_string(self.manual_services_path())
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<ManualService>>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_manual_services(&self, services: &[ManualService]) -> Result<(), String> {
        Self::write_json_atomic(&self.manual_services_path(), &services, true)
    }

    pub fn load_history(&self) -> Vec<HistorySample> {
        fs::read_to_string(self.history_path())
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<HistorySample>>(&s).ok())
            .unwrap_or_default()
    }

    /// Appends changed readings (or a 5-minute heartbeat if unchanged) and persists
    /// compact JSON only when new samples were actually recorded.
    pub fn append_snapshot_history(
        &self,
        history: &mut Vec<HistorySample>,
        providers: &[ProviderSnapshot],
    ) {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let cutoff = now - Duration::days(HISTORY_RETENTION_DAYS);

        // Build map of most recent sample per bucket_id for deduplication
        let mut latest_by_bucket: HashMap<String, (DateTime<Utc>, f64)> = HashMap::new();
        for sample in history.iter() {
            if let Ok(dt) = DateTime::parse_from_rfc3339(&sample.timestamp) {
                let utc = dt.with_timezone(&Utc);
                latest_by_bucket
                    .entry(sample.bucket_id.clone())
                    .and_modify(|prev| {
                        if utc > prev.0 {
                            *prev = (utc, sample.remaining_fraction);
                        }
                    })
                    .or_insert((utc, sample.remaining_fraction));
            }
        }

        let mut added = false;
        for provider in providers {
            if provider.status != "ok" {
                continue;
            }
            for group in &provider.groups {
                for bucket in &group.buckets {
                    if bucket.expired {
                        continue;
                    }
                    let should_record = match latest_by_bucket.get(&bucket.id) {
                        None => true,
                        Some((prev_ts, prev_frac)) => {
                            let changed = (bucket.remaining_fraction - prev_frac).abs() >= 0.0005;
                            let heartbeat_due =
                                (now - *prev_ts).num_seconds() >= HISTORY_HEARTBEAT_SECS;
                            changed || heartbeat_due
                        }
                    };

                    if should_record {
                        history.push(HistorySample {
                            timestamp: now_str.clone(),
                            bucket_id: bucket.id.clone(),
                            remaining_fraction: bucket.remaining_fraction,
                        });
                        added = true;
                    }
                }
            }
        }

        if !added {
            return;
        }

        history.retain(|sample| {
            DateTime::parse_from_rfc3339(&sample.timestamp)
                .map(|dt| dt.with_timezone(&Utc) >= cutoff)
                .unwrap_or(false)
        });

        if history.len() > MAX_HISTORY_SAMPLES {
            let excess = history.len() - MAX_HISTORY_SAMPLES;
            history.drain(0..excess);
        }

        let _ = Self::write_json_atomic(&self.history_path(), history, false);
    }

    pub fn clear_history(&self) -> Result<(), String> {
        Self::write_json_atomic(&self.history_path(), &Vec::<HistorySample>::new(), false)
    }

    pub fn load_reset_reminder_state(&self) -> HashMap<String, ResetReminderState> {
        fs::read_to_string(self.notification_state_path())
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, ResetReminderState>>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_reset_reminder_state(
        &self,
        state: &HashMap<String, ResetReminderState>,
    ) -> Result<(), String> {
        Self::write_json_atomic(&self.notification_state_path(), state, false)
    }
}

pub fn compute_burn_rates(history: &[HistorySample]) -> Vec<BurnRateStats> {
    let mut by_bucket: HashMap<&str, Vec<(DateTime<Utc>, f64)>> = HashMap::new();
    for sample in history {
        if let Ok(dt) = DateTime::parse_from_rfc3339(&sample.timestamp) {
            by_bucket
                .entry(sample.bucket_id.as_str())
                .or_default()
                .push((dt.with_timezone(&Utc), sample.remaining_fraction));
        }
    }

    let now = Utc::now();
    let window_start = now - Duration::hours(3);

    let mut stats = Vec::new();
    for (bucket_id, mut points) in by_bucket {
        points.sort_by_key(|(dt, _)| *dt);
        let sample_count = points.len();

        let recent_24h: Vec<(DateTime<Utc>, f64)> = points
            .iter()
            .copied()
            .filter(|(dt, _)| *dt >= now - Duration::hours(24))
            .collect();
        let source = if recent_24h.len() >= 2 {
            &recent_24h
        } else {
            &points
        };
        let sparkline = downsample_points(source, 24);

        let recent_window: Vec<(DateTime<Utc>, f64)> = points
            .iter()
            .copied()
            .filter(|(dt, _)| *dt >= window_start)
            .collect();

        let mut total_drop_pct = 0.0_f64;
        let mut total_hours = 0.0_f64;
        for pair in recent_window.windows(2) {
            let (t0, f0) = pair[0];
            let (t1, f1) = pair[1];
            let dt_hours = (t1 - t0).num_milliseconds() as f64 / 3_600_000.0;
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

fn downsample_points(points: &[(DateTime<Utc>, f64)], max_len: usize) -> Vec<f64> {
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
                bucket_id: "gemini-5h".to_string(),
                remaining_fraction: 0.40,
            },
            HistorySample {
                timestamp: (now - Duration::hours(1)).to_rfc3339(),
                bucket_id: "gemini-5h".to_string(),
                remaining_fraction: 1.00,
            },
            HistorySample {
                timestamp: now.to_rfc3339(),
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
        storage.append_snapshot_history(&mut history, &[changed]);
        assert_eq!(history.len(), 2);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
