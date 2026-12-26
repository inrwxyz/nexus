//! GitHub Releases in-app updater: checks latest release, downloads the Windows NSIS installer,
//! verifies its SHA-256 digest via Windows CNG (`bcrypt.dll`), and launches setup cleanly.

use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str = "https://github.com/inrwxyz/inex-link/releases";
const LATEST_API_URL: &str = "https://api.github.com/repos/inrwxyz/inex-link/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateCheck {
    pub available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_sha256: Option<String>,
    pub asset_size: Option<u64>,
    pub error: Option<String>,
}

impl UpdateCheck {
    fn err(current: String, msg: String) -> Self {
        Self {
            available: false,
            current_version: current,
            latest_version: String::new(),
            release_url: RELEASES_URL.to_string(),
            asset_name: None,
            asset_url: None,
            asset_sha256: None,
            asset_size: None,
            error: Some(msg),
        }
    }
}

fn parse_semver(s: &str) -> (u64, u64, u64) {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

pub fn is_allowed_download_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        host.as_str(),
        "github.com" | "objects.githubusercontent.com" | "release-assets.githubusercontent.com"
    )
}

fn extract_sha256_digest(asset: &serde_json::Value) -> Option<String> {
    let raw = asset.get("digest").and_then(|x| x.as_str())?.trim();
    let hex = raw
        .strip_prefix("sha256:")
        .or_else(|| raw.strip_prefix("SHA256:"))?;
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

fn pick_installer_asset(
    release: &serde_json::Value,
) -> (Option<String>, Option<String>, Option<String>, Option<u64>) {
    let Some(assets) = release.get("assets").and_then(|a| a.as_array()) else {
        return (None, None, None, None);
    };
    let picked = assets
        .iter()
        .find(|a| {
            let name = a
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            (name.starts_with("inexlink-") || name.starts_with("inex-link-")) && name.ends_with("-setup.exe")
        })
        .or_else(|| {
            assets.iter().find(|a| {
                a.get("name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .ends_with(".exe")
            })
        });

    let Some(asset) = picked else {
        return (None, None, None, None);
    };
    let name = asset
        .get("name")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    let url = asset
        .get("browser_download_url")
        .and_then(|x| x.as_str())
        .filter(|u| is_allowed_download_url(u))
        .map(|s| s.to_string());
    let sha256 = extract_sha256_digest(asset);
    let size = asset.get("size").and_then(|x| x.as_u64());
    (name, url, sha256, size)
}

pub fn parse_release_json(v: &serde_json::Value, current: &str) -> UpdateCheck {
    let tag = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let url = v
        .get("html_url")
        .and_then(|x| x.as_str())
        .unwrap_or(RELEASES_URL)
        .to_string();
    if tag.is_empty() {
        return UpdateCheck::err(current.to_string(), "Empty release tag".to_string());
    }
    let clean_tag = tag.trim_start_matches(['v', 'V']).to_string();
    let (asset_name, asset_url, asset_sha256, asset_size) = pick_installer_asset(v);
    UpdateCheck {
        available: is_newer(&clean_tag, current),
        current_version: current.to_string(),
        latest_version: clean_tag,
        release_url: url,
        asset_name,
        asset_url,
        asset_sha256,
        asset_size,
        error: None,
    }
}

pub fn check_latest_release() -> UpdateCheck {
    let current = APP_VERSION.to_string();
    let agent = ureq::builder().timeout(Duration::from_secs(10)).build();
    let resp = agent
        .get(LATEST_API_URL)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", &format!("InexLink/{current}"))
        .call();

    match resp {
        Ok(r) => match r
            .into_string()
            .map_err(|e| e.to_string())
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).map_err(|e| e.to_string()))
        {
            Ok(v) => parse_release_json(&v, &current),
            Err(e) => UpdateCheck::err(current, e),
        },
        Err(e) => UpdateCheck::err(current, e.to_string()),
    }
}

#[cfg(target_os = "windows")]
mod cng_sha256 {
    use super::c_void;

    type BcryptAlgHandle = *mut c_void;
    type BcryptHashHandle = *mut c_void;

    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptOpenAlgorithmProvider(
            phAlgorithm: *mut BcryptAlgHandle,
            pszAlgId: *const u16,
            pszImplementation: *const u16,
            dwFlags: u32,
        ) -> i32;
        fn BCryptCreateHash(
            hAlgorithm: BcryptAlgHandle,
            phHash: *mut BcryptHashHandle,
            pbHashObject: *mut u8,
            cbHashObject: u32,
            pbSecret: *const u8,
            cbSecret: u32,
            dwFlags: u32,
        ) -> i32;
        fn BCryptHashData(
            hHash: BcryptHashHandle,
            pbInput: *const u8,
            cbInput: u32,
            dwFlags: u32,
        ) -> i32;
        fn BCryptFinishHash(
            hHash: BcryptHashHandle,
            pbOutput: *mut u8,
            cbOutput: u32,
            dwFlags: u32,
        ) -> i32;
        fn BCryptDestroyHash(hHash: BcryptHashHandle) -> i32;
        fn BCryptCloseAlgorithmProvider(hAlgorithm: BcryptAlgHandle, dwFlags: u32) -> i32;
    }

    pub struct Sha256 {
        alg: BcryptAlgHandle,
        hash: BcryptHashHandle,
    }

    impl Sha256 {
        pub fn new() -> Result<Self, String> {
            let alg_name: Vec<u16> = "SHA256".encode_utf16().chain(std::iter::once(0)).collect();
            let mut alg: BcryptAlgHandle = std::ptr::null_mut();
            let mut hash: BcryptHashHandle = std::ptr::null_mut();
            unsafe {
                let st = BCryptOpenAlgorithmProvider(&mut alg, alg_name.as_ptr(), std::ptr::null(), 0);
                if st != 0 || alg.is_null() {
                    return Err(format!("SHA-256 init failed (0x{st:08x})"));
                }
                let st2 = BCryptCreateHash(
                    alg,
                    &mut hash,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null(),
                    0,
                    0,
                );
                if st2 != 0 || hash.is_null() {
                    let _ = BCryptCloseAlgorithmProvider(alg, 0);
                    return Err(format!("SHA-256 hash create failed (0x{st2:08x})"));
                }
            }
            Ok(Self { alg, hash })
        }

        pub fn update(&mut self, data: &[u8]) -> Result<(), String> {
            if data.is_empty() {
                return Ok(());
            }
            let st = unsafe {
                BCryptHashData(self.hash, data.as_ptr(), data.len() as u32, 0)
            };
            if st != 0 {
                return Err(format!("SHA-256 update failed (0x{st:08x})"));
            }
            Ok(())
        }

        pub fn finish_hex(self) -> Result<String, String> {
            let mut digest = [0u8; 32];
            let st = unsafe {
                BCryptFinishHash(self.hash, digest.as_mut_ptr(), digest.len() as u32, 0)
            };
            if st != 0 {
                return Err(format!("SHA-256 finish failed (0x{st:08x})"));
            }
            let mut out = String::with_capacity(64);
            for b in digest {
                out.push_str(&format!("{b:02x}"));
            }
            Ok(out)
        }
    }

    impl Drop for Sha256 {
        fn drop(&mut self) {
            unsafe {
                if !self.hash.is_null() {
                    let _ = BCryptDestroyHash(self.hash);
                }
                if !self.alg.is_null() {
                    let _ = BCryptCloseAlgorithmProvider(self.alg, 0);
                }
            }
        }
    }
}

fn sanitize_installer_name(raw: Option<&str>, version: &str) -> String {
    let fallback = format!("InexLink-{version}-Setup.exe");
    let Some(name) = raw else {
        return fallback;
    };
    let clean: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if clean.to_ascii_lowercase().ends_with(".exe") && clean.len() >= 8 {
        clean
    } else {
        fallback
    }
}

/// Downloads the release installer to `%TEMP%`, verifies SHA-256 when provided, and launches it.
pub fn download_and_launch_installer(
    info: &UpdateCheck,
    on_progress: impl Fn(u8),
) -> Result<PathBuf, String> {
    let url = info
        .asset_url
        .as_deref()
        .ok_or_else(|| "No Windows installer asset found in this release.".to_string())?;
    if !is_allowed_download_url(url) {
        return Err("Refusing to download update from an untrusted URL.".to_string());
    }

    let file_name = sanitize_installer_name(info.asset_name.as_deref(), &info.latest_version);
    let temp_dir = std::env::temp_dir().join("InexLinkUpdate");
    std::fs::create_dir_all(&temp_dir).map_err(|e| format!("Cannot create temp folder: {e}"))?;
    let part_path = temp_dir.join(format!("{file_name}.part"));
    let final_path = temp_dir.join(&file_name);

    let agent = ureq::builder()
        .timeout(Duration::from_secs(120))
        .redirects(5)
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", &format!("InexLink/{APP_VERSION}"))
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let final_url = resp.get_url();
    if !is_allowed_download_url(final_url) {
        return Err("Refusing redirect to an untrusted download host.".to_string());
    }

    let content_len = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .or(info.asset_size)
        .unwrap_or(0);

    let mut reader = resp.into_reader();
    let mut file = File::create(&part_path).map_err(|e| format!("Cannot write installer: {e}"))?;
    #[cfg(target_os = "windows")]
    let mut hasher = cng_sha256::Sha256::new()?;

    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_pct = 255u8;

    let copy_res: Result<(), String> = (|| {
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Download interrupted: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("Disk write error: {e}"))?;
            #[cfg(target_os = "windows")]
            hasher.update(&buf[..n])?;
            downloaded += n as u64;
            if let Some(raw_pct) = downloaded.saturating_mul(100).checked_div(content_len) {
                let pct = raw_pct.min(100) as u8;
                if pct != last_pct {
                    last_pct = pct;
                    on_progress(pct);
                }
            }
        }
        file.flush().map_err(|e| format!("Flush error: {e}"))?;
        Ok(())
    })();

    drop(file);
    if let Err(e) = copy_res {
        let _ = std::fs::remove_file(&part_path);
        return Err(e);
    }

    if let Some(expected) = info.asset_sha256.as_deref() {
        #[cfg(target_os = "windows")]
        {
            let actual = hasher.finish_hex()?;
            if !actual.eq_ignore_ascii_case(expected) {
                let _ = std::fs::remove_file(&part_path);
                return Err("Installer checksum mismatch (SHA-256).".to_string());
            }
        }
    }

    if final_path.exists() {
        let _ = std::fs::remove_file(&final_path);
    }
    std::fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Failed to finalize installer: {e}"))?;

    Command::new(&final_path)
        .spawn()
        .map_err(|e| format!("Could not launch installer: {e}"))?;
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix() {
        assert!(is_newer("v2.0.9", "2.0.8"));
        assert!(is_newer("2.1.0", "2.0.9"));
        assert!(!is_newer("2.0.8", "v2.0.8"));
        assert!(!is_newer("1.9.9", "2.0.8"));
    }

    #[test]
    fn parses_release_asset_digest_and_validates_host() {
        let json = serde_json::json!({
            "tag_name": "v2.2.0",
            "html_url": "https://github.com/inrwxyz/inex-link/releases/tag/v2.2.0",
            "assets": [
                {
                    "name": "InexLinkCompanion.apk",
                    "browser_download_url": "https://github.com/inrwxyz/inex-link/releases/download/v2.2.0/InexLinkCompanion.apk",
                    "size": 1234
                },
                {
                    "name": "InexLink-2.2.0-Setup.exe",
                    "browser_download_url": "https://github.com/inrwxyz/inex-link/releases/download/v2.2.0/InexLink-2.2.0-Setup.exe",
                    "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                    "size": 6761724
                }
            ]
        });
        let info = parse_release_json(&json, "2.1.0");
        assert!(info.available);
        assert_eq!(info.latest_version, "2.2.0");
        assert_eq!(info.asset_name.as_deref(), Some("InexLink-2.2.0-Setup.exe"));
        assert!(info.asset_url.is_some());
        assert_eq!(info.asset_sha256.as_deref().map(str::len), Some(64));
        assert!(is_allowed_download_url(
            "https://github.com/inrwxyz/inex-link/releases/download/v2.2.0/InexLink-2.2.0-Setup.exe"
        ));
        assert!(is_allowed_download_url("https://objects.githubusercontent.com/foo"));
        assert!(!is_allowed_download_url("http://github.com/foo.exe"));
        assert!(!is_allowed_download_url("https://evil.example.com/setup.exe"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn cng_sha256_matches_known_vector() {
        let mut h = cng_sha256::Sha256::new().unwrap();
        h.update(b"abc").unwrap();
        assert_eq!(
            h.finish_hex().unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
