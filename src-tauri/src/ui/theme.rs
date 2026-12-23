//! Borderless Matte Native theme system with 3 modes: Dark, Light, and Windows Default (System).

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
    pub top_bg: Rgba,
    pub bot_bg: Rgba,
    pub main_bg: Rgba,
    pub surface_bg: Rgba,
    pub card_border: Rgba,
    pub divider: Rgba,
    pub outer_border: Rgba,
    pub accent_tint: Rgba,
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

    fn dark_with_name(mode_name: &'static str) -> Self {
        Self {
            mode_name,
            is_light: false,
            top_bg: Rgba::rgba(255, 255, 255, 6),
            bot_bg: Rgba::rgba(0, 0, 0, 36),
            main_bg: Rgba::rgba(32, 36, 38, 143),
            surface_bg: Rgba::rgba(255, 255, 255, 11),
            card_border: Rgba::rgba(0, 0, 0, 51),
            divider: Rgba::rgba(255, 255, 255, 18),
            outer_border: Rgba::rgba(255, 255, 255, 26),
            accent_tint: Rgba::rgb(32, 36, 38),
            accent: Rgba::rgb(0xF5, 0xF5, 0xF7),
            sub: Rgba::rgb(0xD0, 0xD3, 0xD5),
            ok: Rgba::rgb(0xD0, 0xD3, 0xD5),
            danger: Rgba::rgb(0xE0, 0x6C, 0x75),
            text_bright: Rgba::rgb(0xF5, 0xF5, 0xF7),
            text_muted: Rgba::rgb(0xD0, 0xD3, 0xD5),
            text_dim: Rgba::rgb(0xAE, 0xB4, 0xB7),
            row_hover: Rgba::rgba(255, 255, 255, 13),
            row_active: Rgba::rgba(255, 255, 255, 19),
            ctrl_bg: Rgba::rgba(255, 255, 255, 18),
            ctrl_hover: Rgba::rgba(255, 255, 255, 28),
            ctrl_active: Rgba::rgba(255, 255, 255, 34),
            thumb: Rgba::rgba(255, 255, 255, 42),
            focus_line: Rgba::rgba(255, 255, 255, 72),
        }
    }

    fn light_with_name(mode_name: &'static str) -> Self {
        Self {
            mode_name,
            is_light: true,
            top_bg: Rgba::rgba(255, 255, 255, 72),
            bot_bg: Rgba::rgba(255, 255, 255, 84),
            main_bg: Rgba::rgba(243, 246, 248, 214),
            surface_bg: Rgba::rgba(255, 255, 255, 178),
            card_border: Rgba::rgba(0, 0, 0, 26),
            divider: Rgba::rgba(0, 0, 0, 22),
            outer_border: Rgba::rgba(0, 0, 0, 38),
            accent_tint: Rgba::rgb(243, 246, 248),
            accent: Rgba::rgb(0x11, 0x13, 0x16),
            sub: Rgba::rgb(0x2D, 0x31, 0x36),
            ok: Rgba::rgb(0x2D, 0x31, 0x36),
            danger: Rgba::rgb(0xB9, 0x1C, 0x1C),
            text_bright: Rgba::rgb(0x11, 0x13, 0x16),
            text_muted: Rgba::rgb(0x2D, 0x31, 0x36),
            text_dim: Rgba::rgb(0x43, 0x48, 0x4F),
            row_hover: Rgba::rgba(255, 255, 255, 130),
            row_active: Rgba::rgba(255, 255, 255, 185),
            ctrl_bg: Rgba::rgba(0, 0, 0, 20),
            ctrl_hover: Rgba::rgba(0, 0, 0, 34),
            ctrl_active: Rgba::rgba(255, 255, 255, 240),
            thumb: Rgba::rgba(0, 0, 0, 62),
            focus_line: Rgba::rgba(0, 0, 0, 92),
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

    /// ABGR tint color with alpha=1 so SWCA provides pure frosted blur behind D2D tint.
    pub fn swca_gradient_color(&self) -> u32 {
        (self.accent_tint.r as u32)
            | ((self.accent_tint.g as u32) << 8)
            | ((self.accent_tint.b as u32) << 16)
            | (1 << 24)
    }

    pub fn sw_on_track(&self) -> Rgba {
        if self.is_light {
            Rgba::rgba(0, 0, 0, 74)
        } else {
            Rgba::rgba(255, 255, 255, 66)
        }
    }

    pub fn btn_accent_bg(&self) -> Rgba {
        self.accent.with_alpha(if self.is_light { 0.10 } else { 0.14 })
    }

    pub fn btn_accent_hover(&self) -> Rgba {
        self.accent.with_alpha(if self.is_light { 0.18 } else { 0.22 })
    }

    pub fn btn_danger_bg(&self) -> Rgba {
        self.danger.with_alpha(if self.is_light { 0.12 } else { 0.16 })
    }

    pub fn btn_danger_hover(&self) -> Rgba {
        self.danger.with_alpha(if self.is_light { 0.20 } else { 0.26 })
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
    fn builds_pure_mono_mica_dark_and_light_palettes() {
        let d = Theme::dark();
        assert_eq!(d.main_bg, Rgba::rgba(32, 36, 38, 143));
        assert_eq!(d.accent, Rgba::rgb(0xF5, 0xF5, 0xF7));
        assert_eq!(d.swca_gradient_color(), 0x0126_2420);

        let l = Theme::light();
        assert_eq!(l.main_bg, Rgba::rgba(243, 246, 248, 214));
        assert_eq!(l.accent, Rgba::rgb(0x11, 0x13, 0x16));
        assert_eq!(l.swca_gradient_color(), 0x01F8_F6F3);
    }
}
