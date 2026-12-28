use std::time::Duration;

use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "com.aiarsenal.monitor.apikeys";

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

/// Escapes a value for curl's `-K -` stdin config syntax (`header = "..."`) so secrets
/// never appear in OS process arguments (`ps aux` / Activity Monitor).
fn format_curl_config_header(header_value: &str) -> String {
    let mut escaped = String::with_capacity(header_value.len() + 16);
    escaped.push_str("header = \"");
    for ch in header_value.chars() {
        if ch == '\\' || ch == '"' {
            escaped.push('\\');
        }
        if ch != '\n' && ch != '\r' {
            escaped.push(ch);
        }
    }
    escaped.push_str("\"\n");
    escaped
}

/// Splits curl output formatted with `-w "\n%{http_code}"` into `(body, status_code)`.
fn split_curl_body_and_status(raw: &str) -> (&str, Option<u16>) {
    let trimmed_end = raw.trim_end_matches(['\r', '\n']);
    match trimmed_end.rfind('\n') {
        Some(idx) => {
            let code = trimmed_end[idx + 1..].trim().parse::<u16>().ok();
            (&trimmed_end[..idx], code)
        }
        None => ("", trimmed_end.trim().parse::<u16>().ok()),
    }
}

/// Stores an API key securely in the OS credential store (macOS Keychain / Windows DPAPI)
/// via stdin so the secret never appears in OS process arguments.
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
        // `security -i` exits 0 even when an interactive command fails, writing errors to stderr
        if !output.status.success() || !err.is_empty() {
            return Err(if err.is_empty() {
                "macOS Keychain rejected saving the API key.".to_string()
            } else {
                format!("macOS Keychain error: {}", err)
            });
        }
        Ok(true)
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let path = windows_key_file(service_id)?;
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let script = r#"
$secret = [Console]::In.ReadToEnd()
$sec = ConvertTo-SecureString $secret -AsPlainText -Force
$enc = ConvertFrom-SecureString $sec
[System.IO.File]::WriteAllText($env:AI_ARSENAL_KEY_PATH, $enc)
"#;
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("AI_ARSENAL_KEY_PATH", &path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to store encrypted API key: {}", e))?;
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(trimmed.as_bytes());
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Windows DPAPI failed to store API key.".to_string());
        }
        Ok(true)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (service_id, trimmed);
        Err("Secure API key storage is supported on macOS and Windows.".to_string())
    }
}

pub fn load_api_key(service_id: &str) -> Option<String> {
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
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let path = windows_key_file(service_id).ok()?;
        if !path.exists() {
            return None;
        }
        let script = r#"
$enc = [System.IO.File]::ReadAllText($env:AI_ARSENAL_KEY_PATH).Trim()
$sec = ConvertTo-SecureString $enc
$bstr = [System.Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec)
try { [System.Runtime.InteropServices.Marshal]::PtrToStringAuto($bstr) } finally { [System.Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr) }
"#;
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("AI_ARSENAL_KEY_PATH", &path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let val = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (!val.is_empty()).then_some(val)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = service_id;
        None
    }
}

pub fn has_api_key(service_id: &str) -> bool {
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

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = service_id;
        false
    }
}

pub fn delete_api_key(service_id: &str) -> Result<(), String> {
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

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = service_id;
        Ok(())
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
    pub remaining_usd: f64,
    pub total_usd: Option<f64>,
}

async fn curl_get_json(url: &str, api_key: &str) -> Result<Value, String> {
    let mut cmd = Command::new(if cfg!(target_os = "windows") {
        "curl.exe"
    } else {
        "/usr/bin/curl"
    });
    // Pass Authorization header via `-K -` stdin so the API key never appears in `ps aux`
    // and use `-w "\n%{http_code}"` for full compatibility with macOS 12+ and Windows curl.
    cmd.args(["-sS", "--max-time", "10", "-K", "-", "-w", "\n%{http_code}", url])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Unable to run curl: {}", e))?;

    let mut cfg = format_curl_config_header(&format!("Authorization: Bearer {}", api_key));
    cfg.push_str(&format_curl_config_header("Accept: application/json"));
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let out = tokio::time::timeout(Duration::from_secs(12), child.wait_with_output())
        .await
        .map_err(|_| "API balance request timed out (12s)".to_string())?
        .map_err(|e| format!("Failed reading curl output: {}", e))?;

    let stdout_raw = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();

    if !out.status.success() {
        let short: String = stderr.chars().take(160).collect();
        return Err(format!(
            "Network error: {}",
            if short.is_empty() {
                format!("curl exited with {}", out.status)
            } else {
                short
            }
        ));
    }

    let (body, status_code) = split_curl_body_and_status(&stdout_raw);
    let status = status_code.unwrap_or(0);
    if !(200..300).contains(&status) {
        let snippet: String = body.trim().chars().take(140).collect();
        return Err(if snippet.is_empty() {
            format!("HTTP {} from balance API", status)
        } else {
            format!("HTTP {}: {}", status, snippet)
        });
    }

    serde_json::from_str::<Value>(body.trim())
        .map_err(|e| format!("Invalid JSON from balance API: {}", e))
}

/// Fetches remaining USD balance from supported read-only AI credit endpoints.
pub async fn fetch_manual_api_balance(
    api_provider: &str,
    api_key: &str,
) -> Result<ApiBalanceReading, String> {
    match api_provider {
        "openrouter" => {
            let v = curl_get_json("https://openrouter.ai/api/v1/credits", api_key).await?;
            let data = v.get("data").unwrap_or(&v);
            let total = data
                .get("total_credits")
                .and_then(|x| x.as_f64())
                .ok_or_else(|| "Missing total_credits in OpenRouter response".to_string())?;
            let usage = data
                .get("total_usage")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0);
            let remaining = (total - usage).max(0.0);
            Ok(ApiBalanceReading {
                remaining_usd: (remaining * 100.0).round() / 100.0,
                total_usd: (total > 0.0).then_some((total * 100.0).round() / 100.0),
            })
        }
        "deepseek" => {
            let v = curl_get_json("https://api.deepseek.com/user/balance", api_key).await?;
            let infos = v
                .get("balance_infos")
                .and_then(|x| x.as_array())
                .ok_or_else(|| "Missing balance_infos in DeepSeek response".to_string())?;
            let usd_entry = infos
                .iter()
                .find(|item| item.get("currency").and_then(|c| c.as_str()) == Some("USD"))
                .or_else(|| infos.first())
                .ok_or_else(|| "Empty balance_infos in DeepSeek response".to_string())?;
            let bal_str = usd_entry
                .get("total_balance")
                .and_then(|x| x.as_str())
                .ok_or_else(|| "Missing total_balance in DeepSeek response".to_string())?;
            let remaining = bal_str
                .parse::<f64>()
                .map_err(|_| format!("Invalid DeepSeek balance value: {}", bal_str))?
                .max(0.0);
            Ok(ApiBalanceReading {
                remaining_usd: (remaining * 100.0).round() / 100.0,
                total_usd: None,
            })
        }
        other => Err(format!("Unsupported API balance provider: {}", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curl_stdin_config_escapes_quotes_and_strips_newlines() {
        let line = format_curl_config_header("Authorization: Bearer sk-\"abc\"\\\nxyz");
        assert_eq!(line, "header = \"Authorization: Bearer sk-\\\"abc\\\"\\\\xyz\"\n");
    }

    #[test]
    fn splits_curl_body_and_http_status_cleanly() {
        let (body, code) = split_curl_body_and_status("{\"ok\":true}\n200\n");
        assert_eq!(body, "{\"ok\":true}");
        assert_eq!(code, Some(200));

        let (err_body, err_code) = split_curl_body_and_status("Unauthorized\n401");
        assert_eq!(err_body, "Unauthorized");
        assert_eq!(err_code, Some(401));
    }
}
