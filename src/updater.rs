//! Update checking and self-update.
//!
//! Deliberately dependency-free: HTTPS goes through WinHTTP by FFI rather than
//! pulling an HTTP/TLS crate into a plugin that otherwise only needs serde.
//!
//! Windows refuses to overwrite a DLL that is currently loaded, but it does allow
//! renaming one. So a download lands next to us as `<name>.new` and the swap happens
//! at the next startup, before anything else runs; the new build is live the launch
//! after that.

use crate::api;
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const REPO: &str = "datpham17903/tracen-lens";
const ASSET_NAME: &str = "tracen_lens.dll";
const API_HOST: &str = "api.github.com";
/// A release asset is served from github.com and redirects to a githubusercontent CDN.
const ALLOWED_HOST_SUFFIXES: [&str; 2] = ["github.com", "githubusercontent.com"];
const MAX_API_BYTES: usize = 1024 * 1024;
const MAX_ASSET_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Unknown,
    Checking,
    UpToDate,
    Available { version: String, url: String },
    Failed { reason: String },
    Downloading,
    Staged { version: String },
}

fn status_cell() -> &'static Mutex<Status> {
    static CELL: OnceLock<Mutex<Status>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(Status::Unknown))
}

pub fn status() -> Status {
    status_cell()
        .lock()
        .map(|s| s.clone())
        .unwrap_or(Status::Unknown)
}

fn set_status(next: Status) {
    if let Ok(mut s) = status_cell().lock() {
        *s = next;
    }
}

/// Human-readable one-liner for the menu.
pub fn status_line() -> String {
    match status() {
        Status::Unknown => "Updates: not checked".to_string(),
        Status::Checking => "Updates: checking...".to_string(),
        Status::UpToDate => format!("Up to date (v{})", env!("CARGO_PKG_VERSION")),
        Status::Available { version, .. } => format!("Update available: {version}"),
        Status::Failed { reason } => format!("Update check failed: {reason}"),
        Status::Downloading => "Downloading update...".to_string(),
        Status::Staged { version } => {
            format!("{version} installs on next launch")
        }
    }
}

// ---------------------------------------------------------------------------
// Version comparison (pure, unit-tested)
// ---------------------------------------------------------------------------

/// Parse `v1.2.3` or `1.2.3` into numeric parts. Anything else is None, so a
/// malformed tag can never be mistaken for a newer release.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let t = text.trim();
    let t = t
        .strip_prefix('v')
        .or_else(|| t.strip_prefix('V'))
        .unwrap_or(t);
    let mut parts = t.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Numeric comparison, so 0.10.0 correctly beats 0.9.0 (a string compare would not).
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// True when `host` is exactly an allowed host or a subdomain of one. Written as a
/// suffix check on a dot boundary so `evilgithub.com` cannot pass.
pub fn host_allowed(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    ALLOWED_HOST_SUFFIXES
        .iter()
        .any(|s| h == *s || h.ends_with(&format!(".{s}")))
}

/// Split an `https://host/path` URL into (host, path). Only HTTPS is accepted.
pub fn split_https_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains('@') {
        return None;
    }
    Some((host.to_string(), path.to_string()))
}

// ---------------------------------------------------------------------------
// WinHTTP
// ---------------------------------------------------------------------------

type Handle = *mut c_void;

const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const INTERNET_DEFAULT_HTTPS_PORT: u16 = 443;

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy: *const u16,
        proxy_bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpConnect(session: Handle, server: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connect: Handle,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
    fn WinHttpQueryDataAvailable(request: Handle, available: *mut u32) -> i32;
    fn WinHttpReadData(request: Handle, buffer: *mut c_void, to_read: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: Handle) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    OsString::from(s).encode_wide().chain(Some(0)).collect()
}

/// Closes a WinHTTP handle when dropped, so every early return cleans up.
struct OwnedHandle(Handle);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// HTTPS GET. Returns the body, or an error string suitable for the menu.
fn https_get(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    let (host, path) = split_https_url(url).ok_or_else(|| "not an https url".to_string())?;
    if !host_allowed(&host) {
        return Err(format!("host not allowed: {host}"));
    }

    let agent = wide(concat!("Tracen-Lens/", env!("CARGO_PKG_VERSION")));
    let session = OwnedHandle(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    });
    if session.0.is_null() {
        return Err("WinHttpOpen failed".into());
    }

    let host_w = wide(&host);
    let connect = OwnedHandle(unsafe {
        WinHttpConnect(session.0, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0)
    });
    if connect.0.is_null() {
        return Err("WinHttpConnect failed".into());
    }

    let verb = wide("GET");
    let path_w = wide(&path);
    let request = OwnedHandle(unsafe {
        WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return Err("WinHttpOpenRequest failed".into());
    }

    // GitHub's API rejects requests without a User-Agent and prefers an explicit Accept.
    let headers = wide("Accept: application/vnd.github+json\r\n");
    let ok = unsafe {
        WinHttpSendRequest(
            request.0,
            headers.as_ptr(),
            u32::MAX, // -1: header string is NUL-terminated
            std::ptr::null(),
            0,
            0,
            0,
        )
    };
    if ok == 0 {
        return Err("WinHttpSendRequest failed".into());
    }
    if unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) } == 0 {
        return Err("WinHttpReceiveResponse failed".into());
    }

    let mut body = Vec::new();
    loop {
        let mut available: u32 = 0;
        if unsafe { WinHttpQueryDataAvailable(request.0, &mut available) } == 0 {
            return Err("WinHttpQueryDataAvailable failed".into());
        }
        if available == 0 {
            break;
        }
        let chunk = available as usize;
        if body.len().saturating_add(chunk) > limit {
            return Err(format!("response exceeds {limit} bytes"));
        }
        let start = body.len();
        body.resize(start + chunk, 0);
        let mut read: u32 = 0;
        let ok = unsafe {
            WinHttpReadData(
                request.0,
                body[start..].as_mut_ptr() as *mut c_void,
                available,
                &mut read,
            )
        };
        if ok == 0 {
            return Err("WinHttpReadData failed".into());
        }
        body.truncate(start + read as usize);
        if read == 0 {
            break;
        }
    }
    Ok(body)
}

// ---------------------------------------------------------------------------
// Check
// ---------------------------------------------------------------------------

/// Pull `tag_name` and the asset URL out of the releases/latest payload.
fn parse_release(body: &[u8]) -> Result<(String, String), String> {
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("bad json: {e}"))?;
    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or_else(|| "no tag_name".to_string())?
        .to_string();
    let url = v
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(ASSET_NAME))
        })
        .and_then(|a| a.get("browser_download_url"))
        .and_then(|u| u.as_str())
        .ok_or_else(|| format!("release has no {ASSET_NAME} asset"))?
        .to_string();
    Ok((tag, url))
}

/// Kick off a check on a background thread so plugin init and the game are never
/// blocked on the network.
pub fn check_async() {
    if matches!(status(), Status::Checking | Status::Downloading) {
        return;
    }
    set_status(Status::Checking);
    std::thread::spawn(|| {
        let url = format!("https://{API_HOST}/repos/{REPO}/releases/latest");
        match https_get(&url, MAX_API_BYTES).and_then(|b| parse_release(&b)) {
            Ok((tag, asset_url)) => {
                if is_newer(&tag, env!("CARGO_PKG_VERSION")) {
                    api::log_info(&format!("update available: {tag}"));
                    set_status(Status::Available {
                        version: tag,
                        url: asset_url,
                    });
                    // Opt-in only. Left off, the user pushes the button themselves.
                    if crate::config::snapshot().auto_download_updates {
                        api::log_info("auto-download is on; fetching the update");
                        download_async();
                    }
                } else {
                    set_status(Status::UpToDate);
                }
            }
            Err(reason) => {
                api::log_warn(&format!("update check failed: {reason}"));
                set_status(Status::Failed { reason });
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Download / install
// ---------------------------------------------------------------------------

/// A downloaded file is only accepted if it actually looks like a Windows DLL.
fn looks_like_dll(bytes: &[u8]) -> bool {
    bytes.len() > 4 && bytes[0] == b'M' && bytes[1] == b'Z'
}

/// Full path of this DLL, discovered at runtime rather than assumed.
fn own_path() -> Option<PathBuf> {
    const FROM_ADDRESS: u32 = 0x0000_0004;
    const UNCHANGED_REFCOUNT: u32 = 0x0000_0002;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleExW(flags: u32, module_name: *const u16, module: *mut Handle) -> i32;
        fn GetModuleFileNameW(module: Handle, filename: *mut u16, size: u32) -> u32;
    }

    let mut module: Handle = std::ptr::null_mut();
    let ok = unsafe {
        GetModuleHandleExW(
            FROM_ADDRESS | UNCHANGED_REFCOUNT,
            own_path as *const u16,
            &mut module,
        )
    };
    if ok == 0 || module.is_null() {
        return None;
    }
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) };
    if len == 0 || len as usize >= buf.len() {
        return None;
    }
    buf.truncate(len as usize);
    Some(PathBuf::from(OsString::from_wide(&buf)))
}

fn staged_path(dll: &Path) -> PathBuf {
    let mut p = dll.as_os_str().to_os_string();
    p.push(".new");
    PathBuf::from(p)
}

fn backup_path(dll: &Path) -> PathBuf {
    let mut p = dll.as_os_str().to_os_string();
    p.push(".old");
    PathBuf::from(p)
}

/// Download the pending update next to ourselves. The swap happens next launch.
pub fn download_async() {
    let Status::Available { version, url } = status() else {
        return;
    };
    set_status(Status::Downloading);
    std::thread::spawn(move || {
        let Some(dll) = own_path() else {
            let reason = "could not locate the plugin file".to_string();
            api::log_warn(&format!("update download failed: {reason}"));
            set_status(Status::Failed { reason });
            return;
        };
        match https_get(&url, MAX_ASSET_BYTES) {
            Ok(bytes) if looks_like_dll(&bytes) => {
                let target = staged_path(&dll);
                match std::fs::write(&target, &bytes) {
                    Ok(()) => {
                        api::log_info(&format!(
                            "update {version} staged at {} - restart the game twice to finish",
                            target.display()
                        ));
                        set_status(Status::Staged { version });
                    }
                    Err(e) => {
                        let reason = format!("write failed: {e}");
                        api::log_warn(&format!("update download failed: {reason}"));
                        set_status(Status::Failed { reason });
                    }
                }
            }
            Ok(_) => {
                let reason = "downloaded file is not a DLL".to_string();
                api::log_error(&format!("update rejected: {reason}"));
                set_status(Status::Failed { reason });
            }
            Err(reason) => {
                api::log_warn(&format!("update download failed: {reason}"));
                set_status(Status::Failed { reason });
            }
        }
    });
}

/// Apply a staged update. Called first thing at init, before any hooks.
///
/// Renaming works on a loaded DLL where overwriting does not, so the swap is
/// rename-based and the replacement is picked up on the following launch. Every
/// failure is non-fatal: the plugin keeps running on the current build.
pub fn apply_staged_update() {
    let Some(dll) = own_path() else { return };
    let staged = staged_path(&dll);
    if !staged.is_file() {
        // Nothing pending; clean up any leftover backup from a previous swap.
        let _ = std::fs::remove_file(backup_path(&dll));
        return;
    }

    match std::fs::read(&staged) {
        Ok(bytes) if looks_like_dll(&bytes) => {}
        _ => {
            api::log_warn("staged update is not a valid DLL; discarding it");
            let _ = std::fs::remove_file(&staged);
            return;
        }
    }

    let backup = backup_path(&dll);
    let _ = std::fs::remove_file(&backup);
    if let Err(e) = std::fs::rename(&dll, &backup) {
        api::log_warn(&format!(
            "update swap skipped: could not move current dll: {e}"
        ));
        return;
    }
    if let Err(e) = std::fs::rename(&staged, &dll) {
        // Put the original back rather than leaving the plugin with no file at all.
        let _ = std::fs::rename(&backup, &dll);
        api::log_warn(&format!("update swap rolled back: {e}"));
        return;
    }
    api::log_info("staged update installed; it takes effect on the next launch");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tags_with_and_without_v() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version(" v0.1.2 "), Some((0, 1, 2)));
    }

    #[test]
    fn rejects_malformed_versions() {
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("v1.2.x"), None);
        assert_eq!(parse_version("latest"), None);
    }

    #[test]
    fn compares_numerically_not_lexically() {
        // The case a string compare gets wrong.
        assert!(is_newer("v0.10.0", "0.9.0"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(is_newer("v0.1.3", "0.1.2"));
    }

    #[test]
    fn equal_or_older_is_not_newer() {
        assert!(!is_newer("v0.1.2", "0.1.2"));
        assert!(!is_newer("v0.1.1", "0.1.2"));
    }

    #[test]
    fn malformed_version_never_counts_as_newer() {
        assert!(!is_newer("garbage", "0.1.2"));
        assert!(!is_newer("v9.9", "0.1.2"));
    }

    #[test]
    fn host_allowlist_rejects_lookalikes() {
        assert!(host_allowed("github.com"));
        assert!(host_allowed("api.github.com"));
        assert!(host_allowed("objects.githubusercontent.com"));
        assert!(!host_allowed("evilgithub.com"));
        assert!(!host_allowed("github.com.attacker.net"));
        assert!(!host_allowed("example.com"));
    }

    #[test]
    fn only_https_urls_split() {
        assert_eq!(
            split_https_url("https://api.github.com/repos/x/y"),
            Some(("api.github.com".into(), "/repos/x/y".into()))
        );
        assert_eq!(
            split_https_url("https://github.com"),
            Some(("github.com".into(), "/".into()))
        );
        assert_eq!(split_https_url("http://github.com/x"), None);
        assert_eq!(split_https_url("ftp://github.com/x"), None);
        assert_eq!(split_https_url("https://user@github.com/x"), None);
    }

    #[test]
    fn dll_magic_is_required() {
        assert!(looks_like_dll(b"MZ\x90\x00rest"));
        assert!(!looks_like_dll(b"MZ"));
        assert!(!looks_like_dll(b""));
        assert!(!looks_like_dll(b"<html>not a dll</html>"));
    }

    #[test]
    fn parses_a_release_payload() {
        let body = br#"{
            "tag_name": "v0.2.0",
            "assets": [
                {"name": "other.txt", "browser_download_url": "https://github.com/a"},
                {"name": "tracen_lens.dll", "browser_download_url": "https://github.com/b"}
            ]
        }"#;
        assert_eq!(
            parse_release(body).unwrap(),
            ("v0.2.0".to_string(), "https://github.com/b".to_string())
        );
    }

    #[test]
    fn release_without_our_asset_is_an_error() {
        let body = br#"{"tag_name":"v0.2.0","assets":[{"name":"x","browser_download_url":"u"}]}"#;
        assert!(parse_release(body).is_err());
    }
}
