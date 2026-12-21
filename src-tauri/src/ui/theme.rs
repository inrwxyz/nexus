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
    pub main_bg: Rgba,
    pub surface_bg: Rgba,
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
        Self::dark_with_accent(Rgba::rgb(0xE8, 0xC4, 0x84), "Dark")
    }

    pub fn light() -> Self {
        Self::light_with_accent(Rgba::rgb(0x1A, 0x62, 0xB8), "Light")
    }

    fn dark_with_accent(accent: Rgba, mode_name: &'static str) -> Self {
        Self {
            mode_name,
            is_light: false,
            top_bg: Rgba::rgb(0x06, 0x06, 0x08),
            main_bg: Rgba::rgb(0x0B, 0x0B, 0x0E),
            surface_bg: Rgba::rgb(0x08, 0x08, 0x0A),
            accent,
            sub: Rgba::rgb(0xB0, 0xA6, 0x9C),
            ok: Rgba::rgb(0xA8, 0xCC, 0x8A),
            danger: Rgba::rgb(0xE0, 0x6C, 0x75),
            text_bright: Rgba::rgb(0xE2, 0xE4, 0xE8),
            text_muted: Rgba::rgb(0x94, 0x98, 0xA0),
            text_dim: Rgba::rgb(0x5F, 0x63, 0x6D),
            row_hover: Rgba::rgba(255, 255, 255, 9),
            row_active: Rgba::rgba(255, 255, 255, 16),
            ctrl_bg: Rgba::rgba(255, 255, 255, 14),
            ctrl_hover: Rgba::rgba(255, 255, 255, 24),
            ctrl_active: Rgba::rgba(255, 255, 255, 32),
            thumb: Rgba::rgba(255, 255, 255, 42),
            focus_line: Rgba::rgba(255, 255, 255, 58),
        }
    }

    fn light_with_accent(accent: Rgba, mode_name: &'static str) -> Self {
        Self {
            mode_name,
            is_light: true,
            top_bg: Rgba::rgb(0xEA, 0xEC, 0xEF),
            main_bg: Rgba::rgb(0xF6, 0xF7, 0xF9),
            surface_bg: Rgba::rgb(0xF0, 0xF2, 0xF5),
            accent,
            sub: Rgba::rgb(0x7A, 0x44, 0x9E),
            ok: Rgba::rgb(0x4A, 0x76, 0x2A),
            danger: Rgba::rgb(0xC4, 0x2B, 0x1C),
            text_bright: Rgba::rgb(0x1A, 0x1C, 0x20),
            text_muted: Rgba::rgb(0x52, 0x56, 0x5E),
            text_dim: Rgba::rgb(0x7A, 0x7E, 0x86),
            row_hover: Rgba::rgba(0, 0, 0, 9),
            row_active: Rgba::rgba(0, 0, 0, 16),
            ctrl_bg: Rgba::rgba(0, 0, 0, 15),
            ctrl_hover: Rgba::rgba(0, 0, 0, 26),
            ctrl_active: Rgba::rgba(0, 0, 0, 36),
            thumb: Rgba::rgba(0, 0, 0, 48),
            focus_line: Rgba::rgba(0, 0, 0, 68),
        }
    }

    pub fn from_mode(mode: &str) -> Self {
        match mode {
            "light" => Self::light(),
            "system" => {
                let is_light = system_prefers_light();
                let os_accent = read_windows_accent_color(is_light);
                if is_light {
                    Self::light_with_accent(
                        os_accent.unwrap_or(Rgba::rgb(0x1A, 0x62, 0xB8)),
                        "System",
                    )
                } else {
                    Self::dark_with_accent(
                        os_accent.unwrap_or(Rgba::rgb(0xE8, 0xC4, 0x84)),
                        "System",
                    )
                }
            }
            _ => Self::dark(),
        }
    }

    pub fn sw_on_track(&self) -> Rgba {
        self.main_bg.blend(self.accent, if self.is_light { 0.24 } else { 0.28 })
    }

    pub fn btn_accent_bg(&self) -> Rgba {
        self.accent.with_alpha(if self.is_light { 0.14 } else { 0.16 })
    }

    pub fn btn_accent_hover(&self) -> Rgba {
        self.accent.with_alpha(if self.is_light { 0.22 } else { 0.26 })
    }

    pub fn btn_danger_bg(&self) -> Rgba {
        self.danger.with_alpha(if self.is_light { 0.12 } else { 0.15 })
    }

    pub fn btn_danger_hover(&self) -> Rgba {
        self.danger.with_alpha(if self.is_light { 0.20 } else { 0.25 })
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

fn read_windows_accent_color(is_light_bg: bool) -> Option<Rgba> {
    let abgr = read_hkcu_dword("Software\\Microsoft\\Windows\\DWM", "AccentColor")?;
    let r = (abgr & 0xFF) as u8;
    let g = ((abgr >> 8) & 0xFF) as u8;
    let b = ((abgr >> 16) & 0xFF) as u8;
    // Clamp luminance softly so OS accent stays readable against matte dark/light backgrounds.
    let lum = 0.2126 * (r as f32) + 0.7152 * (g as f32) + 0.0722 * (b as f32);
    let col = Rgba::rgb(r, g, b);
    if is_light_bg {
        if lum > 155.0 {
            Some(col.blend(Rgba::rgb(20, 24, 32), 0.35))
        } else {
            Some(col)
        }
    } else if lum < 95.0 {
        Some(col.blend(Rgba::rgb(240, 244, 250), 0.42))
    } else {
        Some(col)
    }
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
}
