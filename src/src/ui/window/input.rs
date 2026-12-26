//! Keyboard input, hotkey recording, and clipboard helpers for the main Nexus window.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_RETURN, VK_SHIFT,
};

use super::{to_wide, WindowCtx};
use crate::ui::state::{HitAction, Tab, TextFocus};

impl WindowCtx {
    pub(super) fn focused_text(&self) -> String {
        match self.st.focus {
            TextFocus::CmdSearch => self.st.cmd_search.clone(),
            TextFocus::MirrorIp => self.st.mirror_ip.clone(),
            TextFocus::MirrorPort => self.st.mirror_port.clone(),
            TextFocus::PairIp => self.st.mirror_pair_ip.clone(),
            TextFocus::PairPort => self.st.mirror_pair_port.clone(),
            TextFocus::PairCode => self.st.mirror_pair_code.clone(),
            TextFocus::LinkLabel => self.st.link_label_in.clone(),
            TextFocus::LinkUrl => self.st.link_url_in.clone(),
            TextFocus::AppSearch => self.st.app_search_in.clone(),
            TextFocus::AppPath => self.st.app_path_in.clone(),
            TextFocus::AppLabel => self.st.app_label_in.clone(),
            TextFocus::None => String::new(),
        }
    }

    pub(super) fn clear_focused(&mut self) {
        match self.st.focus {
            TextFocus::CmdSearch => self.st.cmd_search.clear(),
            TextFocus::MirrorIp => self.st.mirror_ip.clear(),
            TextFocus::MirrorPort => self.st.mirror_port.clear(),
            TextFocus::PairIp => self.st.mirror_pair_ip.clear(),
            TextFocus::PairPort => self.st.mirror_pair_port.clear(),
            TextFocus::PairCode => self.st.mirror_pair_code.clear(),
            TextFocus::LinkLabel => self.st.link_label_in.clear(),
            TextFocus::LinkUrl => self.st.link_url_in.clear(),
            TextFocus::AppSearch => { self.st.app_search_in.clear(); self.st.apps_modal_scroll = 0; }
            TextFocus::AppPath => self.st.app_path_in.clear(),
            TextFocus::AppLabel => self.st.app_label_in.clear(),
            TextFocus::None => return,
        }
        self.invalidate();
    }

    pub(super) fn copy_focused(&self) {
        let text = self.focused_text();
        if !text.is_empty() {
            write_clipboard_text(self.hwnd as HWND, &text);
        }
    }

    pub(super) fn paste_into_focused(&mut self) {
        let Some(raw) = read_clipboard_text(self.hwnd as HWND) else {
            return;
        };
        let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
        if cleaned.is_empty() {
            return;
        }
        match self.st.focus {
            TextFocus::CmdSearch => self.st.cmd_search.push_str(&cleaned),
            TextFocus::MirrorIp => {
                for ch in cleaned.chars() {
                    if (ch.is_ascii_digit() || ch == '.' || ch == ':' || ch == '-' || ch.is_ascii_alphabetic())
                        && self.st.mirror_ip.len() < 42
                    {
                        self.st.mirror_ip.push(ch);
                    }
                }
            }
            TextFocus::MirrorPort => {
                for ch in cleaned.chars() {
                    if ch.is_ascii_digit() && self.st.mirror_port.len() < 5 {
                        self.st.mirror_port.push(ch);
                    }
                }
            }
            TextFocus::PairIp => {
                for ch in cleaned.chars() {
                    if (ch.is_ascii_digit() || ch == '.' || ch == ':' || ch == '-' || ch.is_ascii_alphabetic())
                        && self.st.mirror_pair_ip.len() < 42
                    {
                        self.st.mirror_pair_ip.push(ch);
                    }
                }
            }
            TextFocus::PairPort => {
                for ch in cleaned.chars() {
                    if ch.is_ascii_digit() && self.st.mirror_pair_port.len() < 5 {
                        self.st.mirror_pair_port.push(ch);
                    }
                }
            }
            TextFocus::PairCode => {
                for ch in cleaned.chars() {
                    if ch.is_ascii_digit() && self.st.mirror_pair_code.len() < 6 {
                        self.st.mirror_pair_code.push(ch);
                    }
                }
            }
            TextFocus::LinkLabel => {
                for ch in cleaned.chars() {
                    if self.st.link_label_in.chars().count() < 24 {
                        self.st.link_label_in.push(ch);
                    }
                }
            }
            TextFocus::LinkUrl => {
                for ch in cleaned.chars().filter(|c| !c.is_whitespace()) {
                    if self.st.link_url_in.len() < 240 {
                        self.st.link_url_in.push(ch);
                    }
                }
            }
            TextFocus::AppSearch => {
                self.st.app_search_in.push_str(&cleaned);
                self.st.apps_modal_scroll = 0;
            }
            TextFocus::AppPath => {
                let p = cleaned.trim_matches('"').trim();
                self.st.app_path_in.push_str(&p.chars().take(260usize.saturating_sub(self.st.app_path_in.len())).collect::<String>());
            }
            TextFocus::AppLabel => {
                for ch in cleaned.chars() {
                    if self.st.app_label_in.chars().count() < 24 {
                        self.st.app_label_in.push(ch);
                    }
                }
            }
            TextFocus::None => return,
        }
        self.invalidate();
    }

    pub(super) fn handle_char(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        match self.st.focus {
            TextFocus::CmdSearch => {
                self.st.cmd_search.push(ch);
                self.invalidate();
            }
            TextFocus::MirrorIp => {
                if (ch.is_ascii_digit() || ch == '.' || ch == ':' || ch == '-' || ch.is_ascii_alphabetic())
                    && self.st.mirror_ip.len() < 42
                {
                    self.st.mirror_ip.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::MirrorPort => {
                if ch.is_ascii_digit() && self.st.mirror_port.len() < 5 {
                    self.st.mirror_port.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::PairIp => {
                if (ch.is_ascii_digit() || ch == '.' || ch == ':' || ch == '-' || ch.is_ascii_alphabetic())
                    && self.st.mirror_pair_ip.len() < 42
                {
                    self.st.mirror_pair_ip.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::PairPort => {
                if ch.is_ascii_digit() && self.st.mirror_pair_port.len() < 5 {
                    self.st.mirror_pair_port.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::PairCode => {
                if ch.is_ascii_digit() && self.st.mirror_pair_code.len() < 6 {
                    self.st.mirror_pair_code.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::LinkLabel => {
                if self.st.link_label_in.len() < 24 {
                    self.st.link_label_in.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::LinkUrl => {
                if self.st.link_url_in.len() < 160 && !ch.is_whitespace() {
                    self.st.link_url_in.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::AppSearch => {
                if self.st.app_search_in.chars().count() < 40 {
                    self.st.app_search_in.push(ch);
                    self.st.apps_modal_scroll = 0;
                    self.invalidate();
                }
            }
            TextFocus::AppPath => {
                if self.st.app_path_in.len() < 260 {
                    self.st.app_path_in.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::AppLabel => {
                if self.st.app_label_in.chars().count() < 24 {
                    self.st.app_label_in.push(ch);
                    self.invalidate();
                }
            }
            TextFocus::None => {}
        }
    }

    pub(super) fn handle_keydown(&mut self, vk: u16) {
        unsafe {
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let alt = GetKeyState(VK_MENU as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let win = GetKeyState(0x5B) < 0 || GetKeyState(0x5C) < 0;

            if self.st.recording_hotkey {
                if vk == VK_ESCAPE {
                    self.stop_hotkey_record();
                    self.invalidate();
                    return;
                }
                if matches!(
                    vk,
                    VK_CONTROL
                        | VK_SHIFT
                        | VK_MENU
                        | 0x5B
                        | 0x5C
                        | 0xA0..=0xA5
                ) {
                    return;
                }
                if let Some(kn) = vk_to_hotkey_name(vk) {
                    let mut parts: Vec<String> = Vec::new();
                    if ctrl { parts.push("Ctrl".to_string()); }
                    if alt { parts.push("Alt".to_string()); }
                    if shift { parts.push("Shift".to_string()); }
                    if win { parts.push("Win".to_string()); }
                    parts.push(kn);
                    let candidate = parts.join("+");
                    match crate::modules::circle_search::validate_hotkey(&candidate) {
                        Ok(canonical) => {
                            self.st.settings.circle_search.hotkey = canonical.clone();
                            self.st.recording_hotkey = false;
                            self.persist_settings();
                            if let Some(err) = self.st.cs_hotkey_err.clone() {
                                self.show_toast(err);
                            } else if self.st.cs_registered {
                                self.show_toast(format!("Hotkey set to {canonical}"));
                            } else {
                                self.show_toast(format!("Saved {canonical} (enable Circle to Search to use)"));
                            }
                        }
                        Err(err) => {
                            self.show_toast(err);
                        }
                    }
                    self.invalidate();
                } else {
                    self.show_toast("Unsupported key — try A–Z, 0–9, Space, F1–F12");
                }
                return;
            }

            if ctrl && vk == b'F' as u16 && self.st.tab == Tab::Commands {
                self.st.focus = TextFocus::CmdSearch;
                self.invalidate();
                return;
            }
            if ctrl && vk == b'V' as u16 && self.st.focus != TextFocus::None {
                self.paste_into_focused();
                return;
            }
            if ctrl && vk == b'C' as u16 && self.st.focus != TextFocus::None {
                self.copy_focused();
                return;
            }
            if ctrl && vk == b'X' as u16 && self.st.focus != TextFocus::None {
                self.copy_focused();
                self.clear_focused();
                return;
            }
            if ctrl && vk == b'A' as u16 && self.st.focus != TextFocus::None {
                self.clear_focused();
                return;
            }
            if vk == VK_ESCAPE {
                if self.st.show_term_modal {
                    self.st.show_term_modal = false;
                } else if self.st.home_show_shortcut_modal || self.st.home_show_link_modal || self.st.home_show_app_modal {
                    self.st.home_show_shortcut_modal = false;
                    self.st.home_show_link_modal = false;
                    self.st.home_show_app_modal = false;
                    self.st.focus = TextFocus::None;
                } else if self.st.focus == TextFocus::CmdSearch && !self.st.cmd_search.is_empty() {
                    self.st.cmd_search.clear();
                } else {
                    self.st.focus = TextFocus::None;
                }
                self.invalidate();
                return;
            }
            if vk == VK_BACK {
                match self.st.focus {
                    TextFocus::CmdSearch => { self.st.cmd_search.pop(); self.invalidate(); }
                    TextFocus::MirrorIp => { self.st.mirror_ip.pop(); self.invalidate(); }
                    TextFocus::MirrorPort => { self.st.mirror_port.pop(); self.invalidate(); }
                    TextFocus::PairIp => { self.st.mirror_pair_ip.pop(); self.invalidate(); }
                    TextFocus::PairPort => { self.st.mirror_pair_port.pop(); self.invalidate(); }
                    TextFocus::PairCode => { self.st.mirror_pair_code.pop(); self.invalidate(); }
                    TextFocus::LinkLabel => { self.st.link_label_in.pop(); self.invalidate(); }
                    TextFocus::LinkUrl => { self.st.link_url_in.pop(); self.invalidate(); }
                    TextFocus::AppSearch => { self.st.app_search_in.pop(); self.st.apps_modal_scroll = 0; self.invalidate(); }
                    TextFocus::AppPath => { self.st.app_path_in.pop(); self.invalidate(); }
                    TextFocus::AppLabel => { self.st.app_label_in.pop(); self.invalidate(); }
                    TextFocus::None => {}
                }
            }
            if vk == VK_RETURN {
                if matches!(self.st.focus, TextFocus::MirrorIp | TextFocus::MirrorPort) {
                    self.handle_hit(HitAction::MirrorConnectIp);
                } else if matches!(self.st.focus, TextFocus::PairIp | TextFocus::PairPort | TextFocus::PairCode) {
                    self.handle_hit(HitAction::MirrorPairCode);
                } else if matches!(self.st.focus, TextFocus::LinkLabel | TextFocus::LinkUrl) {
                    self.handle_hit(HitAction::HomeSaveLink);
                } else if matches!(self.st.focus, TextFocus::AppPath | TextFocus::AppLabel) {
                    self.handle_hit(HitAction::HomeSaveAppPath);
                }
            }
        }
    }
}

fn vk_to_hotkey_name(vk: u16) -> Option<String> {
    match vk {
        0x20 => Some("Space".to_string()),
        0x09 => Some("Tab".to_string()),
        0x0D => Some("Enter".to_string()),
        0x2D => Some("Insert".to_string()),
        0x2E => Some("Delete".to_string()),
        0x24 => Some("Home".to_string()),
        0x23 => Some("End".to_string()),
        0x21 => Some("PageUp".to_string()),
        0x22 => Some("PageDown".to_string()),
        0x2C => Some("PrintScreen".to_string()),
        0x13 => Some("Pause".to_string()),
        0x25 => Some("Left".to_string()),
        0x26 => Some("Up".to_string()),
        0x27 => Some("Right".to_string()),
        0x28 => Some("Down".to_string()),
        0x41..=0x5A | 0x30..=0x39 => Some(((vk as u8) as char).to_string()),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        0xC0 => Some("`".to_string()),
        0xBD => Some("-".to_string()),
        0xBB => Some("=".to_string()),
        0xDB => Some("[".to_string()),
        0xDD => Some("]".to_string()),
        0xDC => Some("\\".to_string()),
        0xBA => Some(";".to_string()),
        0xDE => Some("'".to_string()),
        0xBC => Some(",".to_string()),
        0xBE => Some(".".to_string()),
        0xBF => Some("/".to_string()),
        _ => None,
    }
}

fn read_clipboard_text(hwnd: HWND) -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let hdata = GetClipboardData(13 /* CF_UNICODETEXT */);
        let out = if !hdata.is_null() {
            let ptr = GlobalLock(hdata) as *const u16;
            let text = if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 1024 {
                    len += 1;
                }
                Some(String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len)))
            } else {
                None
            };
            GlobalUnlock(hdata);
            text
        } else {
            None
        };
        CloseClipboard();
        out
    }
}

fn write_clipboard_text(hwnd: HWND, text: &str) {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    let wide = to_wide(text);
    let bytes = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if !hmem.is_null() {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                GlobalUnlock(hmem);
                SetClipboardData(13 /* CF_UNICODETEXT */, hmem);
            }
        }
        CloseClipboard();
    }
}

#[cfg(test)]
mod tests {
    use super::vk_to_hotkey_name;

    #[test]
    fn maps_common_and_extended_virtual_keys_for_hotkey_recording() {
        assert_eq!(vk_to_hotkey_name(b'S' as u16).as_deref(), Some("S"));
        assert_eq!(vk_to_hotkey_name(0x20).as_deref(), Some("Space"));
        assert_eq!(vk_to_hotkey_name(0x78).as_deref(), Some("F9"));
        assert_eq!(vk_to_hotkey_name(0x2C).as_deref(), Some("PrintScreen"));
        assert_eq!(vk_to_hotkey_name(0xBF).as_deref(), Some("/"));
        assert_eq!(vk_to_hotkey_name(0x1B), None);
    }
}
