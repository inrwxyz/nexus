//! Lightweight GitHub Releases update checker (replaces tauri-plugin-updater).

use std::time::Duration;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str = "https://github.com/inrwxyz/nexus/releases";
const LATEST_API_URL: &str = "https://api.github.com/repos/inrwxyz/nexus/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateCheck {
    pub available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub error: Option<String>,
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

pub fn check_latest_release() -> UpdateCheck {
    let current = APP_VERSION.to_string();
    let agent = ureq::builder().timeout(Duration::from_secs(8)).build();
    let resp = agent
        .get(LATEST_API_URL)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", &format!("Nexus/{current}"))
        .call();

    match resp {
        Ok(r) => match r
            .into_string()
            .map_err(|e| e.to_string())
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).map_err(|e| e.to_string()))
        {
            Ok(v) => {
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
                    UpdateCheck {
                        available: false,
                        current_version: current,
                        latest_version: String::new(),
                        release_url: RELEASES_URL.to_string(),
                        error: Some("Empty release tag".to_string()),
                    }
                } else {
                    let clean_tag = tag.trim_start_matches(['v', 'V']).to_string();
                    UpdateCheck {
                        available: is_newer(&clean_tag, &current),
                        current_version: current,
                        latest_version: clean_tag,
                        release_url: url,
                        error: None,
                    }
                }
            }
            Err(e) => UpdateCheck {
                available: false,
                current_version: current,
                latest_version: String::new(),
                release_url: RELEASES_URL.to_string(),
                error: Some(e.to_string()),
            },
        },
        Err(e) => UpdateCheck {
            available: false,
            current_version: current,
            latest_version: String::new(),
            release_url: RELEASES_URL.to_string(),
            error: Some(e.to_string()),
        },
    }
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
}
