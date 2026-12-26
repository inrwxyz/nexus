//! Browser tab intent classification and pure-Rust Windows UI Automation (`IUIAutomation`)
//! tab control supporting named tabs, middle tab, positional ranges, and clean keyboard fallbacks.

use std::time::{Duration, Instant};

use crate::browser::{default_system_browser, is_browser_stem, is_picker_window_title, launch_browser_with_profile, BrowserKind};
use crate::trackpad::press_combo;
use crate::wake_word::norm;
use crate::window_mgr::list_windows;

#[cfg(target_os = "windows")]
use windows::core::Interface;
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND as WinHwnd;
#[cfg(target_os = "windows")]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::Variant::VARIANT;
#[cfg(target_os = "windows")]
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationSelectionItemPattern, TreeScope_Subtree, UIA_ButtonControlTypeId,
    UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_InvokePatternId,
    UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
};
#[cfg(target_os = "windows")]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

const VK_SHIFT: u8 = 0x10;
const VK_CONTROL: u8 = 0x11;
const VK_MENU: u8 = 0x12; // Alt
const VK_TAB: u8 = 0x09;
const VK_LEFT: u8 = 0x25;
const VK_RIGHT: u8 = 0x27;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserTabAction {
    NewTab,
    CloseTab,
    ReopenTab,
    NextTab,
    PrevTab,
    Back,
    Forward,
    Refresh,
    SwitchNth(usize),
    SwitchLast,
    SwitchMiddle,
    SwitchNamed(String),
    CloseNth(usize),
    CloseNthFromEnd(usize),
    CloseFromStart(usize),
    CloseFromEnd(usize),
    CloseCurrentCount(usize),
    CloseMiddle,
    CloseNamed(String),
}

fn parse_tab_number(w: &str) -> Option<usize> {
    match w {
        "one" | "first" | "1st" | "1" | "ek" => Some(1),
        "two" | "second" | "2nd" | "2" | "tow" | "dui" | "do" => Some(2),
        "three" | "third" | "3rd" | "3" | "tin" | "teen" => Some(3),
        "four" | "fourth" | "4th" | "4" | "char" => Some(4),
        "five" | "fifth" | "5th" | "5" | "panch" | "paanch" => Some(5),
        "six" | "sixth" | "6th" | "6" | "chhoy" | "chhe" => Some(6),
        "seven" | "seventh" | "7th" | "7" | "sat" | "saat" => Some(7),
        "eight" | "eighth" | "8th" | "8" | "aat" | "aath" => Some(8),
        "nine" | "ninth" | "9th" | "9" | "noy" | "nau" => Some(9),
        "ten" | "tenth" | "10th" | "10" | "dosh" | "das" => Some(10),
        "eleven" | "eleventh" | "11th" | "11" => Some(11),
        "twelve" | "twelfth" | "12th" | "12" => Some(12),
        _ => w.parse::<usize>().ok().filter(|&n| n >= 1).map(|n| n.min(24)),
    }
}

/// Parses `"to"` / `"too"` / `"tu"` as `2` when spoken in positional count slots
/// such as `"close first to tab"`, `"close last too tabs"`, or `"close tab to"`.
fn parse_tab_number_at(words: &[&str], idx: usize) -> Option<usize> {
    let w = words[idx];
    if let Some(n) = parse_tab_number(w) {
        return Some(n);
    }
    if matches!(w, "to" | "too" | "tu") {
        let prev = idx.checked_sub(1).and_then(|p| words.get(p).copied());
        let next = words.get(idx + 1).copied();
        let after_pos = matches!(prev, Some("first" | "1st" | "last" | "tab" | "tabs"));
        let before_tab_or_end = matches!(next, None | Some("tab" | "tabs"));
        if after_pos && before_tab_or_end {
            return Some(2);
        }
    }
    None
}

fn is_ordinal_token(w: &str) -> bool {
    matches!(
        w,
        "first" | "1st" | "second" | "2nd" | "third" | "3rd" | "fourth" | "4th" | "fifth" | "5th"
            | "sixth" | "6th" | "seventh" | "7th" | "eighth" | "8th" | "ninth" | "9th" | "tenth"
            | "10th" | "eleventh" | "11th" | "twelfth" | "12th"
    )
}

fn extract_named_tab_query(words: &[&str]) -> Option<String> {
    const STOP: &[&str] = &[
        "close", "band", "bondho", "kete", "cut", "kato", "karo", "koro", "dao", "switch",
        "go", "open", "focus", "show", "jump", "move", "change", "to", "the", "a", "an", "my",
        "this", "current", "that", "tab", "tabs", "in", "on", "of", "from", "please", "now",
        "browser", "chrome", "google", "edge", "brave", "firefox", "opera", "vivaldi",
        "majher", "majh", "middle", "center", "centre", "wala", "ta", "er",
    ];
    let kept: Vec<&str> = words.iter().copied().filter(|w| !STOP.contains(w)).collect();
    if kept.is_empty() {
        None
    } else {
        Some(kept.join(" "))
    }
}

pub fn classify_tab_action(lnorm: &str) -> Option<BrowserTabAction> {
    let t = norm(lnorm);
    match t.as_str() {
        "new tab" | "open new tab" | "open a new tab" => return Some(BrowserTabAction::NewTab),
        "close tab" | "close this tab" | "close current tab" | "tab close" | "tab band karo" => {
            return Some(BrowserTabAction::CloseTab);
        }
        "reopen tab" | "reopen closed tab" | "restore tab" | "restore closed tab" => {
            return Some(BrowserTabAction::ReopenTab);
        }
        "next tab" | "switch tab" | "switch to next tab" | "agla tab" => {
            return Some(BrowserTabAction::NextTab);
        }
        "previous tab" | "prev tab" | "switch to previous tab" | "pichla tab" => {
            return Some(BrowserTabAction::PrevTab);
        }
        "last tab" | "go to last tab" | "switch to last tab" | "open last tab" => {
            return Some(BrowserTabAction::SwitchLast);
        }
        "middle tab" | "center tab" | "go to middle tab" | "switch to middle tab"
        | "open middle tab" => return Some(BrowserTabAction::SwitchMiddle),
        "close middle tab" | "close the middle tab" | "close center tab"
        | "close the center tab" | "close majher tab" | "middle tab close" => {
            return Some(BrowserTabAction::CloseMiddle);
        }
        "go back" | "browser back" | "previous page" | "back page" => {
            return Some(BrowserTabAction::Back);
        }
        "go forward" | "browser forward" | "next page" | "forward page" => {
            return Some(BrowserTabAction::Forward);
        }
        "refresh" | "reload" | "refresh page" | "reload page" | "refresh browser" => {
            return Some(BrowserTabAction::Refresh);
        }
        _ => {}
    }

    let words: Vec<&str> = t.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }

    let has_tab = words.iter().any(|w| *w == "tab" || *w == "tabs");
    let has_close = words.iter().any(|w| {
        matches!(
            *w,
            "close" | "band" | "bondho" | "kete" | "cut" | "kato"
        )
    });
    let has_middle = words
        .iter()
        .any(|w| matches!(*w, "middle" | "center" | "centre" | "majher"));

    // Reject arbitrary app-close / video-pick strings unless "tab"/"tabs" or strict positional shorthand.
    if !has_tab {
        let disallowed = words.iter().any(|w| {
            matches!(
                *w,
                "youtube" | "spotify" | "chrome" | "edge" | "firefox" | "brave" | "discord"
                    | "video" | "vedio" | "song" | "music" | "window" | "app" | "monitor"
            )
        });
        if disallowed || !has_close {
            return None;
        }
        let is_pos_shorthand = words.iter().any(|w| {
            matches!(
                *w,
                "first" | "1st" | "second" | "2nd" | "third" | "3rd" | "fourth" | "4th"
                    | "fifth" | "5th" | "last" | "middle" | "center" | "one"
            )
        });
        if !is_pos_shorthand {
            return None;
        }
    }

    if has_middle {
        return if has_close {
            Some(BrowserTabAction::CloseMiddle)
        } else {
            Some(BrowserTabAction::SwitchMiddle)
        };
    }

    let has_last = words.contains(&"last");
    let has_from_last = t.contains("from last")
        || t.contains("to last")
        || t.contains("last theke")
        || t.contains("last se")
        || words.windows(2).any(|w| is_ordinal_token(w[0]) && w[1] == "last");
    let first_idx = words.iter().position(|w| *w == "first" || *w == "1st");
    let last_idx = words.iter().position(|w| *w == "last");

    let nums: Vec<(usize, usize)> = (0..words.len())
        .filter_map(|i| parse_tab_number_at(&words, i).map(|n| (i, n)))
        .collect();

    if has_close {
        if has_from_last {
            if let Some((_, n)) = nums.first() {
                return Some(BrowserTabAction::CloseNthFromEnd(*n));
            }
            return Some(BrowserTabAction::CloseFromEnd(1));
        }

        if has_last {
            let count_after_last = last_idx.and_then(|li| {
                nums.iter()
                    .find(|(idx, _)| *idx > li)
                    .map(|(_, n)| *n)
            });
            return Some(BrowserTabAction::CloseFromEnd(count_after_last.unwrap_or(1)));
        }

        if let Some(fi) = first_idx {
            let count_after_first = nums.iter().find(|(idx, _)| *idx > fi).map(|(_, n)| *n);
            return match count_after_first {
                Some(n) if n >= 2 => Some(BrowserTabAction::CloseFromStart(n)),
                _ => Some(BrowserTabAction::CloseNth(1)),
            };
        }

        if let Some(&(idx, n)) = nums.first() {
            let next_is_tabs = words.get(idx + 1).copied() == Some("tabs");
            if next_is_tabs && !is_ordinal_token(words[idx]) && n >= 2 {
                return Some(BrowserTabAction::CloseCurrentCount(n));
            }
            return Some(BrowserTabAction::CloseNth(n));
        }

        if has_tab {
            if let Some(query) = extract_named_tab_query(&words) {
                return Some(BrowserTabAction::CloseNamed(query));
            }
        }

        return Some(BrowserTabAction::CloseTab);
    }

    // Non-close tab switching: "first tab", "switch to tab 3", "last tab", "switch to wikipedia tab"
    if has_last {
        return Some(BrowserTabAction::SwitchLast);
    }
    if let Some((_, n)) = nums.first() {
        return Some(BrowserTabAction::SwitchNth(*n));
    }
    if has_tab {
        let is_switch_intent = words.iter().any(|w| {
            matches!(*w, "switch" | "go" | "open" | "focus" | "show" | "jump" | "change")
        });
        if is_switch_intent {
            if let Some(query) = extract_named_tab_query(&words) {
                return Some(BrowserTabAction::SwitchNamed(query));
            }
        }
    }

    None
}

/// Scores how well a browser tab title matches a spoken query. Returns `>= 0.78` on a valid match.
pub fn score_tab_title(query: &str, tab_title: &str) -> f64 {
    let q = norm(query);
    let t = norm(tab_title);
    if q.is_empty() || t.is_empty() {
        return 0.0;
    }
    if q == t {
        return 1.0;
    }
    if t.contains(&q) {
        return 0.96;
    }
    let q_words: Vec<&str> = q.split_whitespace().collect();
    if !q_words.is_empty() && q_words.iter().all(|qw| t.split_whitespace().any(|tw| tw == *qw)) {
        return 0.94;
    }
    if q_words.len() == 1 {
        let mut best = strsim::jaro_winkler(&q, &t);
        for tw in t.split_whitespace() {
            best = best.max(strsim::jaro_winkler(&q, tw));
        }
        best
    } else {
        let matched = q_words
            .iter()
            .filter(|qw| t.split_whitespace().any(|tw| strsim::jaro_winkler(qw, tw) >= 0.84))
            .count();
        if matched == q_words.len() {
            0.88
        } else {
            strsim::jaro_winkler(&q, &t)
        }
    }
}

pub fn pick_matching_tab_index(titles: &[String], query: &str) -> Option<usize> {
    titles
        .iter()
        .enumerate()
        .map(|(i, t)| (i, score_tab_title(query, t)))
        .filter(|&(_, s)| s >= 0.78)
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
}

pub fn middle_tab_index(len: usize) -> Option<usize> {
    if len == 0 {
        None
    } else {
        Some((len - 1) / 2)
    }
}

/// Computes indices to close in descending order so closing earlier tabs never shifts remaining ones.
pub fn close_indices_desc(len: usize, action: &BrowserTabAction) -> Vec<usize> {
    if len == 0 {
        return Vec::new();
    }
    match action {
        BrowserTabAction::CloseNth(n) => {
            let idx = n.saturating_sub(1);
            if idx < len { vec![idx] } else { Vec::new() }
        }
        BrowserTabAction::CloseNthFromEnd(n) => {
            if *n == 0 || *n > len {
                Vec::new()
            } else {
                vec![len - *n]
            }
        }
        BrowserTabAction::CloseFromStart(count) => {
            let k = (*count).clamp(1, len);
            (0..k).rev().collect()
        }
        BrowserTabAction::CloseFromEnd(count) => {
            let k = (*count).clamp(1, len);
            ((len - k)..len).rev().collect()
        }
        BrowserTabAction::CloseMiddle => middle_tab_index(len).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn find_target_browser_hwnd() -> Option<windows_sys::Win32::Foundation::HWND> {
    #[cfg(target_os = "windows")]
    {
        let wins = list_windows();
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_null() {
            if let Some(w) = wins.iter().find(|w| w.hwnd == fg) {
                if is_browser_stem(&norm(&w.exe)) && !is_picker_window_title(&w.title) {
                    return Some(w.hwnd);
                }
            }
        }
        wins.into_iter()
            .find(|w| is_browser_stem(&norm(&w.exe)) && !is_picker_window_title(&w.title))
            .map(|w| w.hwnd)
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

fn focus_hwnd(hwnd: windows_sys::Win32::Foundation::HWND) {
    #[cfg(target_os = "windows")]
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
    }
}

#[cfg(target_os = "windows")]
struct UiaTabItem {
    name: String,
    element: IUIAutomationElement,
    top: i32,
    left: i32,
}

#[cfg(target_os = "windows")]
unsafe fn collect_browser_tab_items(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
) -> Vec<UiaTabItem> {
    let Ok(walker) = uia.ControlViewWalker() else {
        return Vec::new();
    };
    let mut tabs = Vec::new();
    let mut stack: Vec<(IUIAutomationElement, usize)> = vec![(root.clone(), 0)];
    let mut visited = 0usize;

    while let Some((node, depth)) = stack.pop() {
        visited += 1;
        if visited > 1500 || depth > 14 {
            continue;
        }
        let Ok(ctrl_type) = node.CurrentControlType() else {
            continue;
        };
        // Never descend into webpage DOM documents — prevents matching site ARIA tabs and stays fast.
        if ctrl_type == UIA_DocumentControlTypeId {
            continue;
        }
        if ctrl_type == UIA_TabItemControlTypeId {
            let offscreen = node
                .CurrentIsOffscreen()
                .map(|b| b.as_bool())
                .unwrap_or(false);
            let rect = node.CurrentBoundingRectangle().unwrap_or_default();
            if !offscreen && rect.right > rect.left && rect.bottom > rect.top {
                let name = node
                    .CurrentName()
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                tabs.push(UiaTabItem {
                    name,
                    element: node,
                    top: rect.top,
                    left: rect.left,
                });
            }
            continue;
        }

        if let Ok(mut child) = walker.GetFirstChildElement(&node) {
            loop {
                stack.push((child.clone(), depth + 1));
                match walker.GetNextSiblingElement(&child) {
                    Ok(next) => child = next,
                    Err(_) => break,
                }
            }
        }
    }

    tabs.sort_by_key(|t| (t.top / 24, t.left));
    tabs
}

#[cfg(target_os = "windows")]
unsafe fn close_uia_tab(
    uia: &IUIAutomation,
    hwnd: windows_sys::Win32::Foundation::HWND,
    tab: &UiaTabItem,
) -> bool {
    // 1. Prefer invoking the tab's own Close button directly (works even on background tabs).
    let btn_var = VARIANT::from(UIA_ButtonControlTypeId.0);
    if let Ok(cond) = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &btn_var) {
        if let Ok(buttons) = tab.element.FindAll(TreeScope_Subtree, &cond) {
            let count = buttons.Length().unwrap_or(0);
            for i in 0..count {
                let Ok(btn) = buttons.GetElement(i) else {
                    continue;
                };
                let bname = btn
                    .CurrentName()
                    .map(|b| b.to_string().to_ascii_lowercase())
                    .unwrap_or_default();
                if bname == "close" || bname.starts_with("close ") || bname.contains("close tab") {
                    if let Ok(pat) = btn.GetCurrentPattern(UIA_InvokePatternId) {
                        if let Ok(invoke) = pat.cast::<IUIAutomationInvokePattern>() {
                            if invoke.Invoke().is_ok() {
                                return true;
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback: select the tab via UIA, confirm OS selection state, then send Ctrl+W.
    focus_hwnd(hwnd);
    if select_uia_tab(tab) {
        press_combo(&[VK_CONTROL, b'W']);
        return true;
    }

    false
}

#[cfg(target_os = "windows")]
unsafe fn select_uia_tab(tab: &UiaTabItem) -> bool {
    let Ok(pat) = tab.element.GetCurrentPattern(UIA_SelectionItemPatternId) else {
        return false;
    };
    let Ok(sel) = pat.cast::<IUIAutomationSelectionItemPattern>() else {
        return false;
    };
    if sel.Select().is_err() {
        return false;
    }
    let deadline = Instant::now() + Duration::from_millis(160);
    while Instant::now() < deadline {
        if sel.CurrentIsSelected().map(|b| b.as_bool()).unwrap_or(false) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    sel.CurrentIsSelected().map(|b| b.as_bool()).unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn run_uia_tab_action(
    hwnd: windows_sys::Win32::Foundation::HWND,
    action: &BrowserTabAction,
) -> Option<bool> {
    let hwnd_val = hwnd as isize;
    let act = action.clone();
    std::thread::spawn(move || unsafe {
        let co_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = co_hr.is_ok();
        let result = (|| {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let root = uia
                .ElementFromHandle(WinHwnd(hwnd_val as *mut core::ffi::c_void))
                .ok()?;
            let tabs = collect_browser_tab_items(&uia, &root);
            if tabs.is_empty() {
                return None;
            }
            let titles: Vec<String> = tabs.iter().map(|t| t.name.clone()).collect();

            match &act {
                BrowserTabAction::CloseNamed(query) => {
                    let Some(idx) = pick_matching_tab_index(&titles, query) else {
                        println!("⚠️ No browser tab matched \"{query}\" (open: {titles:?})");
                        return Some(false);
                    };
                    println!("🗂️ Closing tab #{}: \"{}\"", idx + 1, tabs[idx].name);
                    Some(close_uia_tab(&uia, hwnd_val as _, &tabs[idx]))
                }
                BrowserTabAction::SwitchNamed(query) => {
                    let Some(idx) = pick_matching_tab_index(&titles, query) else {
                        println!("⚠️ No browser tab matched \"{query}\" (open: {titles:?})");
                        return Some(false);
                    };
                    focus_hwnd(hwnd_val as _);
                    println!("🗂️ Switching to tab #{}: \"{}\"", idx + 1, tabs[idx].name);
                    Some(select_uia_tab(&tabs[idx]))
                }
                BrowserTabAction::SwitchMiddle => {
                    let idx = middle_tab_index(tabs.len())?;
                    focus_hwnd(hwnd_val as _);
                    Some(select_uia_tab(&tabs[idx]))
                }
                BrowserTabAction::SwitchNth(n) => {
                    let idx = n.saturating_sub(1);
                    let tab = tabs.get(idx)?;
                    focus_hwnd(hwnd_val as _);
                    Some(select_uia_tab(tab))
                }
                BrowserTabAction::SwitchLast => {
                    let tab = tabs.last()?;
                    focus_hwnd(hwnd_val as _);
                    Some(select_uia_tab(tab))
                }
                BrowserTabAction::CloseNth(_)
                | BrowserTabAction::CloseNthFromEnd(_)
                | BrowserTabAction::CloseFromStart(_)
                | BrowserTabAction::CloseFromEnd(_)
                | BrowserTabAction::CloseMiddle => {
                    let idxs = close_indices_desc(tabs.len(), &act);
                    if idxs.is_empty() {
                        return Some(false);
                    }
                    let mut closed_any = false;
                    for idx in idxs {
                        println!("🗂️ Closing tab #{}: \"{}\"", idx + 1, tabs[idx].name);
                        if close_uia_tab(&uia, hwnd_val as _, &tabs[idx]) {
                            closed_any = true;
                        }
                    }
                    Some(closed_any)
                }
                _ => None,
            }
        })();
        if should_uninit {
            CoUninitialize();
        }
        result
    })
    .join()
    .ok()
    .flatten()
}

fn focus_tab_index_kbd(n: usize) {
    let clamped = n.clamp(1, 12);
    if clamped <= 8 {
        press_combo(&[VK_CONTROL, b'0' + (clamped as u8)]);
    } else {
        press_combo(&[VK_CONTROL, b'8']);
        for _ in 0..(clamped - 8) {
            std::thread::sleep(Duration::from_millis(35));
            press_combo(&[VK_CONTROL, VK_TAB]);
        }
    }
}

pub fn execute_tab_action(act: BrowserTabAction) -> bool {
    let Some(hwnd) = find_target_browser_hwnd() else {
        if act == BrowserTabAction::NewTab {
            let def = default_system_browser().unwrap_or(BrowserKind::Chrome);
            return launch_browser_with_profile(def, None, None, false);
        }
        return false;
    };

    #[cfg(target_os = "windows")]
    {
        let wants_uia = matches!(
            act,
            BrowserTabAction::CloseNamed(_)
                | BrowserTabAction::SwitchNamed(_)
                | BrowserTabAction::CloseMiddle
                | BrowserTabAction::SwitchMiddle
                | BrowserTabAction::CloseNth(_)
                | BrowserTabAction::CloseNthFromEnd(_)
                | BrowserTabAction::CloseFromStart(_)
                | BrowserTabAction::CloseFromEnd(_)
                | BrowserTabAction::SwitchNth(_)
                | BrowserTabAction::SwitchLast
        );
        if wants_uia {
            if let Some(ok) = run_uia_tab_action(hwnd, &act) {
                return ok;
            }
            // Never close the wrong tab if UIA cannot see tabs for named or middle requests.
            if matches!(
                act,
                BrowserTabAction::CloseNamed(_)
                    | BrowserTabAction::SwitchNamed(_)
                    | BrowserTabAction::CloseMiddle
                    | BrowserTabAction::SwitchMiddle
            ) {
                return false;
            }
        }
    }

    focus_hwnd(hwnd);

    match act {
        BrowserTabAction::NewTab => press_combo(&[VK_CONTROL, b'T']),
        BrowserTabAction::CloseTab => press_combo(&[VK_CONTROL, b'W']),
        BrowserTabAction::ReopenTab => press_combo(&[VK_CONTROL, VK_SHIFT, b'T']),
        BrowserTabAction::NextTab => press_combo(&[VK_CONTROL, VK_TAB]),
        BrowserTabAction::PrevTab => press_combo(&[VK_CONTROL, VK_SHIFT, VK_TAB]),
        BrowserTabAction::Back => press_combo(&[VK_MENU, VK_LEFT]),
        BrowserTabAction::Forward => press_combo(&[VK_MENU, VK_RIGHT]),
        BrowserTabAction::Refresh => press_combo(&[VK_CONTROL, b'R']),
        BrowserTabAction::SwitchNth(n) => focus_tab_index_kbd(n),
        BrowserTabAction::SwitchLast => press_combo(&[VK_CONTROL, b'9']),
        BrowserTabAction::CloseNth(n) => {
            focus_tab_index_kbd(n);
            std::thread::sleep(Duration::from_millis(80));
            press_combo(&[VK_CONTROL, b'W']);
        }
        BrowserTabAction::CloseNthFromEnd(n) => {
            press_combo(&[VK_CONTROL, b'9']);
            for _ in 1..n.clamp(1, 12) {
                std::thread::sleep(Duration::from_millis(40));
                press_combo(&[VK_CONTROL, VK_SHIFT, VK_TAB]);
            }
            std::thread::sleep(Duration::from_millis(75));
            press_combo(&[VK_CONTROL, b'W']);
        }
        BrowserTabAction::CloseFromStart(count) => {
            for _ in 0..count.clamp(1, 12) {
                press_combo(&[VK_CONTROL, b'1']);
                std::thread::sleep(Duration::from_millis(85));
                press_combo(&[VK_CONTROL, b'W']);
                std::thread::sleep(Duration::from_millis(85));
            }
        }
        BrowserTabAction::CloseFromEnd(count) => {
            for _ in 0..count.clamp(1, 12) {
                press_combo(&[VK_CONTROL, b'9']);
                std::thread::sleep(Duration::from_millis(85));
                press_combo(&[VK_CONTROL, b'W']);
                std::thread::sleep(Duration::from_millis(85));
            }
        }
        BrowserTabAction::CloseCurrentCount(count) => {
            for _ in 0..count.clamp(1, 12) {
                press_combo(&[VK_CONTROL, b'W']);
                std::thread::sleep(Duration::from_millis(70));
            }
        }
        BrowserTabAction::SwitchMiddle
        | BrowserTabAction::SwitchNamed(_)
        | BrowserTabAction::CloseMiddle
        | BrowserTabAction::CloseNamed(_) => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_positional_named_middle_and_homophone_tab_actions() {
        assert_eq!(classify_tab_action("new tab"), Some(BrowserTabAction::NewTab));
        assert_eq!(classify_tab_action("close tab"), Some(BrowserTabAction::CloseTab));
        assert_eq!(classify_tab_action("next tab"), Some(BrowserTabAction::NextTab));
        assert_eq!(classify_tab_action("previous tab"), Some(BrowserTabAction::PrevTab));
        assert_eq!(classify_tab_action("go back"), Some(BrowserTabAction::Back));
        assert_eq!(classify_tab_action("refresh page"), Some(BrowserTabAction::Refresh));
        assert_eq!(classify_tab_action("next"), None);
        assert_eq!(classify_tab_action("previous"), None);
        assert_eq!(classify_tab_action("next song"), None);
        assert_eq!(classify_tab_action("close chrome"), None);
        assert_eq!(classify_tab_action("play first one"), None);

        assert_eq!(classify_tab_action("close first tab"), Some(BrowserTabAction::CloseNth(1)));
        assert_eq!(classify_tab_action("close first one"), Some(BrowserTabAction::CloseNth(1)));
        assert_eq!(classify_tab_action("close second tab"), Some(BrowserTabAction::CloseNth(2)));
        assert_eq!(classify_tab_action("close tab 3"), Some(BrowserTabAction::CloseNth(3)));
        assert_eq!(classify_tab_action("close first two tab"), Some(BrowserTabAction::CloseFromStart(2)));
        assert_eq!(classify_tab_action("close first to tab"), Some(BrowserTabAction::CloseFromStart(2)));
        assert_eq!(classify_tab_action("close first too tabs"), Some(BrowserTabAction::CloseFromStart(2)));
        assert_eq!(classify_tab_action("close first three tabs"), Some(BrowserTabAction::CloseFromStart(3)));
        assert_eq!(classify_tab_action("close last tab"), Some(BrowserTabAction::CloseFromEnd(1)));
        assert_eq!(classify_tab_action("close last one"), Some(BrowserTabAction::CloseFromEnd(1)));
        assert_eq!(classify_tab_action("close last four tab"), Some(BrowserTabAction::CloseFromEnd(4)));
        assert_eq!(classify_tab_action("close last to tabs"), Some(BrowserTabAction::CloseFromEnd(2)));
        assert_eq!(classify_tab_action("close second last tab"), Some(BrowserTabAction::CloseNthFromEnd(2)));
        assert_eq!(classify_tab_action("close 3rd from last tab"), Some(BrowserTabAction::CloseNthFromEnd(3)));
        assert_eq!(classify_tab_action("close 2 tabs"), Some(BrowserTabAction::CloseCurrentCount(2)));
        assert_eq!(classify_tab_action("switch to second tab"), Some(BrowserTabAction::SwitchNth(2)));
        assert_eq!(classify_tab_action("last tab"), Some(BrowserTabAction::SwitchLast));

        assert_eq!(classify_tab_action("close middle tab"), Some(BrowserTabAction::CloseMiddle));
        assert_eq!(classify_tab_action("switch to middle tab"), Some(BrowserTabAction::SwitchMiddle));
        assert_eq!(
            classify_tab_action("close wikipedia tab"),
            Some(BrowserTabAction::CloseNamed("wikipedia".to_string()))
        );
        assert_eq!(
            classify_tab_action("close the releases tab"),
            Some(BrowserTabAction::CloseNamed("releases".to_string()))
        );
        assert_eq!(
            classify_tab_action("switch to wikipedia tab"),
            Some(BrowserTabAction::SwitchNamed("wikipedia".to_string()))
        );
    }

    #[test]
    fn matches_named_tabs_and_closes_ranges_in_reverse_order() {
        let tabs = vec![
            "wikipedia - Google Search".to_string(),
            "Releases · inrwxyz/nexus".to_string(),
            "New Tab".to_string(),
            "YouTube".to_string(),
        ];
        assert_eq!(pick_matching_tab_index(&tabs, "wikipedia"), Some(0));
        assert_eq!(pick_matching_tab_index(&tabs, "releases"), Some(1));
        assert_eq!(pick_matching_tab_index(&tabs, "nexus"), Some(1));
        assert_eq!(pick_matching_tab_index(&tabs, "nonexistent page"), None);

        assert_eq!(middle_tab_index(3), Some(1));
        assert_eq!(middle_tab_index(4), Some(1));
        assert_eq!(close_indices_desc(4, &BrowserTabAction::CloseFromStart(2)), vec![1, 0]);
        assert_eq!(close_indices_desc(4, &BrowserTabAction::CloseFromEnd(2)), vec![3, 2]);
        assert_eq!(close_indices_desc(4, &BrowserTabAction::CloseMiddle), vec![1]);
        assert_eq!(close_indices_desc(4, &BrowserTabAction::CloseNth(3)), vec![2]);
        assert_eq!(close_indices_desc(4, &BrowserTabAction::CloseNth(9)), Vec::<usize>::new());
    }
}
