//! Offline Chromium (`Local State`) and Firefox (`profiles.ini`) profile parsing and fuzzy matching.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde_json::Value;

use super::{BrowserKind, BrowserProfile};
use crate::wake_word::{norm, score};

fn strip_trailing_digits_key(key: &str) -> (&str, u32) {
    let mut split = key.len();
    for (idx, c) in key.char_indices().rev() {
        if c.is_ascii_digit() {
            split = idx;
        } else {
            break;
        }
    }
    let prefix = key[..split].trim();
    let num = key[split..].parse::<u32>().unwrap_or(u32::MAX);
    (prefix, num)
}

/// Parses Chromium `Local State` JSON (`profile.info_cache` + `profile.profiles_order`) into
/// ordered profiles, placing the user's first startup profile at index 0.
pub fn parse_chromium_local_state(json_str: &str) -> Vec<BrowserProfile> {
    let Ok(root) = serde_json::from_str::<Value>(json_str) else {
        return Vec::new();
    };
    let Some(profile_obj) = root.get("profile").and_then(Value::as_object) else {
        return Vec::new();
    };
    let Some(cache) = profile_obj.get("info_cache").and_then(Value::as_object) else {
        return Vec::new();
    };

    let mut ordered_keys: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let push_key = |k: &str, out: &mut Vec<String>, s: &mut HashSet<String>| {
        if !matches!(k, "Guest Profile" | "System Profile")
            && cache.contains_key(k)
            && s.insert(k.to_string())
        {
            out.push(k.to_string());
        }
    };

    if let Some(arr) = profile_obj.get("profiles_order").and_then(Value::as_array) {
        for item in arr {
            if let Some(k) = item.as_str() {
                push_key(k, &mut ordered_keys, &mut seen);
            }
        }
    }

    if ordered_keys.is_empty() && cache.contains_key("Default") {
        push_key("Default", &mut ordered_keys, &mut seen);
    }

    if let Some(arr) = profile_obj.get("last_active_profiles").and_then(Value::as_array) {
        for item in arr {
            if let Some(k) = item.as_str() {
                push_key(k, &mut ordered_keys, &mut seen);
            }
        }
    }

    if let Some(last_used) = profile_obj.get("last_used").and_then(Value::as_str) {
        push_key(last_used, &mut ordered_keys, &mut seen);
    }

    let mut rest: Vec<String> = cache
        .keys()
        .filter(|k| !matches!(k.as_str(), "Guest Profile" | "System Profile") && !seen.contains(*k))
        .cloned()
        .collect();
    rest.sort_by(|a, b| {
        let a_default = a == "Default";
        let b_default = b == "Default";
        b_default.cmp(&a_default).then_with(|| {
            let (ap, an) = strip_trailing_digits_key(a);
            let (bp, bn) = strip_trailing_digits_key(b);
            ap.cmp(bp).then(an.cmp(&bn)).then(a.cmp(b))
        })
    });
    for k in rest {
        ordered_keys.push(k);
    }

    ordered_keys
        .into_iter()
        .enumerate()
        .filter_map(|(idx, id)| {
            let entry = cache.get(&id)?.as_object()?;
            let s = |field: &str| {
                entry
                    .get(field)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            Some(BrowserProfile {
                name: s("name"),
                shortcut_name: s("shortcut_name"),
                gaia_name: s("gaia_name"),
                id,
                is_first: idx == 0,
            })
        })
        .collect()
}

/// Parses Mozilla `profiles.ini` (Firefox / Waterfox), keeping all user profiles and moving the
/// install-default or `[Profile0]` entry to index 0 (`is_first = true`).
pub fn parse_firefox_profiles_ini(ini_str: &str) -> Vec<BrowserProfile> {
    let mut section = String::new();
    let mut sections: Vec<(String, HashMap<String, String>)> = Vec::new();
    let mut cur_map: HashMap<String, String> = HashMap::new();

    for raw_line in ini_str.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            if !section.is_empty() {
                sections.push((std::mem::take(&mut section), std::mem::take(&mut cur_map)));
            }
            section = line[1..line.len() - 1].trim().to_string();
        } else if let Some((k, v)) = line.split_once('=') {
            cur_map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if !section.is_empty() {
        sections.push((section, cur_map));
    }

    let mut install_defaults: Vec<String> = Vec::new();
    let mut raw_profiles: Vec<(BrowserProfile, String, bool)> = Vec::new();

    for (sec_name, map) in sections {
        if sec_name.starts_with("Install") {
            if let Some(def_path) = map.get("Default") {
                let npath = def_path.replace('\\', "/").to_ascii_lowercase();
                if !npath.is_empty() {
                    install_defaults.push(npath);
                }
            }
            continue;
        }
        if sec_name.starts_with("Profile") {
            let name = map.get("Name").map(|s| s.trim()).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let path_val = map
                .get("Path")
                .map(|s| s.replace('\\', "/").to_ascii_lowercase())
                .unwrap_or_default();
            let marked_default = map.get("Default").map(|v| v == "1").unwrap_or(false);
            raw_profiles.push((
                BrowserProfile {
                    id: name.to_string(),
                    name: name.to_string(),
                    shortcut_name: path_val.clone(),
                    gaia_name: String::new(),
                    is_first: false,
                },
                path_val,
                marked_default,
            ));
        }
    }

    if raw_profiles.is_empty() {
        return Vec::new();
    }

    let first_idx = raw_profiles
        .iter()
        .position(|(_, path, _)| !path.is_empty() && install_defaults.iter().any(|d| d == path))
        .or_else(|| raw_profiles.iter().position(|(_, _, def)| *def))
        .unwrap_or(0);

    let mut profiles: Vec<BrowserProfile> = raw_profiles.into_iter().map(|(p, _, _)| p).collect();
    if first_idx != 0 {
        let first = profiles.remove(first_idx);
        profiles.insert(0, first);
    }
    profiles[0].is_first = true;
    profiles
}

pub(super) fn clean_profile_query(raw: &str) -> String {
    let n = norm(raw);
    let words: Vec<&str> = n.split_whitespace().collect();
    let mut start = 0usize;
    let mut end = words.len();
    while start < end
        && matches!(
            words[start],
            "profile" | "profiles" | "account" | "user" | "browser" | "open" | "switch"
                | "focus" | "show" | "launch" | "start" | "run" | "to" | "on" | "in" | "at"
                | "using" | "with" | "the" | "a" | "an" | "my" | "use" | "e" | "te"
        )
    {
        start += 1;
    }
    while end > start
        && matches!(
            words[end - 1],
            "profile" | "profiles" | "account" | "user" | "browser" | "please" | "kholo"
                | "karo" | "koro" | "dao" | "er" | "ka" | "wala" | "e" | "te"
        )
    {
        end -= 1;
    }
    words[start..end].join(" ")
}

fn phonetic_skeleton(word: &str) -> String {
    let replaced = word
        .replace("ph", "f")
        .replace("heart", "hart")
        .replace("ee", "i")
        .replace("ea", "a")
        .replace("oo", "u");
    let mut out = String::with_capacity(replaced.len());
    let chars: Vec<char> = replaced.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c == 'h' && i > 0 {
            continue;
        }
        if out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out
}

fn profile_match_score(query: &str, cand: &str) -> f64 {
    let q = norm(query);
    let c = norm(cand);
    if q.is_empty() || c.is_empty() {
        return 0.0;
    }
    if q == c {
        return 1.0;
    }

    let q_ns: String = q.chars().filter(|ch| !ch.is_whitespace()).collect();
    let c_ns: String = c.chars().filter(|ch| !ch.is_whitespace()).collect();
    if !q_ns.is_empty() && q_ns == c_ns {
        return 0.99;
    }

    let mut best = score(&q, &c).min(0.97);
    if q.len() >= 2 && c.split_whitespace().any(|w| w == q) {
        best = best.max(0.96);
    }

    let qw: Vec<&str> = q.split_whitespace().collect();
    let cw: Vec<&str> = c.split_whitespace().collect();
    if qw.len() >= 2 && qw.len() == cw.len() {
        let word_sum: f64 = qw
            .iter()
            .zip(cw.iter())
            .map(|(a, b)| {
                if a == b {
                    1.0
                } else {
                    let s1 = strsim::jaro_winkler(a, b);
                    let pa = phonetic_skeleton(a);
                    let pb = phonetic_skeleton(b);
                    let s2 = if pa == pb && !pa.is_empty() {
                        0.93
                    } else {
                        strsim::jaro_winkler(&pa, &pb) * 0.92
                    };
                    s1.max(s2)
                }
            })
            .sum();
        let mean = word_sum / qw.len() as f64;
        if qw[0] == cw[0] && mean >= 0.78 {
            best = best.max(mean);
        }
    }

    best
}

fn candidate_strings(p: &BrowserProfile) -> Vec<String> {
    let mut cands = Vec::with_capacity(6);
    for raw in [&p.name, &p.shortcut_name, &p.gaia_name, &p.id] {
        if !raw.is_empty() {
            cands.push(raw.clone());
        }
    }
    if let Some(open) = p.shortcut_name.find('(') {
        if let Some(close) = p.shortcut_name[open + 1..].find(')') {
            let inner = p.shortcut_name[open + 1..open + 1 + close].trim();
            if !inner.is_empty() {
                cands.push(inner.to_string());
            }
        }
    }
    cands
}

/// Resolves a spoken profile phrase (name, shortcut suffix, `"first"`, `"second"`, etc.) against `profiles`.
pub fn resolve_profile<'a>(
    profiles: &'a [BrowserProfile],
    raw_query: &str,
) -> Option<&'a BrowserProfile> {
    if profiles.is_empty() {
        return None;
    }
    let clean = clean_profile_query(raw_query);
    if clean.is_empty() {
        return None;
    }

    match clean.as_str() {
        "first" | "1st" | "1" | "primary" | "main" => return profiles.first(),
        "second" | "2nd" | "2" => return profiles.get(1),
        "third" | "3rd" | "3" => return profiles.get(2),
        "fourth" | "4th" | "4" => return profiles.get(3),
        _ => {}
    }

    let mut best_idx = None;
    let mut best_sc = 0.0f64;
    for (i, p) in profiles.iter().enumerate() {
        for cand in candidate_strings(p) {
            let sc = profile_match_score(&clean, &cand);
            if sc > best_sc {
                best_sc = sc;
                best_idx = Some(i);
            }
        }
    }

    if best_sc >= 0.78 {
        best_idx.and_then(|i| profiles.get(i))
    } else if clean == "default" {
        profiles.first()
    } else {
        None
    }
}

pub fn load_profiles(kind: BrowserKind) -> Vec<BrowserProfile> {
    let spec = kind.spec();
    if let Some(rel) = spec.chromium_user_data_local {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let path = PathBuf::from(local).join(rel).join("Local State");
            if let Ok(raw) = std::fs::read_to_string(path) {
                return parse_chromium_local_state(&raw);
            }
        }
    }
    if let Some(rel) = spec.gecko_ini_roaming {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let path = PathBuf::from(appdata).join(rel);
            if let Ok(raw) = std::fs::read_to_string(path) {
                return parse_firefox_profiles_ini(&raw);
            }
        }
    }
    if kind == BrowserKind::Arc {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let pkgs = PathBuf::from(local).join("Packages");
            if let Ok(entries) = std::fs::read_dir(pkgs) {
                for entry in entries.flatten() {
                    let fname = entry.file_name().to_string_lossy().to_string();
                    if fname.starts_with("TheBrowserCompany.Arc_") {
                        let path = entry.path().join(r"LocalCache\Local\Arc\User Data\Local State");
                        if let Ok(raw) = std::fs::read_to_string(path) {
                            return parse_chromium_local_state(&raw);
                        }
                    }
                }
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CHROME_LOCAL_STATE: &str = r#"{
        "profile": {
            "info_cache": {
                "Profile 4": { "name": "GG", "shortcut_name": "inex (GG)", "gaia_name": "inex" },
                "Profile 5": { "name": "don,t open it", "shortcut_name": "don,t open it", "gaia_name": "" },
                "Profile 7": { "name": "ai jaht", "shortcut_name": "Hexlocal (ai jaht)", "gaia_name": "Hexlocal" },
                "Guest Profile": { "name": "Guest", "shortcut_name": "", "gaia_name": "" }
            },
            "last_used": "Profile 4",
            "profiles_order": ["Profile 4", "Profile 5", "Profile 7"]
        }
    }"#;

    const SAMPLE_FIREFOX_INI: &str = r#"
[General]
StartWithLastProfile=1
Version=2

[Profile0]
Name=default-release
IsRelative=1
Path=Profiles/gitwswh3.default-release
ShowSelector=1

[Install308046B0AF4A39CB]
Default=Profiles/gitwswh3.default-release
Locked=1

[Profile1]
Name=default
IsRelative=1
Path=Profiles/9e1pzxi3.default
Default=1
"#;

    #[test]
    fn parses_chromium_profiles_respecting_order_and_skipping_guest() {
        let profiles = parse_chromium_local_state(SAMPLE_CHROME_LOCAL_STATE);
        assert_eq!(profiles.len(), 3);
        assert_eq!(profiles[0].id, "Profile 4");
        assert!(profiles[0].is_first);
        assert_eq!(profiles[1].id, "Profile 5");
        assert!(!profiles[1].is_first);
        assert_eq!(profiles[2].id, "Profile 7");
    }

    #[test]
    fn resolves_chrome_profiles_across_punctuation_and_stt_variants() {
        let profiles = parse_chromium_local_state(SAMPLE_CHROME_LOCAL_STATE);
        assert_eq!(resolve_profile(&profiles, "gg").map(|p| p.id.as_str()), Some("Profile 4"));
        assert_eq!(
            resolve_profile(&profiles, "don't open it").map(|p| p.id.as_str()),
            Some("Profile 5")
        );
        assert_eq!(
            resolve_profile(&profiles, "profile ai heart").map(|p| p.id.as_str()),
            Some("Profile 7")
        );
        assert_eq!(
            resolve_profile(&profiles, "first profile").map(|p| p.id.as_str()),
            Some("Profile 4")
        );
        assert_eq!(
            resolve_profile(&profiles, "second profile").map(|p| p.id.as_str()),
            Some("Profile 5")
        );
        assert_eq!(resolve_profile(&profiles, "chrome remote desktop"), None);
    }

    #[test]
    fn parses_firefox_profiles_with_install_default_first() {
        let profiles = parse_firefox_profiles_ini(SAMPLE_FIREFOX_INI);
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].name, "default-release");
        assert!(profiles[0].is_first);
        assert_eq!(profiles[1].name, "default");
        assert_eq!(
            resolve_profile(&profiles, "default").map(|p| p.name.as_str()),
            Some("default")
        );
    }
}
