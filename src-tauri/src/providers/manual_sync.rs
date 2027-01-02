use std::collections::HashMap;
use std::sync::{Mutex as StdMutex, OnceLock};

use serde_json::Value;

use crate::providers::balances::http_client;
#[cfg(target_os = "linux")]
use crate::providers::linux_secrets;

#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "com.aiarsenal.monitor.apikeys";

/// In-memory API key cache to avoid repeated OS Keychain / DPAPI / disk lookups on
/// every background poll. Invalidated immediately on `store_api_key` and `delete_api_key`.
static API_KEY_CACHE: OnceLock<StdMutex<HashMap<String, Option<String>>>> = OnceLock::new();

fn key_cache() -> &'static StdMutex<HashMap<String, Option<String>>> {
    API_KEY_CACHE.get_or_init(|| StdMutex::new(HashMap::new()))
}

#[cfg(target_os = "macos")]
fn escape_security_arg(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        if ch == '\\' || ch == '"' {
            out.push('\\');
        }
        if ch != '\n' && ch != '\r' {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

/// Native Windows DPAPI encryption/decryption via `crypt32.dll` (< 0.1 ms, zero child processes).
#[cfg(target_os = "windows")]
mod win_dpapi {
    use std::ptr;

    pub const NATIVE_MAGIC: &[u8; 5] = b"AIAD1";
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut std::ffi::c_void,
            p_prompt_struct: *mut std::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut std::ffi::c_void,
            p_prompt_struct: *mut std::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }

    pub fn protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let mut input = plaintext.to_vec();
        let blob_in = DataBlob {
            cb_data: u32::try_from(input.len()).map_err(|_| "API key is too large".to_string())?,
            pb_data: input.as_mut_ptr(),
        };
        let mut blob_out = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptProtectData(
                &blob_in,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut blob_out,
            )
        };
        if ok == 0 || blob_out.pb_data.is_null() {
            return Err("Windows DPAPI CryptProtectData failed.".to_string());
        }

        let mut out = Vec::with_capacity(NATIVE_MAGIC.len() + blob_out.cb_data as usize);
        out.extend_from_slice(NATIVE_MAGIC);
        unsafe {
            let slice = std::slice::from_raw_parts(blob_out.pb_data, blob_out.cb_data as usize);
            out.extend_from_slice(slice);
            let _ = LocalFree(blob_out.pb_data.cast());
        }
        Ok(out)
    }

    pub fn unprotect_raw(ciphertext: &[u8]) -> Option<Vec<u8>> {
        let mut input = ciphertext.to_vec();
        let cb_data = u32::try_from(input.len()).ok()?;
        let blob_in = DataBlob {
            cb_data,
            pb_data: input.as_mut_ptr(),
        };
        let mut blob_out = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptUnprotectData(
                &blob_in,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut blob_out,
            )
        };
        if ok == 0 || blob_out.pb_data.is_null() {
            return None;
        }

        let plain = unsafe {
            let slice = std::slice::from_raw_parts(blob_out.pb_data, blob_out.cb_data as usize);
            let vec = slice.to_vec();
            let _ = LocalFree(blob_out.pb_data.cast());
            vec
        };
        Some(plain)
    }

    /// Decrypts either our native binary DPAPI blob (`AIAD1...`) or a legacy PowerShell
    /// `ConvertFrom-SecureString` hex-encoded DPAPI UTF-16LE file without spawning PowerShell.
    pub fn unprotect_file_bytes(raw: &[u8]) -> Option<String> {
        if let Some(rest) = raw.strip_prefix(NATIVE_MAGIC) {
            let plain = unprotect_raw(rest)?;
            let s = String::from_utf8(plain).ok()?.trim().to_string();
            return (!s.is_empty()).then_some(s);
        }

        // Legacy compatibility: PowerShell ConvertFrom-SecureString writes ASCII hex of DPAPI UTF-16LE
        let hex_str = std::str::from_utf8(raw).ok()?.trim();
        if hex_str.len() < 2 || hex_str.len() % 2 != 0 {
            return None;
        }
        let mut decoded = Vec::with_capacity(hex_str.len() / 2);
        let bytes = hex_str.as_bytes();
        for chunk in bytes.chunks_exact(2) {
            let pair = std::str::from_utf8(chunk).ok()?;
            let byte = u8::from_str_radix(pair, 16).ok()?;
            decoded.push(byte);
        }
        let plain = unprotect_raw(&decoded)?;
        if plain.len() % 2 == 0 {
            let utf16: Vec<u16> = plain
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            if let Ok(s) = String::from_utf16(&utf16) {
                let trimmed = s.trim_matches('\0').trim().to_string();
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
        let fallback = String::from_utf8(plain).ok()?.trim().to_string();
        (!fallback.is_empty()).then_some(fallback)
    }
}

/// Moves `tmp` over `path`, retrying briefly when something (an antivirus scan, the
/// indexer) holds the file. The old key file is never removed first, so a failed save
/// leaves the previous key in place.
#[cfg(any(target_os = "windows", test))]
fn replace_key_file(tmp: &std::path::Path, path: &std::path::Path) -> Result<(), String> {
    let mut last_err = None;
    for attempt in 0..4u64 {
        match std::fs::rename(tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => last_err = Some(e),
        }
        if attempt < 3 {
            std::thread::sleep(std::time::Duration::from_millis(15 * (attempt + 1)));
        }
    }
    let _ = std::fs::remove_file(tmp);
    Err(format!(
        "Failed committing encrypted API key: {}",
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

/// Stores an API key securely in the OS credential store (macOS Keychain / native Windows DPAPI).
/// Passing an empty string removes any stored key for `service_id`.
pub fn store_api_key(service_id: &str, api_key: &str) -> Result<bool, String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        delete_api_key(service_id)?;
        return Ok(false);
    }

    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        let line = format!(
            "add-generic-password -U -a {} -s {} -w {}\n",
            escape_security_arg(service_id),
            escape_security_arg(KEYCHAIN_SERVICE),
            escape_security_arg(trimmed),
        );
        let mut child = std::process::Command::new("/usr/bin/security")
            .arg("-i")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to invoke macOS Keychain: {}", e))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(line.as_bytes())
                .map_err(|e| format!("Failed to write Keychain command: {}", e))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("Failed waiting for macOS Keychain: {}", e))?;
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if !output.status.success() || !err.is_empty() {
            return Err(if err.is_empty() {
                "macOS Keychain rejected saving the API key.".to_string()
            } else {
                format!("macOS Keychain error: {}", err)
            });
        }
        if let Ok(mut cache) = key_cache().lock() {
            cache.insert(service_id.to_string(), Some(trimmed.to_string()));
        }
        Ok(true)
    }

    #[cfg(target_os = "windows")]
    {
        let path = windows_key_file(service_id)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating key directory: {}", e))?;
        }
        let encrypted = win_dpapi::protect(trimmed.as_bytes())?;
        let tmp = path.with_extension(format!("dpapi.{}.tmp", std::process::id()));
        std::fs::write(&tmp, &encrypted)
            .map_err(|e| format!("Failed writing encrypted API key: {}", e))?;
        replace_key_file(&tmp, &path)?;
        if let Ok(mut cache) = key_cache().lock() {
            cache.insert(service_id.to_string(), Some(trimmed.to_string()));
        }
        Ok(true)
    }

    #[cfg(target_os = "linux")]
    {
        linux_secrets::store(service_id, trimmed)?;
        if let Ok(mut cache) = key_cache().lock() {
            cache.insert(service_id.to_string(), Some(trimmed.to_string()));
        }
        Ok(true)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyLoadStatus {
    Found(String),
    Missing,
    /// Key exists (or keyring is locked/unresponsive) so we shouldn't treat it as missing.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Locked,
}

pub fn load_api_key_status(service_id: &str) -> KeyLoadStatus {
    if let Ok(cache) = key_cache().lock() {
        if let Some(cached) = cache.get(service_id) {
            return match cached {
                Some(key) => KeyLoadStatus::Found(key.clone()),
                None => KeyLoadStatus::Missing,
            };
        }
    }

    // A locked keyring says nothing about whether the key exists, so don't cache Missing
    #[cfg(target_os = "linux")]
    let loaded = match linux_secrets::load(service_id) {
        linux_secrets::Lookup::Found(key) => Some(key),
        linux_secrets::Lookup::Missing => None,
        linux_secrets::Lookup::Unavailable => return KeyLoadStatus::Locked,
    };
    #[cfg(not(target_os = "linux"))]
    let loaded = load_api_key_uncached(service_id);
    if let Ok(mut cache) = key_cache().lock() {
        cache.insert(service_id.to_string(), loaded.clone());
    }
    match loaded {
        Some(key) => KeyLoadStatus::Found(key),
        None => KeyLoadStatus::Missing,
    }
}

pub fn load_api_key(service_id: &str) -> Option<String> {
    match load_api_key_status(service_id) {
        KeyLoadStatus::Found(key) => Some(key),
        KeyLoadStatus::Missing | KeyLoadStatus::Locked => None,
    }
}

#[cfg(not(target_os = "linux"))]
fn load_api_key_uncached(service_id: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("/usr/bin/security")
            .args([
                "find-generic-password",
                "-a",
                service_id,
                "-s",
                KEYCHAIN_SERVICE,
                "-w",
            ])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let val = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (!val.is_empty()).then_some(val)
    }

    #[cfg(target_os = "windows")]
    {
        let path = windows_key_file(service_id).ok()?;
        let raw = std::fs::read(&path).ok()?;
        win_dpapi::unprotect_file_bytes(&raw)
    }

}

/// Why `load_api_key` found nothing for a service that should have a key.
pub fn missing_key_message(service_id: &str) -> &'static str {
    if cfg!(target_os = "linux") && has_api_key(service_id) {
        "Your login keyring is locked. Unlock it to sync this balance."
    } else {
        "No API key stored for this service."
    }
}

pub fn has_api_key(service_id: &str) -> bool {
    if let Ok(cache) = key_cache().lock() {
        if let Some(cached) = cache.get(service_id) {
            return cached.is_some();
        }
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/security")
            .args([
                "find-generic-password",
                "-a",
                service_id,
                "-s",
                KEYCHAIN_SERVICE,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(target_os = "windows")]
    {
        windows_key_file(service_id)
            .map(|p| p.exists())
            .unwrap_or(false)
    }

    #[cfg(target_os = "linux")]
    {
        linux_secrets::exists(service_id)
    }
}

pub fn delete_api_key(service_id: &str) -> Result<(), String> {
    if let Ok(mut cache) = key_cache().lock() {
        cache.insert(service_id.to_string(), None);
    }

    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/security")
            .args([
                "delete-generic-password",
                "-a",
                service_id,
                "-s",
                KEYCHAIN_SERVICE,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(path) = windows_key_file(service_id) {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        let deleted = linux_secrets::delete(service_id);
        if deleted.is_err() {
            // The key is still there, so don't remember it as gone
            if let Ok(mut cache) = key_cache().lock() {
                cache.remove(service_id);
            }
        }
        deleted
    }
}

#[cfg(target_os = "windows")]
fn windows_key_file(service_id: &str) -> Result<std::path::PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "LOCALAPPDATA not set".to_string())?;
    let safe: String = service_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    Ok(base
        .join("com.aiarsenal.monitor")
        .join("keys")
        .join(format!("{}.dpapi", safe)))
}

#[derive(Debug, Clone)]
pub struct ApiBalanceReading {
    pub remaining: f64,
    pub total: Option<f64>,
    pub spent: Option<f64>,
    pub topped_up: Option<f64>,
    pub granted: Option<f64>,
    pub is_available: Option<bool>,
    /// ISO currency code, `None` for USD.
    pub currency: Option<String>,
}

/// Fetches JSON over the shared pooled `reqwest::Client` (HTTP/2 + TLS keep-alive,
/// zero `curl.exe` process spawns, secrets never touch OS process arguments).
async fn pooled_get_json(url: &str, api_key: &str) -> Result<Value, String> {
    let resp = http_client()
        .get(url)
        .bearer_auth(api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("Network error: {}", e))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading response body: {}", e))?;

    if !status.is_success() {
        let snippet: String = body.trim().chars().take(140).collect();
        return Err(if snippet.is_empty() {
            format!("HTTP {} from balance API", status.as_u16())
        } else {
            format!("HTTP {}: {}", status.as_u16(), snippet)
        });
    }

    serde_json::from_str::<Value>(body.trim())
        .map_err(|e| format!("Invalid JSON from balance API: {}", e))
}

pub(crate) fn parse_deepseek_balance(v: &Value) -> Result<ApiBalanceReading, String> {
    let infos = v
        .get("balance_infos")
        .and_then(|x| x.as_array())
        .ok_or_else(|| "Missing balance_infos in DeepSeek response".to_string())?;
    let currency_of = |item: &Value| {
        item.get("currency")
            .and_then(|c| c.as_str())
            .unwrap_or("USD")
            .to_ascii_uppercase()
    };
    let entry = infos
        .iter()
        .find(|item| currency_of(item) == "USD")
        .or_else(|| infos.first())
        .ok_or_else(|| "Empty balance_infos in DeepSeek response".to_string())?;
    let bal_str = entry
        .get("total_balance")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "Missing total_balance in DeepSeek response".to_string())?;
    let remaining = bal_str
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("Invalid DeepSeek balance value: {}", bal_str))?
        .max(0.0);
    let parse_opt_f64 = |field: &str| {
        entry
            .get(field)
            .and_then(|x| x.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| (v * 100.0).round() / 100.0)
    };
    Ok(ApiBalanceReading {
        remaining: (remaining * 100.0).round() / 100.0,
        total: None,
        spent: None,
        topped_up: parse_opt_f64("topped_up_balance"),
        granted: parse_opt_f64("granted_balance"),
        is_available: v.get("is_available").and_then(|x| x.as_bool()),
        currency: Some(currency_of(entry)).filter(|c| c != "USD"),
    })
}

pub(crate) fn parse_openrouter_credits(v: &Value) -> Result<ApiBalanceReading, String> {
    let data = v.get("data").unwrap_or(v);
    let total = data
        .get("total_credits")
        .and_then(|x| x.as_f64())
        .filter(|v| v.is_finite())
        .ok_or_else(|| "Missing total_credits in OpenRouter response".to_string())?;
    let usage = data
        .get("total_usage")
        .and_then(|x| x.as_f64())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .max(0.0);
    let remaining = (total - usage).max(0.0);
    Ok(ApiBalanceReading {
        remaining: (remaining * 100.0).round() / 100.0,
        total: (total > 0.0).then_some((total * 100.0).round() / 100.0),
        spent: Some((usage * 100.0).round() / 100.0),
        topped_up: None,
        granted: None,
        is_available: None,
        currency: None,
    })
}

/// Fetches the remaining balance from supported read-only AI credit endpoints.
/// Shared by both live API balance cards and linked Vault cards (EXT-032).
pub async fn fetch_manual_api_balance(
    api_provider: &str,
    api_key: &str,
) -> Result<ApiBalanceReading, String> {
    match api_provider {
        "openrouter" => {
            let v = pooled_get_json("https://openrouter.ai/api/v1/credits", api_key).await?;
            parse_openrouter_credits(&v)
        }
        "deepseek" => {
            let v = pooled_get_json("https://api.deepseek.com/user/balance", api_key).await?;
            parse_deepseek_balance(&v)
        }
        other => Err(format!("Unsupported API balance provider: {}", other)),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn deepseek_balance_keeps_its_currency() {
        let cny = serde_json::json!({"balance_infos": [{"currency": "CNY", "total_balance": "88.50"}]});
        let reading = super::parse_deepseek_balance(&cny).unwrap();
        assert_eq!(reading.remaining, 88.5);
        assert_eq!(reading.currency.as_deref(), Some("CNY"));

        let both = serde_json::json!({"balance_infos": [
            {"currency": "CNY", "total_balance": "88.50"},
            {"currency": "USD", "total_balance": "12.00"}
        ]});
        let reading = super::parse_deepseek_balance(&both).unwrap();
        assert_eq!(reading.remaining, 12.0);
        assert_eq!(reading.currency, None);

        let bad = serde_json::json!({"balance_infos": [{"currency": "USD", "total_balance": "NaN"}]});
        assert!(super::parse_deepseek_balance(&bad).is_err());
    }

    #[test]
    fn openrouter_parser_requires_total_credits_and_computes_remaining() {
        let missing = serde_json::json!({"data": {"total_usage": 2.0}});
        assert!(super::parse_openrouter_credits(&missing).is_err());

        let valid = serde_json::json!({"data": {"total_credits": 25.0, "total_usage": 6.25}});
        let reading = super::parse_openrouter_credits(&valid).unwrap();
        assert_eq!(reading.remaining, 18.75);
        assert_eq!(reading.total, Some(25.0));
        assert_eq!(reading.spent, Some(6.25));
    }

    #[test]
    fn failed_key_file_replace_keeps_the_old_key() {
        let dir = std::env::temp_dir().join(format!("ai-arsenal-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let key = dir.join("card.dpapi");
        std::fs::write(&key, "old").unwrap();

        // The new file can't be moved into place (here: it was never written)
        let missing_tmp = dir.join("card.dpapi.1.tmp");
        assert!(super::replace_key_file(&missing_tmp, &key).is_err());
        assert_eq!(std::fs::read_to_string(&key).unwrap(), "old");

        let tmp = dir.join("card.dpapi.2.tmp");
        std::fs::write(&tmp, "new").unwrap();
        super::replace_key_file(&tmp, &key).unwrap();
        assert_eq!(std::fs::read_to_string(&key).unwrap(), "new");
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_dpapi_roundtrips_secret_without_powershell() {
        let secret = "sk-test-arsenal-dpapi-roundtrip-12345";
        let blob = super::win_dpapi::protect(secret.as_bytes()).expect("protect should succeed");
        assert!(blob.starts_with(super::win_dpapi::NATIVE_MAGIC));
        let decrypted =
            super::win_dpapi::unprotect_file_bytes(&blob).expect("unprotect should succeed");
        assert_eq!(decrypted, secret);
    }
}
