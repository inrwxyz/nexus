use std::process::Command;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use crate::browser;
use crate::safety;
use crate::wake_word::{norm, strip_phrases};
use crate::window_mgr::list_windows;


#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    pub id: String,
}

pub fn scan_apps() -> Vec<App> {
    let mut apps = Vec::new();

    let mut scan_dir = |base: std::path::PathBuf| {
        if !base.exists() {
            return;
        }
        let mut dirs = vec![base];
        while let Some(d) = dirs.pop() {
            if let Ok(entries) = std::fs::read_dir(&d) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        dirs.push(path);
                    } else if path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("lnk"))
                        .unwrap_or(false)
                    {
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            let name = stem.trim().to_string();
                            let id = path.to_string_lossy().to_string();
                            if !name.is_empty() && safety::app_allowed(&name, &id) {
                                apps.push(App { name, id });
                            }
                        }
                    }
                }
            }
        }
    };

    if let Ok(appdata) = std::env::var("APPDATA") {
        scan_dir(std::path::PathBuf::from(appdata).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Ok(programdata) = std::env::var("ProgramData") {
        scan_dir(std::path::PathBuf::from(programdata).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }

    let builtins = [
        ("Calculator", "calculator:"),
        ("Camera", "microsoft.windows.camera:"),
        ("Paint", "ms-paint:"),
        ("Photos", "ms-photos:"),
        ("Clock", "ms-clock:"),
        ("Notepad", "notepad.exe"),
    ];
    for (name, id) in builtins {
        if safety::app_allowed(name, id) {
            apps.push(App {
                name: name.to_string(),
                id: id.to_string(),
            });
        }
    }

    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    println!("📦 Scanned {} verified user apps at startup.", apps.len());
    apps
}

pub fn launch(a: &App) {
    let _ = Command::new("explorer.exe")
        .arg(&a.id)
        .spawn();
}

pub static LAST_YOUTUBE_VIDEOS: Mutex<Vec<String>> = Mutex::new(Vec::new());

const BROWSER_STEMS: &[&str] = &[
    "chrome", "msedge", "brave", "firefox", "opera", "vivaldi", "thorium", "arc", "waterfox",
];

unsafe fn process_image_path_for_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() {
        return None;
    }
    let mut pbuf = [0u16; 1024];
    let mut sz = pbuf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, 0, pbuf.as_mut_ptr(), &mut sz);
    CloseHandle(h);
    if ok != 0 && sz > 0 {
        Some(String::from_utf16_lossy(&pbuf[..sz as usize]))
    } else {
        None
    }
}

pub fn foreground_browser_exe() -> Option<(String, String)> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        let full = process_image_path_for_pid(pid)?;
        let stem = std::path::Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(norm)
            .unwrap_or_default();
        if BROWSER_STEMS.iter().any(|&b| stem == b) {
            Some((stem, full))
        } else {
            None
        }
    }
}

pub fn find_running_browser_exe(target_stem: Option<&str>) -> Option<(String, String)> {
    for w in list_windows() {
        let exe_stem = norm(&w.exe);
        let matched = match target_stem {
            Some(want) => exe_stem == want,
            None => BROWSER_STEMS.iter().any(|&b| exe_stem == b),
        };
        if matched {
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(w.hwnd, &mut pid);
                if let Some(full) = process_image_path_for_pid(pid) {
                    return Some((exe_stem, full));
                }
            }
        }
    }
    None
}

pub fn open_url_in_target_browser(service: &str, url: &str) {
    let _ = browser::open_url_with_profile(service, None, url);
}

pub fn contains_word_phrase(haystack: &str, phrase: &str) -> bool {
    let h = format!(" {haystack} ");
    let p = format!(" {phrase} ");
    h.contains(&p)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchIntent {
    pub service: String,
    pub query: String,
    pub profile: Option<String>,
}

fn strip_edge_search_connectors<'a>(tokens: &[&'a str]) -> Vec<&'a str> {
    let is_leading_prep = |w: &str| matches!(w, "for" | "about" | "please" | "karo" | "koro" | "dao");
    let is_trailing_conn = |w: &str| {
        matches!(
            w,
            "in" | "on" | "at" | "using" | "with" | "via" | "from" | "ei" | "for" | "about"
                | "please" | "karo" | "koro" | "dao" | "kardo"
        )
    };
    let mut start = 0usize;
    let mut end = tokens.len();
    while start < end && is_leading_prep(tokens[start]) {
        start += 1;
    }
    while end > start && is_trailing_conn(tokens[end - 1]) {
        end -= 1;
    }
    tokens[start..end].to_vec()
}

fn clean_profile_tokens(tokens: &[&str]) -> Option<String> {
    let mut start = 0usize;
    let mut end = tokens.len();
    while start < end
        && matches!(
            tokens[start],
            "open" | "launch" | "start" | "run" | "in" | "on" | "at" | "using" | "with"
                | "profile" | "profiles" | "account" | "user" | "browser" | "the" | "a" | "my"
                | "e" | "te" | "mein" | "me" | "par"
        )
    {
        start += 1;
    }
    while end > start
        && matches!(
            tokens[end - 1],
            "profile" | "profiles" | "account" | "user" | "browser" | "please" | "karo" | "koro"
                | "kardo" | "dao" | "kholo" | "e" | "te" | "mein" | "me" | "par" | "er" | "ka"
                | "wala"
        )
    {
        end -= 1;
    }
    if start >= end {
        None
    } else {
        Some(tokens[start..end].join(" "))
    }
}

fn extract_browser_search(
    norm_text: &str,
    b_start: usize,
    b_end: usize,
) -> (Option<String>, String) {
    let words: Vec<&str> = norm_text.split_whitespace().collect();

    // Compound form from chain merge: "open chrome <profile> and search <query>"
    for conn in ["and search", "and dhundo", "and khojo"] {
        if let Some(pos) = norm_text.find(&format!(" {conn}")) {
            let left_words: Vec<&str> = norm_text[..pos].split_whitespace().collect();
            let b_left_end = b_end.min(left_words.len());
            let mut prof_src: Vec<&str> = Vec::new();
            prof_src.extend_from_slice(&left_words[..b_start.min(left_words.len())]);
            prof_src.extend_from_slice(&left_words[b_left_end..]);
            let profile = clean_profile_tokens(&prof_src);

            let after = norm_text[pos + 1 + conn.len()..].trim();
            let right_words: Vec<&str> = after.split_whitespace().collect();
            let query = strip_edge_search_connectors(&right_words).join(" ");
            return (profile, query);
        }
    }

    let Some(s_idx) = words
        .iter()
        .position(|w| matches!(*w, "search" | "dhundo" | "khojo"))
    else {
        return (None, String::new());
    };

    if b_start >= s_idx {
        // Pattern: "search <query> in <browser> [<profile>]"
        let raw_q = if s_idx + 1 < b_start {
            strip_edge_search_connectors(&words[s_idx + 1..b_start])
        } else {
            strip_edge_search_connectors(&words[..s_idx])
        };
        let profile = clean_profile_tokens(&words[b_end..]);
        return (profile, raw_q.join(" "));
    }

    // Pattern: "[in] <browser> [<profile>] search <query>" (or SOV "<browser> <query> search koro")
    let after_search = strip_edge_search_connectors(&words[s_idx + 1..]);
    let between = &words[b_end..s_idx];
    if !after_search.is_empty() {
        let profile = clean_profile_tokens(between);
        return (profile, after_search.join(" "));
    }

    // SOV fallback (e.g. "chrome e <query> search koro")
    if between.first().copied() == Some("profile") && between.len() >= 2 {
        let prof = clean_profile_tokens(&between[..2]);
        let q = strip_edge_search_connectors(&between[2..]).join(" ");
        return (prof, q);
    }
    let clean_q: Vec<&str> = between
        .iter()
        .copied()
        .filter(|w| !matches!(*w, "e" | "a" | "te" | "mein" | "me" | "par"))
        .collect();
    (None, strip_edge_search_connectors(&clean_q).join(" "))
}

pub fn parse_full_search_intent_with_state(
    text: &str,
    _yt_open: bool,
    _sp_open: bool,
    _yt_session_active: bool,
) -> Option<SearchIntent> {
    let norm_text = norm(text);

    let is_search = norm_text.starts_with("search")
        || norm_text.contains(" search ")
        || norm_text.ends_with(" search")
        || norm_text.contains("dhundo")
        || norm_text.contains("khojo");

    if !is_search {
        return None;
    }

    let explicit_this_browser = contains_word_phrase(&norm_text, "this browser")
        || contains_word_phrase(&norm_text, "ei browser")
        || contains_word_phrase(&norm_text, "current browser")
        || contains_word_phrase(&norm_text, "active browser")
        || contains_word_phrase(&norm_text, "browser");

    let explicit_on_media = contains_word_phrase(&norm_text, "on youtube")
        || contains_word_phrase(&norm_text, "in youtube")
        || contains_word_phrase(&norm_text, "on spotify")
        || contains_word_phrase(&norm_text, "in spotify");

    // When a browser is explicitly named (e.g. "open chrome and search youtube"), keep the search
    // inside that browser unless the user explicitly said "on youtube" / "on spotify".
    if !explicit_on_media {
        if let Some((kind, b_start, b_end)) = browser::parse_browser_mention(&norm_text) {
            let (profile, query) = extract_browser_search(&norm_text, b_start, b_end);
            return Some(SearchIntent {
                service: kind.id().to_string(),
                query,
                profile,
            });
        }
    }

    if norm_text.contains("spotify") {
        let clean = strip_phrases(
            &norm_text,
            &[
                "open spotify", "spotify kholo", "open", "kholo", "and",
                "search", "dhundo", "khojo", "on spotify", "in spotify",
                "spotify mein", "spotify me", "spotify par", "spotify",
                "karo", "koro", "kardo", "kor", "kore", "dao", "please", "for", "about",
            ],
        );
        return Some(SearchIntent {
            service: "spotify".to_string(),
            query: clean.split_whitespace().collect::<Vec<_>>().join(" "),
            profile: None,
        });
    }

    if norm_text.contains("youtube") {
        let clean = strip_phrases(
            &norm_text,
            &[
                "open youtube", "youtube kholo", "open", "kholo", "and",
                "search", "dhundo", "khojo", "on youtube", "in youtube",
                "youtube mein", "youtube me", "youtube par", "youtube",
                "karo", "koro", "kardo", "kor", "kore", "dao", "please", "for", "about",
            ],
        );
        return Some(SearchIntent {
            service: "youtube".to_string(),
            query: clean.split_whitespace().collect::<Vec<_>>().join(" "),
            profile: None,
        });
    }

    if explicit_this_browser {
        let clean = strip_phrases(
            &norm_text,
            &[
                "search", "dhundo", "khojo", "in this browser", "on this browser",
                "this browser", "ei browser a", "ei browser e", "ei browser er", "ei browser",
                "current browser", "active browser", "in browser", "on browser",
                "browser mein", "browser me", "browser par", "browser a", "browser e", "browser",
                "karo", "koro", "kardo", "kor", "kore", "dao", "please", "for", "about",
            ],
        );
        return Some(SearchIntent {
            service: "active_browser".to_string(),
            query: clean.split_whitespace().collect::<Vec<_>>().join(" "),
            profile: None,
        });
    }

    if let Some((kind, b_start, b_end)) = browser::parse_browser_mention(&norm_text) {
        let (profile, query) = extract_browser_search(&norm_text, b_start, b_end);
        return Some(SearchIntent {
            service: kind.id().to_string(),
            query,
            profile,
        });
    }

    // Default for unqualified "search ...": always Browser Google search, even when Spotify/YouTube are open.
    let clean = strip_phrases(
        &norm_text,
        &[
            "search", "dhundo", "khojo", "on google", "in google", "google mein",
            "google me", "google par", "google", "karo", "koro", "kardo", "kor", "kore",
            "dao", "please", "for", "about",
        ],
    );
    Some(SearchIntent {
        service: "google".to_string(),
        query: clean.split_whitespace().collect::<Vec<_>>().join(" "),
        profile: None,
    })
}

pub fn parse_search_intent_with_state(
    text: &str,
    yt_open: bool,
    sp_open: bool,
    yt_session_active: bool,
) -> Option<(String, String)> {
    parse_full_search_intent_with_state(text, yt_open, sp_open, yt_session_active)
        .map(|intent| (intent.service, intent.query))
}

pub fn parse_full_search_intent(text: &str) -> Option<SearchIntent> {
    parse_full_search_intent_with_state(text, false, false, false)
}

// Parse search intent cleanly regardless of word order
pub fn parse_search_intent(text: &str) -> Option<(String, String)> {
    parse_full_search_intent(text).map(|intent| (intent.service, intent.query))
}

// ---------- window management (win32) ----------


pub fn launch_app_smart(a: &App) {
    println!("🚀 Launching: {}", a.name);
    launch(a);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_browser_profile_and_query_across_word_orders() {
        assert_eq!(
            parse_full_search_intent("open chrome gg and search tom and jerry"),
            Some(SearchIntent {
                service: "chrome".to_string(),
                query: "tom and jerry".to_string(),
                profile: Some("gg".to_string()),
            })
        );
        assert_eq!(
            parse_full_search_intent("open chrome profile ai heart and search rust"),
            Some(SearchIntent {
                service: "chrome".to_string(),
                query: "rust".to_string(),
                profile: Some("ai heart".to_string()),
            })
        );
        assert_eq!(
            parse_full_search_intent("open chrome and search cats"),
            Some(SearchIntent {
                service: "chrome".to_string(),
                query: "cats".to_string(),
                profile: None,
            })
        );
        assert_eq!(
            parse_full_search_intent("search weather in dhaka on edge profile work"),
            Some(SearchIntent {
                service: "msedge".to_string(),
                query: "weather in dhaka".to_string(),
                profile: Some("work".to_string()),
            })
        );
        assert_eq!(
            parse_full_search_intent("in firefox default search release notes"),
            Some(SearchIntent {
                service: "firefox".to_string(),
                query: "release notes".to_string(),
                profile: Some("default".to_string()),
            })
        );
        assert_eq!(
            parse_full_search_intent("search rust tauri on chrome don't open it"),
            Some(SearchIntent {
                service: "chrome".to_string(),
                query: "rust tauri".to_string(),
                profile: Some("don t open it".to_string()),
            })
        );
    }
}
