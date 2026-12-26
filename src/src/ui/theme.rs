//! Opaque 2-layer anodized metal theme system (Dark: Balanced Metal + Recessed Wells, Light: Silver Metal + Soft Tint).

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[allow(clippy::self_named_constructors)]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a: (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
        }
    }

    pub fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r as f32 / 255.0,
            g: self.g as f32 / 255.0,
            b: self.b as f32 / 255.0,
            a: self.a as f32 / 255.0,
        }
    }

    pub fn blend(self, other: Rgba, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| ((a as f32) * (1.0 - k) + (b as f32) * k).round() as u8;
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }

    pub fn from_hex(input: &str, fallback: Rgba) -> Self {
        let s = input.trim();
        if let Some(hex) = s.strip_prefix('#') {
            if hex.len() == 6 {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    u8::from_str_radix(&hex[0..2], 16),
                    u8::from_str_radix(&hex[2..4], 16),
                    u8::from_str_radix(&hex[4..6], 16),
                ) {
                    return Self::rgb(r, g, b);
                }
            }
            return fallback;
        }
        let inner = s
            .strip_prefix("rgba(")
            .or_else(|| s.strip_prefix("rgb("))
            .and_then(|v| v.strip_suffix(')'));
        if let Some(body) = inner {
            let parts: Vec<&str> = body.split(',').map(|p| p.trim()).collect();
            if parts.len() >= 3 {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    parts[0].parse::<u8>(),
                    parts[1].parse::<u8>(),
                    parts[2].parse::<u8>(),
                ) {
                    let a = if parts.len() >= 4 {
                        parts[3]
                            .parse::<f32>()
                            .map(|f| (f.clamp(0.0, 1.0) * 255.0).round() as u8)
                            .unwrap_or(255)
                    } else {
                        255
                    };
                    return Self::rgba(r, g, b, a);
                }
            }
        }
        fallback
    }
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub mode_name: &'static str,
    pub is_light: bool,
    // Layer 1: Base anodized metal shell (window/sidebar/popup canvas only)
    pub shell_a: Rgba,
    pub shell_b: Rgba,
    pub shell_c: Rgba,
    pub shell_top_tint: Rgba,
    pub shell_top_stop: f32,
    pub shell_glow: Rgba,
    pub top_bg: Rgba,
    pub bot_bg: Rgba,
    pub chrome_divider: Rgba,
    pub tab_hover: Rgba,
    pub tab_active: Rgba,
    // Layer 2: Flat separate option panels & controls
    pub main_bg: Rgba,
    pub surface_bg: Rgba,
    pub card_border: Rgba,
    pub divider: Rgba,
    pub outer_border: Rgba,
    pub accent_tint: Rgba,
    pub modal_bg: Rgba,
    pub toast_bg: Rgba,
    pub accent: Rgba,
    pub sub: Rgba,
    pub ok: Rgba,
    pub danger: Rgba,
    pub text_bright: Rgba,
    pub text_muted: Rgba,
    pub text_dim: Rgba,
    pub row_hover: Rgba,
    pub row_active: Rgba,
    pub ctrl_bg: Rgba,
    pub ctrl_hover: Rgba,
    pub ctrl_active: Rgba,
    pub ctrl_border: Rgba,
    pub seg_bg: Rgba,
    pub solid_btn_bg: Rgba,
    pub solid_btn_fg: Rgba,
    pub sw_off: Rgba,
    pub sw_knob_off: Rgba,
    pub sw_knob_on: Rgba,
    pub ring_track: Rgba,
    pub ring_s1: Rgba,
    pub ring_s2: Rgba,
    pub thumb: Rgba,
    pub focus_line: Rgba,
}

impl Theme {
    pub fn dark() -> Self {
        Self::dark_with_name("Dark")
    }

    pub fn light() -> Self {
        Self::light_with_name("Light")
    }

    /// Locked-in Dark: Balanced Metal shell + flat Recessed Wells option panels.
    fn dark_with_name(mode_name: &'static str) -> Self {
        Self {
            mode_name,
            is_light: false,
            shell_a: Rgba::rgb(0x16, 0x17, 0x1D),
            shell_b: Rgba::rgb(0x07, 0x08, 0x0B),
            shell_c: Rgba::rgb(0x10, 0x11, 0x17),
            shell_top_tint: Rgba::rgba(255, 255, 255, 8),
            shell_top_stop: 0.26,
            shell_glow: Rgba::rgba(255, 255, 255, 17),
            top_bg: Rgba::rgba(8, 9, 12, 92),
            bot_bg: Rgba::rgba(6, 7, 10, 128),
            chrome_divider: Rgba::rgba(255, 255, 255, 17),
            tab_hover: Rgba::rgba(255, 255, 255, 20),
            tab_active: Rgba::rgba(255, 255, 255, 28),
            main_bg: Rgba::rgb(0x0B, 0x0C, 0x10),
            surface_bg: Rgba::rgb(0x0D, 0x0E, 0x12),
            card_border: Rgba::rgba(255, 255, 255, 22),
            divider: Rgba::rgba(255, 255, 255, 14),
            outer_border: Rgba::rgba(255, 255, 255, 33),
            accent_tint: Rgba::rgb(0x12, 0x14, 0x1A),
            modal_bg: Rgba::rgb(0x12, 0x14, 0x1A),
            toast_bg: Rgba::rgba(18, 20, 26, 245),
            accent: Rgba::rgb(0xF5, 0xF5, 0xF7),
            sub: Rgba::rgb(0xD4, 0xD7, 0xDC),
            ok: Rgba::rgb(0xD4, 0xD7, 0xDC),
            danger: Rgba::rgb(0xE0, 0x6C, 0x75),
            text_bright: Rgba::rgb(0xF5, 0xF5, 0xF7),
            text_muted: Rgba::rgb(0xD4, 0xD7, 0xDC),
            text_dim: Rgba::rgb(0x9A, 0xA0, 0xA8),
            row_hover: Rgba::rgb(0x14, 0x16, 0x1C),
            row_active: Rgba::rgb(0x12, 0x14, 0x1A),
            ctrl_bg: Rgba::rgb(0x1A, 0x1C, 0x23),
            ctrl_hover: Rgba::rgb(0x24, 0x27, 0x30),
            ctrl_active: Rgba::rgb(0x2C, 0x30, 0x3B),
            ctrl_border: Rgba::rgba(255, 255, 255, 18),
            seg_bg: Rgba::rgb(0x08, 0x09, 0x0C),
            solid_btn_bg: Rgba::rgb(0xF5, 0xF5, 0xF7),
            solid_btn_fg: Rgba::rgb(0x11, 0x13, 0x16),
            sw_off: Rgba::rgba(255, 255, 255, 28),
            sw_knob_off: Rgba::rgb(0x9A, 0xA0, 0xA8),
            sw_knob_on: Rgba::rgb(0xF5, 0xF5, 0xF7),
            ring_track: Rgba::rgba(255, 255, 255, 31),
            ring_s1: Rgba::rgb(14, 165, 233),
            ring_s2: Rgba::rgb(125, 211, 252),
            thumb: Rgba::rgba(255, 255, 255, 46),
            focus_line: Rgba::rgba(255, 255, 255, 76),
        }
    }

    /// Locked-in Light: Silver Metal shell + flat Soft Tint translucent option panels.
    fn light_with_name(mode_name: &'static str) -> Self {
        Self {
            mode_name,
            is_light: true,
            shell_a: Rgba::rgb(0xF2, 0xF4, 0xF8),
            shell_b: Rgba::rgb(0xDC, 0xE1, 0xE8),
            shell_c: Rgba::rgb(0xEA, 0xED, 0xF2),
            shell_top_tint: Rgba::rgba(255, 255, 255, 112),
            shell_top_stop: 0.28,
            shell_glow: Rgba::rgba(255, 255, 255, 224),
            top_bg: Rgba::rgba(255, 255, 255, 112),
            bot_bg: Rgba::rgba(214, 220, 230, 122),
            chrome_divider: Rgba::rgba(0, 0, 0, 23),
            tab_hover: Rgba::rgba(0, 0, 0, 17),
            tab_active: Rgba::rgba(0, 0, 0, 27),
            main_bg: Rgba::rgb(0xE8, 0xEC, 0xF2),
            surface_bg: Rgba::rgba(255, 255, 255, 174),
            card_border: Rgba::rgba(0, 0, 0, 26),
            divider: Rgba::rgba(0, 0, 0, 19),
            outer_border: Rgba::rgba(0, 0, 0, 43),
            accent_tint: Rgba::rgb(0xF3, 0xF5, 0xF8),
            modal_bg: Rgba::rgb(0xFA, 0xFB, 0xFD),
            toast_bg: Rgba::rgba(252, 253, 255, 248),
            accent: Rgba::rgb(0x11, 0x13, 0x16),
            sub: Rgba::rgb(0x2D, 0x31, 0x36),
            ok: Rgba::rgb(0x2D, 0x31, 0x36),
            danger: Rgba::rgb(0xB9, 0x1C, 0x1C),
            text_bright: Rgba::rgb(0x11, 0x13, 0x16),
            text_muted: Rgba::rgb(0x2D, 0x31, 0x36),
            text_dim: Rgba::rgb(0x52, 0x58, 0x61),
            row_hover: Rgba::rgba(255, 255, 255, 214),
            row_active: Rgba::rgba(255, 255, 255, 199),
            ctrl_bg: Rgba::rgba(0, 0, 0, 17),
            ctrl_hover: Rgba::rgba(0, 0, 0, 28),
            ctrl_active: Rgba::rgba(255, 255, 255, 245),
            ctrl_border: Rgba::rgba(0, 0, 0, 20),
            seg_bg: Rgba::rgba(0, 0, 0, 14),
            solid_btn_bg: Rgba::rgb(0x14, 0x16, 0x1B),
            solid_btn_fg: Rgba::rgb(0xF5, 0xF5, 0xF7),
            sw_off: Rgba::rgba(0, 0, 0, 38),
            sw_knob_off: Rgba::rgb(0xFF, 0xFF, 0xFF),
            sw_knob_on: Rgba::rgb(0xF5, 0xF5, 0xF7),
            ring_track: Rgba::rgba(0, 0, 0, 28),
            ring_s1: Rgba::rgb(2, 132, 199),
            ring_s2: Rgba::rgb(14, 165, 233),
            thumb: Rgba::rgba(0, 0, 0, 56),
            focus_line: Rgba::rgba(0, 0, 0, 87),
        }
    }

    pub fn from_mode(mode: &str) -> Self {
        match mode {
            "light" => Self::light(),
            "system" => {
                if system_prefers_light() {
                    Self::light_with_name("System")
                } else {
                    Self::dark_with_name("System")
                }
            }
            _ => Self::dark(),
        }
    }

    pub fn sw_on_track(&self) -> Rgba {
        if self.is_light {
            Rgba::rgb(0x1A, 0x1D, 0x24)
        } else {
            Rgba::rgba(255, 255, 255, 72)
        }
    }

    pub fn btn_accent_bg(&self) -> Rgba {
        self.accent.with_alpha(if self.is_light { 0.10 } else { 0.14 })
    }

    pub fn btn_accent_hover(&self) -> Rgba {
        self.accent.with_alpha(if self.is_light { 0.17 } else { 0.22 })
    }

    pub fn btn_danger_bg(&self) -> Rgba {
        self.danger.with_alpha(if self.is_light { 0.09 } else { 0.15 })
    }

    pub fn btn_danger_hover(&self) -> Rgba {
        self.danger.with_alpha(if self.is_light { 0.16 } else { 0.24 })
    }
}

fn read_hkcu_dword(subkey: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let name_w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hkey = std::mem::zeroed();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut val: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let mut kind: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            std::ptr::null(),
            &mut kind,
            &mut val as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        if rc == 0 && kind == REG_DWORD {
            Some(val)
        } else {
            None
        }
    }
}

pub fn system_prefers_light() -> bool {
    read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        "AppsUseLightTheme",
    )
    .map(|v| v != 0)
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_rgb_and_rgba_colors() {
        let fb = Rgba::rgb(1, 2, 3);
        assert_eq!(Rgba::from_hex("#0f172a", fb), Rgba::rgb(15, 23, 42));
        assert_eq!(Rgba::from_hex("rgb(245, 255, 250)", fb), Rgba::rgb(245, 255, 250));
        assert_eq!(Rgba::from_hex("rgba(10, 20, 30, 0.5)", fb), Rgba::rgba(10, 20, 30, 128));
        assert_eq!(Rgba::from_hex("invalid", fb), fb);
    }

    #[test]
    fn builds_opaque_anodized_metal_dark_and_light_palettes() {
        let d = Theme::dark();
        assert_eq!(d.shell_a, Rgba::rgb(0x16, 0x17, 0x1D));
        assert_eq!(d.shell_b, Rgba::rgb(0x07, 0x08, 0x0B));
        assert_eq!(d.surface_bg, Rgba::rgb(0x0D, 0x0E, 0x12));
        assert_eq!(d.main_bg.a, 255);
        assert_eq!(d.accent, Rgba::rgb(0xF5, 0xF5, 0xF7));

        let l = Theme::light();
        assert_eq!(l.shell_a, Rgba::rgb(0xF2, 0xF4, 0xF8));
        assert_eq!(l.shell_b, Rgba::rgb(0xDC, 0xE1, 0xE8));
        assert_eq!(l.surface_bg, Rgba::rgba(255, 255, 255, 174));
        assert_eq!(l.main_bg.a, 255);
        assert_eq!(l.accent, Rgba::rgb(0x11, 0x13, 0x16));
    }
}
