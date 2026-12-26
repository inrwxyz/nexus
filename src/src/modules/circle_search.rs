// modules/circle_search.rs — Modular "Circle to Search" backend coordinator.
// Pure Rust Win32 + Direct2D fullscreen overlay (zero WebView2 overhead).

#[path = "cs/browser.rs"]
mod browser;
#[path = "cs/capture.rs"]
pub mod capture;
#[path = "cs/hotkey.rs"]
mod hotkey;
#[path = "cs/lens.rs"]
mod lens;
#[path = "cs/music.rs"]
mod music;
#[path = "cs/ocr.rs"]
pub mod ocr;
#[path = "cs/overlay_ui.rs"]
mod overlay_ui;
#[path = "cs/shazam.rs"]
mod shazam;
#[path = "cs/smart_popup.rs"]
pub mod smart_popup;
#[path = "cs/trigger_pill.rs"]
mod trigger_pill;
#[path = "cs/translate.rs"]
mod translate;
#[path = "cs/voice_cmd.rs"]
mod voice_cmd;

use crate::settings::{unlock_boot, AuraSettings};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use std::time::Duration;
use translate::*;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

pub use voice_cmd::parse_voice_overlay_command;

struct Runtime {
    frozen: Mutex<Option<capture::FrozenFrame>>,
    settings: Mutex<AuraSettings>,
    shared_settings: Mutex<Option<Arc<Mutex<AuraSettings>>>>,
    overlay_spawning: AtomicBool,
}

fn rt() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| Runtime {
        frozen: Mutex::new(None),
        settings: Mutex::new(AuraSettings::default()),
        shared_settings: Mutex::new(None),
        overlay_spawning: AtomicBool::new(false),
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct CircleSearchStatus {
    pub active: bool,
    pub enabled: bool,
    pub hotkey: String,
    pub hotkey_registered: bool,
    pub hotkey_error: Option<String>,
    pub on_screen_trigger: bool,
    pub default_action: String,
    pub target_lang: String,
    pub translate_mode: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SelectionResult {
    pub width: u32,
    pub height: u32,
    pub mode: String,
    pub text: String,
    pub lines: Vec<String>,
    pub line_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VisualSearchResult {
    pub ok: bool,
    pub opened_direct: bool,
    pub clipboard_ready: bool,
    pub url: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslatedLine {
    pub source_text: String,
    pub translated_text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub bg_color: String,
    pub fg_color: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslationResult {
    pub ok: bool,
    pub source_text: String,
    pub translated_text: String,
    pub detected_lang: String,
    pub target_lang: String,
    pub translate_url: String,
    pub lines: Vec<TranslatedLine>,
    pub error: Option<String>,
}

fn trigger_callback() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {
        spawn_circle_search_overlay();
    })
}

fn is_active_now(s: &AuraSettings) -> bool {
    s.module_should_run_now("search")
}

/// Stores the app-wide shared settings handle so floating-toolbar drags & menu toggles stay in sync.
pub fn bind_shared_settings(shared: Arc<Mutex<AuraSettings>>) {
    *rt().shared_settings.lock().unwrap() = Some(shared);
}

/// Persists the preferred browser selected from the Smart Search popup switcher.
pub fn save_search_browser(browser_id: String) {
    let mut s = if let Some(shared) = rt().shared_settings.lock().unwrap().as_ref() {
        let mut g = shared.lock().unwrap();
        g.home.search_browser = browser_id;
        g.clone()
    } else {
        let mut loaded = crate::settings::load_settings();
        loaded.home.search_browser = browser_id;
        loaded
    };
    crate::settings::save_settings(&mut s);
    *rt().settings.lock().unwrap() = s;
}

/// Called once on app startup.
pub fn init(initial_settings: &AuraSettings) {
    sync_with_settings(initial_settings, false);
}

/// Call whenever settings are updated interactively or after unlocking boot.
pub fn sync_with_settings(settings: &AuraSettings, user_interacted: bool) {
    if user_interacted {
        unlock_boot();
    }
    let mut normalized = settings.clone();
    normalized.normalize();
    *rt().settings.lock().unwrap() = normalized.clone();

    let active = is_active_now(&normalized);
    let cb = trigger_callback();

    let _ = hotkey::sync(active, &normalized.circle_search.hotkey, cb.clone());
    let tb_cfg = trigger_pill::ToolbarConfig {
        enabled: normalized.circle_search.on_screen_trigger,
        edge: normalized.home.toolbar_edge.clone(),
        offset: normalized.home.toolbar_offset,
        auto_hide: normalized.home.toolbar_auto_hide,
        is_light: crate::ui::theme::Theme::from_mode(&normalized.theme_mode).is_light,
        quick_links_enabled: !normalized.home.quick_links.is_empty(),
        apps_enabled: !normalized.home.pinned_apps.is_empty(),
        pinned_apps: normalized.home.pinned_apps.clone(),
        apps_rail_visible: normalized.home.apps_rail_visible,
        shortcuts: normalized.home.shortcuts.clone(),
        quick_links_browser: normalized.home.browser.clone(),
        search_browser: normalized.home.search_browser.clone(),
        quick_links: normalized
            .home
            .quick_links
            .iter()
            .map(|l| (l.label.clone(), l.url.clone()))
            .collect(),
    };
    let cbs = trigger_pill::ToolbarCallbacks {
        on_circle_search: cb,
        on_open_nexus: Arc::new(crate::ui::request_show_window),
        on_layout_changed: Arc::new(|edge, offset, auto_hide| {
            let mut s = if let Some(shared) = rt().shared_settings.lock().unwrap().as_ref() {
                let mut g = shared.lock().unwrap();
                g.home.toolbar_edge = edge.clone();
                g.home.toolbar_offset = offset;
                g.home.toolbar_auto_hide = auto_hide;
                g.clone()
            } else {
                let mut loaded = crate::settings::load_settings();
                loaded.home.toolbar_edge = edge;
                loaded.home.toolbar_offset = offset;
                loaded.home.toolbar_auto_hide = auto_hide;
                loaded
            };
            crate::settings::save_settings(&mut s);
            *rt().settings.lock().unwrap() = s;
        }),
        on_hide_toolbar: Arc::new(|| {
            let mut s = if let Some(shared) = rt().shared_settings.lock().unwrap().as_ref() {
                let mut g = shared.lock().unwrap();
                g.circle_search.on_screen_trigger = false;
                g.clone()
            } else {
                let mut loaded = crate::settings::load_settings();
                loaded.circle_search.on_screen_trigger = false;
                loaded
            };
            crate::settings::save_settings(&mut s);
            *rt().settings.lock().unwrap() = s;
            trigger_pill::set_enabled(false, trigger_callback());
        }),
        on_open_add_app: Arc::new(|| {
            crate::events::emit_open_add_app();
        }),
    };
    trigger_pill::sync_toolbar(tb_cfg, cbs);

    if !active {
        music::destroy_music_pill();
        if overlay_ui::is_open() {
            hide_and_destroy_overlay();
        } else {
            trim_working_set();
        }
    }
}

fn trim_working_set() {
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

fn spawn_circle_search_overlay() {
    if overlay_ui::is_open() {
        overlay_ui::focus_existing();
        return;
    }
    if rt()
        .overlay_spawning
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    // Hide the tiny on-screen trigger handle briefly before BitBlt runs.
    trigger_pill::set_capture_hidden(true);
    std::thread::sleep(Duration::from_millis(25));

    let frame = match capture::capture_active_monitor() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Circle to Search capture failed: {e}");
            trigger_pill::set_capture_hidden(false);
            rt().overlay_spawning.store(false, Ordering::SeqCst);
            return;
        }
    };

    let ui_frame = capture::FrozenFrame {
        width: frame.width,
        height: frame.height,
        monitor_left: frame.monitor_left,
        monitor_top: frame.monitor_top,
        scale: frame.scale,
        bgra: frame.bgra.clone(),
    };
    *rt().frozen.lock().unwrap() = Some(frame);

    let s = rt().settings.lock().unwrap().clone();
    let on_closed = Arc::new(|| {
        *rt().frozen.lock().unwrap() = None;
        rt().overlay_spawning.store(false, Ordering::SeqCst);
        trigger_pill::set_capture_hidden(false);
        trim_working_set();
    });

    overlay_ui::spawn_overlay(
        ui_frame,
        s.circle_search.default_action,
        s.circle_search.target_lang,
        s.circle_search.translate_mode,
        on_closed,
    );
    rt().overlay_spawning.store(false, Ordering::SeqCst);
}

pub(crate) fn hide_and_destroy_overlay() {
    overlay_ui::close_overlay();
    *rt().frozen.lock().unwrap() = None;
    rt().overlay_spawning.store(false, Ordering::SeqCst);
    trigger_pill::set_capture_hidden(false);
    std::thread::spawn(|| {
        trim_working_set();
        std::thread::sleep(Duration::from_millis(120));
        trim_working_set();
    });
}

pub fn is_overlay_open() -> bool {
    overlay_ui::is_open()
}

pub(crate) fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub(crate) fn crop_or_full(
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<(u32, u32, u32, u32, Vec<u8>), String> {
    let g = rt().frozen.lock().unwrap();
    let frame = g
        .as_ref()
        .ok_or_else(|| "Frozen screen frame expired".to_string())?;
    if width == 0 || height == 0 {
        let (cw, ch, bgra) = frame.crop_bgra(0, 0, frame.width, frame.height)?;
        Ok((0, 0, cw, ch, bgra))
    } else {
        let ox = x.min(frame.width.saturating_sub(1));
        let oy = y.min(frame.height.saturating_sub(1));
        let (cw, ch, bgra) = frame.crop_bgra(ox, oy, width, height)?;
        Ok((ox, oy, cw, ch, bgra))
    }
}

pub fn trigger_circle_search() -> Result<(), String> {
    unlock_boot();
    {
        let s = rt().settings.lock().unwrap();
        if !s.module_enabled("search") {
            return Err("Circle to Search module is currently turned off".to_string());
        }
    }
    std::thread::spawn(spawn_circle_search_overlay);
    Ok(())
}

/// Launches desktop audio + SMTC song recognition directly from the edge toolbar.
pub fn trigger_music_search() {
    unlock_boot();
    crate::runtime::spawn(async {
        let _ = music::recognize_desktop_music_impl().await;
    });
}

pub async fn process_circle_selection(
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    mode: String,
) -> Result<SelectionResult, String> {
    let (ox, oy, cw, ch, bgra) = crop_or_full(x, y, width, height)?;
    let mode_clone = mode.clone();
    crate::runtime::spawn_blocking(move || match ocr::extract_text_offline(cw, ch, &bgra, ox, oy) {
        Ok(out) => SelectionResult {
            width: cw,
            height: ch,
            mode: mode_clone,
            text: out.text,
            lines: out.lines,
            line_count: out.line_count,
            error: None,
        },
        Err(e) => SelectionResult {
            width: cw,
            height: ch,
            mode: mode_clone,
            text: String::new(),
            lines: Vec::new(),
            line_count: 0,
            error: Some(e),
        },
    })
    .await
    .map_err(|e| format!("OCR worker error: {e}"))
}

pub async fn translate_selection(
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    target_lang: String,
) -> Result<TranslationResult, String> {
    let tl = if target_lang.trim().is_empty() {
        "en".to_string()
    } else {
        target_lang.trim().to_string()
    };

    let (ox, oy, cw, ch, bgra) = crop_or_full(x, y, width, height)?;
    let ocr_out = crate::runtime::spawn_blocking(move || {
        ocr::extract_text_offline(cw, ch, &bgra, ox, oy)
    })
    .await
    .map_err(|e| format!("OCR worker error: {e}"))??;

    let src_text = ocr_out.text.trim().to_string();
    if src_text.is_empty() || ocr_out.line_boxes.is_empty() {
        return Ok(TranslationResult {
            ok: false,
            source_text: String::new(),
            translated_text: String::new(),
            detected_lang: String::new(),
            target_lang: tl,
            translate_url: String::new(),
            lines: Vec::new(),
            error: Some("No readable text found in selected region".to_string()),
        });
    }

    let client = translate_http_client()?;

    let mut active_boxes: Vec<&ocr::OcrLineBox> = ocr_out
        .line_boxes
        .iter()
        .filter(|item| !is_ocr_noise_line(&item.text))
        .collect();
    if active_boxes.is_empty() {
        active_boxes = ocr_out.line_boxes.iter().collect();
    }

    let mut unique_texts: Vec<String> = Vec::new();
    let mut index_map: HashMap<String, usize> = HashMap::new();
    let mut line_indices: Vec<usize> = Vec::with_capacity(active_boxes.len());

    for item in &active_boxes {
        let normalized = item.text.replace(['\r', '\n'], " ").trim().to_string();
        let key = if normalized.is_empty() {
            item.text.clone()
        } else {
            normalized
        };
        let idx = match index_map.get(&key) {
            Some(&existing) => existing,
            None => {
                let next = unique_texts.len();
                index_map.insert(key.clone(), next);
                unique_texts.push(key);
                next
            }
        };
        line_indices.push(idx);
    }

    let (translated_unique, detected_lang, first_err) =
        translate_unique_lines(client, &unique_texts, &tl).await;

    let q_enc = url_encode_query(&src_text);
    let browser_url = format!(
        "https://translate.google.com/?sl=auto&tl={}&text={}&op=translate",
        url_encode_query(&tl),
        q_enc
    );

    let succeeded = translated_unique.iter().filter(|x| x.is_some()).count();
    if succeeded == 0 {
        return Ok(TranslationResult {
            ok: false,
            source_text: src_text,
            translated_text: String::new(),
            detected_lang,
            target_lang: tl,
            translate_url: browser_url,
            lines: Vec::new(),
            error: Some(
                first_err.unwrap_or_else(|| "Translation service unreachable".to_string()),
            ),
        });
    }

    let mut raw_lines = Vec::with_capacity(active_boxes.len());
    for (box_item, &u_idx) in active_boxes.iter().zip(line_indices.iter()) {
        let translated_text = translated_unique[u_idx]
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&box_item.text)
            .to_string();
        raw_lines.push(TranslatedLine {
            source_text: box_item.text.clone(),
            translated_text,
            x: box_item.x,
            y: box_item.y,
            width: box_item.width,
            height: box_item.height,
            bg_color: box_item.bg_color.clone(),
            fg_color: box_item.fg_color.clone(),
        });
    }

    let changed_count = raw_lines
        .iter()
        .filter(|l| {
            !l.translated_text
                .trim()
                .eq_ignore_ascii_case(l.source_text.trim())
        })
        .count();
    let lines: Vec<TranslatedLine> = if changed_count > 0 {
        raw_lines
            .into_iter()
            .filter(|l| {
                !l.translated_text
                    .trim()
                    .eq_ignore_ascii_case(l.source_text.trim())
            })
            .collect()
    } else {
        raw_lines
    };

    let translated_full = lines
        .iter()
        .map(|l| l.translated_text.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    Ok(TranslationResult {
        ok: !translated_full.trim().is_empty(),
        source_text: src_text,
        translated_text: translated_full,
        detected_lang,
        target_lang: tl,
        translate_url: browser_url,
        lines,
        error: None,
    })
}

pub fn open_overlay_from_voice() -> Result<(), String> {
    unlock_boot();
    {
        let s = rt().settings.lock().unwrap();
        if !s.module_enabled("search") {
            return Err("Circle to Search module is currently turned off in Settings".to_string());
        }
    }
    std::thread::spawn(spawn_circle_search_overlay);
    Ok(())
}

pub fn close_overlay_from_voice() -> bool {
    hide_and_destroy_overlay();
    true
}

pub fn handle_voice_command(lnorm: &str) -> Result<bool, String> {
    let Some(turn_on) = parse_voice_overlay_command(lnorm, is_overlay_open()) else {
        return Ok(false);
    };
    if turn_on {
        open_overlay_from_voice()?;
        println!("🎯 Voice: Opening Circle to Search overlay");
        Ok(true)
    } else {
        let closed = close_overlay_from_voice();
        println!("❎ Voice: Closing Circle to Search overlay ({closed})");
        Ok(closed)
    }
}

pub fn copy_circle_text(text: String) -> bool {
    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = utf16.len() * 2;
    unsafe {
        if OpenClipboard(std::ptr::null_mut() as HWND) != 0 {
            EmptyClipboard();
            let h_mem = GlobalAlloc(0x0002, bytes);
            if !h_mem.is_null() {
                let ptr = GlobalLock(h_mem) as *mut u16;
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                    GlobalUnlock(h_mem);
                    SetClipboardData(13, h_mem);
                }
            }
            CloseClipboard();
            return true;
        }
    }
    false
}

pub fn search_circle_text(query: String) -> Result<(), String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("Empty query".to_string());
    }
    let url = format!(
        "https://www.google.com/search?q={}",
        url_encode_query(trimmed)
    );
    hide_and_destroy_overlay();
    browser::open_url(&url)
}

pub fn validate_hotkey(combo: &str) -> Result<String, String> {
    hotkey::parse_hotkey(combo).map(|(_, _, norm)| norm)
}

pub fn set_hotkey_paused(paused: bool) -> CircleSearchStatus {
    let _ = hotkey::set_paused(paused);
    get_circle_search_status()
}

pub fn get_circle_search_status() -> CircleSearchStatus {
    let s = rt().settings.lock().unwrap().clone();
    let hk = hotkey::current_status();
    CircleSearchStatus {
        active: is_active_now(&s),
        enabled: s.module_enabled("search"),
        hotkey: s.circle_search.hotkey,
        hotkey_registered: hk.registered,
        hotkey_error: hk.error,
        on_screen_trigger: s.circle_search.on_screen_trigger,
        default_action: s.circle_search.default_action,
        target_lang: s.circle_search.target_lang,
        translate_mode: s.circle_search.translate_mode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_google_translate_payloads() {
        let gtx: serde_json::Value = serde_json::json!([
            [["হ্যালো\n", "Hello\n", null], ["বিশ্ব", "world", null]],
            null,
            "en"
        ]);
        let (tr1, det1) = parse_google_translate_json(&gtx).unwrap();
        assert_eq!(tr1, "হ্যালো\nবিশ্ব");
        assert_eq!(det1, "en");

        let chrome_ex: serde_json::Value = serde_json::json!([["সেটিংস মেনু", "en"]]);
        let (tr2, det2) = parse_google_translate_json(&chrome_ex).unwrap();
        assert_eq!(tr2, "সেটিংস মেনু");
        assert_eq!(det2, "en");

        let empty_payload: serde_json::Value = serde_json::json!([[], null, "en"]);
        assert!(parse_google_translate_json(&empty_payload).is_err());
    }

    #[test]
    fn lowercase_retry_triggers_only_for_unchanged_caps() {
        assert!(needs_lowercase_retry("DOWNLOAD", "DOWNLOAD"));
        assert!(!needs_lowercase_retry("DOWNLOAD", "ডাউনলোড"));
        assert!(!needs_lowercase_retry("Download", "Download"));
        assert!(!needs_lowercase_retry("OK", "OK"));
    }

    #[test]
    fn filters_ocr_noise_lines() {
        assert!(is_ocr_noise_line(""));
        assert!(is_ocr_noise_line("..."));
        assert!(is_ocr_noise_line("O"));
        assert!(is_ocr_noise_line("|"));
        assert!(!is_ocr_noise_line("1d"));
        assert!(!is_ocr_noise_line("Chrome"));
        assert!(!is_ocr_noise_line("This PC"));
    }
}
