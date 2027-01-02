use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use chrono::Utc;

const MAX_LOG_BYTES: u64 = 512 * 1024;
const LOG_FILENAME: &str = "ai-arsenal.log";

static LOG_STATE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn log_state() -> &'static Mutex<Option<PathBuf>> {
    LOG_STATE.get_or_init(|| Mutex::new(None))
}

/// Configures the directory where rotating diagnostic logs (`ai-arsenal.log`) are written.
/// Tests that do not call this leave logging as a no-op.
pub fn init_log_dir(dir: PathBuf) {
    if let Ok(mut guard) = log_state().lock() {
        *guard = Some(dir.join(LOG_FILENAME));
    }
}

fn rotate_if_needed(path: &Path) {
    let too_big = fs::metadata(path)
        .map(|m| m.len() >= MAX_LOG_BYTES)
        .unwrap_or(false);
    if too_big {
        let mut rotated = path.as_os_str().to_os_string();
        rotated.push(".1");
        let rotated_path = PathBuf::from(rotated);
        let _ = fs::remove_file(&rotated_path);
        let _ = fs::rename(path, &rotated_path);
    }
}

fn write_line_to(path: &Path, level: &str, scope: &str, msg: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    rotate_if_needed(path);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let ts = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let clean = msg.replace(['\r', '\n'], " ");
        let _ = writeln!(file, "{} [{}] {}: {}", ts, level, scope, clean);
    }
}

fn write_entry(level: &str, scope: &str, msg: impl Display) {
    let Ok(guard) = log_state().lock() else {
        return;
    };
    let Some(ref path) = *guard else {
        return;
    };
    write_line_to(path, level, scope, &msg.to_string());
}

pub fn log_info(scope: &str, msg: impl Display) {
    write_entry("INFO", scope, msg);
}

pub fn log_warn(scope: &str, msg: impl Display) {
    write_entry("WARN", scope, msg);
}

pub fn log_err<E: Display>(scope: &str, action: &str, err: E) {
    write_entry("ERROR", scope, format!("{}: {}", action, err));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotating_log_writes_and_rolls_over_at_limit() {
        let dir = std::env::temp_dir().join(format!("ai-arsenal-log-{}", uuid::Uuid::new_v4()));
        let path = dir.join(LOG_FILENAME);
        write_line_to(&path, "WARN", "test", "hello\nworld");
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("[WARN] test: hello world"));

        // Seed past the rotation threshold and write one more line
        fs::write(&path, vec![b'x'; MAX_LOG_BYTES as usize + 16]).unwrap();
        write_line_to(&path, "ERROR", "test", "after rotate");
        let mut rotated = path.as_os_str().to_os_string();
        rotated.push(".1");
        let rotated_path = PathBuf::from(rotated);
        assert!(rotated_path.exists());
        let fresh = fs::read_to_string(&path).unwrap();
        assert!(fresh.contains("after rotate"));
        assert!(fresh.len() < 256);

        let _ = fs::remove_dir_all(&dir);
    }
}
