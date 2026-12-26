use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowRect, SetCursorPos,
};

extern "system" {
    pub fn MessageBeep(u_type: u32) -> i32;
}

pub fn send_key(vk: u8) {
    unsafe {
        let mut inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,

                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk as u16,

                        wScan: 0,

                        dwFlags: 0,

                        time: 0,

                        dwExtraInfo: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,

                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk as u16,

                        wScan: 0,

                        dwFlags: KEYEVENTF_KEYUP,

                        time: 0,

                        dwExtraInfo: 0,
                    },
                },
            },
        ];

        SendInput(2, inputs.as_mut_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn send_shift_key(vk: u8) {
    unsafe {
        let mut inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,

                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0x10,

                        wScan: 0,

                        dwFlags: 0,

                        time: 0,

                        dwExtraInfo: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,

                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk as u16,

                        wScan: 0,

                        dwFlags: 0,

                        time: 0,

                        dwExtraInfo: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,

                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk as u16,

                        wScan: 0,

                        dwFlags: KEYEVENTF_KEYUP,

                        time: 0,

                        dwExtraInfo: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,

                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0x10,

                        wScan: 0,

                        dwFlags: KEYEVENTF_KEYUP,

                        time: 0,

                        dwExtraInfo: 0,
                    },
                },
            },
        ];

        SendInput(4, inputs.as_mut_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

/// Computes a safe target point inside a foreground window's scrollable content area
/// (clear of title/tab bars and borders) when the current cursor sits outside it.
pub(crate) fn target_scroll_point(rect: (i32, i32, i32, i32), cursor: (i32, i32)) -> Option<(i32, i32)> {
    let (left, top, right, bottom) = rect;
    let w = right - left;
    let h = bottom - top;
    if w <= 40 || h <= 40 {
        return None;
    }
    let pad_x = (w / 6).min(28);
    let pad_top = (h / 3).min(125);
    let pad_bot = (h / 6).min(28);

    let inner_l = left + pad_x;
    let inner_r = right - pad_x;
    let inner_t = top + pad_top;
    let inner_b = bottom - pad_bot;

    if cursor.0 >= inner_l && cursor.0 <= inner_r && cursor.1 >= inner_t && cursor.1 <= inner_b {
        return None;
    }
    Some((left + w / 2, inner_t + (inner_b - inner_t) / 2))
}

/// Scrolls the currently focused foreground window using discrete `WHEEL_DELTA` (120) ticks.
/// If the cursor is outside that window's content area (e.g. taskbar, desktop, or tab strip),
/// temporarily routes wheel input to the foreground window center and restores the cursor.
pub fn scroll(amount: i32) {
    if amount == 0 {
        return;
    }
    unsafe {
        let mut old_pt = POINT { x: 0, y: 0 };
        let have_cursor = GetCursorPos(&mut old_pt) != 0;
        let mut restore_cursor: Option<(i32, i32)> = None;

        let fg = GetForegroundWindow();
        if !fg.is_null() && have_cursor {
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if GetWindowRect(fg, &mut r) != 0 {
                if let Some((tx, ty)) = target_scroll_point(
                    (r.left, r.top, r.right, r.bottom),
                    (old_pt.x, old_pt.y),
                ) {
                    if SetCursorPos(tx, ty) != 0 {
                        restore_cursor = Some((old_pt.x, old_pt.y));
                        std::thread::sleep(std::time::Duration::from_millis(12));
                    }
                }
            }
        }

        let ticks = (amount.abs() / 120).max(1);
        let step_delta = if amount < 0 { -120i32 } else { 120i32 };
        for i in 0..ticks {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: step_delta as u32,
                        dwFlags: MOUSEEVENTF_WHEEL,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
            if i + 1 < ticks {
                std::thread::sleep(std::time::Duration::from_millis(6));
            }
        }

        if let Some((ox, oy)) = restore_cursor {
            std::thread::sleep(std::time::Duration::from_millis(24));
            let _ = SetCursorPos(ox, oy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::target_scroll_point;

    #[test]
    fn redirects_cursor_only_when_outside_foreground_content_rect() {
        let win = (100, 50, 1100, 850);
        // Cursor already inside web content -> keep cursor where it is
        assert_eq!(target_scroll_point(win, (600, 450)), None);
        // Cursor on top tab strip / title bar -> redirect into content center
        assert_eq!(target_scroll_point(win, (600, 75)), Some((600, 498)));
        // Cursor on taskbar or second monitor -> redirect into content center
        assert_eq!(target_scroll_point(win, (20, 1060)), Some((600, 498)));
    }
}
