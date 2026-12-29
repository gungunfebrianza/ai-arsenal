#[cfg(target_os = "linux")]
pub mod linux_secrets;
pub mod antigravity;
pub mod balances;
pub mod claude;
pub mod codex;
pub mod manual_sync;

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Mutex as StdMutex, OnceLock};

use tokio::process::Command;

use crate::models::{AppSettings, CliDiagnostic, ProviderSnapshot};

static CACHED_PATH_ENV: OnceLock<StdMutex<Option<OsString>>> = OnceLock::new();
static CACHED_CLI_BINS: OnceLock<StdMutex<HashMap<(String, Option<String>), PathBuf>>> =
    OnceLock::new();

fn path_env_cache() -> &'static StdMutex<Option<OsString>> {
    CACHED_PATH_ENV.get_or_init(|| StdMutex::new(None))
}

fn cli_bin_cache() -> &'static StdMutex<HashMap<(String, Option<String>), PathBuf>> {
    CACHED_CLI_BINS.get_or_init(|| StdMutex::new(HashMap::new()))
}

/// Clears cached CLI binary paths and augmented `PATH` (called when settings
/// path overrides change so newly installed tools are discovered immediately).
pub fn invalidate_cli_cache() {
    if let Ok(mut guard) = path_env_cache().lock() {
        *guard = None;
    }
    if let Ok(mut guard) = cli_bin_cache().lock() {
        guard.clear();
    }
}

/// Extensible trait for live AI usage providers.
/// Add future live monitors by implementing this trait and registering them in
/// `build_live_providers`.
pub trait UsageProvider: Send + Sync {
    #[allow(dead_code)]
    fn id(&self) -> &'static str;

    fn fetch<'a>(
        &'a self,
        settings: &'a AppSettings,
    ) -> Pin<Box<dyn Future<Output = ProviderSnapshot> + Send + 'a>>;
}

pub fn build_live_providers() -> Vec<Box<dyn UsageProvider>> {
    vec![
        Box::new(antigravity::AntigravityProvider),
        Box::new(codex::CodexProvider),
        Box::new(claude::ClaudeProvider),
    ]
}

/// Resolves the current user's home directory across macOS, Linux, and Windows.
pub fn user_home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
    }
}

/// Expands a leading `~` or `~/` in user-supplied CLI override paths.
pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        if let Some(home) = user_home_dir() {
            return home;
        }
    } else if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = user_home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

pub fn collect_cli_diagnostics(settings: &AppSettings) -> Vec<CliDiagnostic> {
    vec![
        antigravity::detect_agy_diagnostic(settings),
        codex::detect_codex_diagnostic(settings),
        claude::detect_claude_diagnostic(),
    ]
}

/// Formats a resolved path compactly using `~` for the user's home directory on Unix/macOS.
pub fn format_display_path(path: &Path) -> String {
    #[cfg(not(target_os = "windows"))]
    if let Some(home) = user_home_dir() {
        if let Ok(rel) = path.strip_prefix(&home) {
            return format!("~/{}", rel.display());
        }
    }
    path.display().to_string()
}

#[cfg(target_os = "windows")]
fn is_windows_script(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
        .unwrap_or(false)
}

pub fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(target_os = "windows")]
    {
        // Reject extensionless POSIX shims (e.g. %APPDATA%\npm\codex) that cannot be spawned natively
        path.extension()
            .and_then(|e| e.to_str())
            .map(|ext| {
                ext.eq_ignore_ascii_case("exe")
                    || ext.eq_ignore_ascii_case("cmd")
                    || ext.eq_ignore_ascii_case("bat")
                    || ext.eq_ignore_ascii_case("com")
            })
            .unwrap_or(false)
    }
    #[cfg(all(not(unix), not(target_os = "windows")))]
    {
        true
    }
}

/// Builds a `tokio::process::Command` for a resolved CLI binary, routing Windows
/// `.cmd` / `.bat` shims cleanly through `cmd.exe /D /C` with `CREATE_NO_WINDOW`.
pub fn build_cli_command<I, S>(binary: &Path, args: I) -> Command
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    #[cfg(target_os = "windows")]
    let mut cmd = if is_windows_script(binary) {
        let mut c = Command::new("cmd.exe");
        c.arg("/D").arg("/C").arg(binary);
        c
    } else {
        Command::new(binary)
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = Command::new(binary);

    cmd.args(args);
    configure_cli_command(&mut cmd);
    cmd
}

/// Collects common user & package-manager bin directories that GUI apps launched
/// from Startup / Finder / Spotlight may not inherit in `PATH`.
#[cfg(target_os = "windows")]
fn extra_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(&local_app_data);
        dirs.push(base.join("agy").join("bin"));
        dirs.push(base.join("Programs").join("OpenAI").join("Codex").join("bin"));
        dirs.push(base.join("Volta").join("bin"));
    }
    if let Ok(app_data) = std::env::var("APPDATA") {
        dirs.push(PathBuf::from(app_data).join("npm"));
    }
    if let Some(home) = user_home_dir() {
        dirs.push(home.join(".gemini").join("antigravity-cli").join("bin"));
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".bun").join("bin"));
        dirs.push(home.join(".cargo").join("bin"));
        dirs.push(home.join("scoop").join("shims"));
    }
    dirs
}

#[cfg(not(target_os = "windows"))]
fn extra_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = user_home_dir() {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".gemini").join("antigravity-cli").join("bin"));
        dirs.push(
            home.join(".codex")
                .join("packages")
                .join("standalone")
                .join("current")
                .join("bin"),
        );
        dirs.push(home.join(".cargo").join("bin"));
        dirs.push(home.join(".npm-global").join("bin"));
        dirs.push(home.join(".volta").join("bin"));
        dirs.push(home.join(".bun").join("bin"));
        dirs.push(home.join(".asdf").join("shims"));
        dirs.push(home.join(".local").join("share").join("mise").join("shims"));
        dirs.push(home.join(".mise").join("shims"));

        // Include nvm-managed Node global bin directories (newest first)
        let nvm_versions = home.join(".nvm").join("versions").join("node");
        if let Ok(entries) = fs::read_dir(&nvm_versions) {
            let mut node_bins: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("bin"))
                .filter(|p| p.is_dir())
                .collect();
            node_bins.sort();
            node_bins.reverse();
            dirs.extend(node_bins);
        }
    }

    dirs.push(PathBuf::from("/opt/homebrew/bin"));
    dirs.push(PathBuf::from("/opt/homebrew/sbin"));
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs.push(PathBuf::from("/usr/local/sbin"));
    dirs
}

/// Builds (and caches) an enriched `PATH` value combining the inherited process `PATH`
/// with common user and package-manager binary directories (deduplicated).
#[allow(dead_code)]
pub fn augmented_path_env() -> Option<OsString> {
    augmented_path_env_inner(false)
}

fn augmented_path_env_inner(force_refresh: bool) -> Option<OsString> {
    if !force_refresh {
        if let Ok(guard) = path_env_cache().lock() {
            if let Some(ref cached) = *guard {
                return Some(cached.clone());
            }
        }
    }

    let mut combined: Vec<PathBuf> = Vec::new();
    if let Some(existing) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&existing) {
            if !p.as_os_str().is_empty() && !combined.contains(&p) {
                combined.push(p);
            }
        }
    }
    for dir in extra_search_dirs() {
        if dir.is_dir() && !combined.contains(&dir) {
            combined.push(dir);
        }
    }
    let joined = std::env::join_paths(combined).ok();
    if let Some(ref val) = joined {
        if let Ok(mut guard) = path_env_cache().lock() {
            *guard = Some(val.clone());
        }
    }
    joined
}

fn find_in_path_env(path_env: &OsString, bin_name: &str) -> Option<PathBuf> {
    for dir in std::env::split_paths(path_env) {
        #[cfg(target_os = "windows")]
        {
            for ext in [".exe", ".cmd", ".bat"] {
                let candidate = dir.join(format!("{}{}", bin_name, ext));
                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let candidate = dir.join(bin_name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Configures platform-specific child process execution flags and PATH enrichment.
pub fn configure_cli_command(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        // CREATE_NO_WINDOW prevents console window flashing when polling in background
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(path_env) = augmented_path_env() {
            cmd.env("PATH", path_env);
        }
    }
}

/// Resolves a CLI binary across user overrides, explicit platform candidates, and the
/// augmented `PATH` so GUI-launched apps on macOS/Windows find installed tools reliably.
/// Results are cached and re-validated via a single `stat` on subsequent polls.
pub fn resolve_cli_binary(
    override_path: Option<&str>,
    bin_name: &str,
    candidates: &[PathBuf],
) -> PathBuf {
    let normalized_override = override_path
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    if let Some(ref custom) = normalized_override {
        return expand_tilde(custom);
    }

    let cache_key = (bin_name.to_string(), None);
    if let Ok(guard) = cli_bin_cache().lock() {
        if let Some(cached) = guard.get(&cache_key) {
            if is_executable_file(cached) {
                return cached.clone();
            }
        }
    }

    let mut resolved: Option<PathBuf> = None;

    for candidate in candidates {
        if is_executable_file(candidate) {
            resolved = Some(candidate.clone());
            break;
        }
    }

    if resolved.is_none() {
        if let Some(path_env) = augmented_path_env_inner(false) {
            resolved = find_in_path_env(&path_env, bin_name);
        }
    }

    // On miss, refresh PATH directories once so newly installed tools (Homebrew, nvm, ~/.local/bin)
    // are discovered without requiring an app restart.
    if resolved.is_none() {
        if let Some(fresh_path) = augmented_path_env_inner(true) {
            resolved = find_in_path_env(&fresh_path, bin_name);
        }
    }

    if let Some(found) = resolved {
        if let Ok(mut guard) = cli_bin_cache().lock() {
            guard.insert(cache_key, found.clone());
        }
        return found;
    }

    PathBuf::from(bin_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_tilde_prefix_to_home_dir() {
        if let Some(home) = user_home_dir() {
            assert_eq!(expand_tilde("~/.local/bin/agy"), home.join(".local/bin/agy"));
            assert_eq!(expand_tilde("~"), home);
        }
        assert_eq!(expand_tilde("/usr/local/bin/codex"), PathBuf::from("/usr/local/bin/codex"));
    }

    #[test]
    fn resolve_cli_binary_prefers_non_empty_override() {
        let resolved = resolve_cli_binary(Some("  /custom/path/agy  "), "agy", &[]);
        assert_eq!(resolved, PathBuf::from("/custom/path/agy"));
    }
}
