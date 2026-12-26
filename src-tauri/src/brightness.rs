// brightness.rs — native screen brightness with first-install exclusive backend detection.
//
// Matches Inex Island's approach: detects once on first run after install which single backend
// works on this PC and persists it in `%LOCALAPPDATA%\InexLink\brightness_mode.txt`:
//   - Wmi   : Laptop internal panel via WMI (`WmiMonitorBrightness` / `WmiSetBrightness`)
//   - Ddc   : External desktop monitor via Win32 DDC/CI (`SetMonitorBrightness`)
//   - Gamma : Last-resort GPU gamma ramp only when neither WMI nor DDC/CI exists (floor 15%)
//
// Subsequent calls load the cached mode directly without probing or touching other backends.
// Every call runs on a short-lived thread (clean COM state, zero idle RAM/CPU).
//
//   brightness::handle_voice_command(lnorm) -> Option<bool>   "brightness up", "set brightness 40" ...

use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;
use windows_sys::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows_sys::Win32::Graphics::Gdi::{GetDC, MonitorFromWindow, ReleaseDC, MONITOR_DEFAULTTOPRIMARY};
use windows_sys::Win32::UI::WindowsAndMessaging::GetDesktopWindow;

const STEP: i32 = 10;
/// Used for up / down when this PC reports no readable level (same default Island uses).
const UNKNOWN_LEVEL: u32 = 100;
static MODE: OnceLock<BrightnessMode> = OnceLock::new();

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BrightnessMode {
    Wmi,
    Ddc,
    Gamma,
}

fn mode_path() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join("InexLink");
        let _ = std::fs::create_dir_all(&dir);
        return dir.join("brightness_mode.txt");
    }
    PathBuf::from("brightness_mode.txt")
}

pub fn parse_mode(raw: &str) -> Option<BrightnessMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "wmi" => Some(BrightnessMode::Wmi),
        "ddc" => Some(BrightnessMode::Ddc),
        "gamma" => Some(BrightnessMode::Gamma),
        _ => None,
    }
}

pub fn mode_as_str(mode: BrightnessMode) -> &'static str {
    match mode {
        BrightnessMode::Wmi => "wmi",
        BrightnessMode::Ddc => "ddc",
        BrightnessMode::Gamma => "gamma",
    }
}

pub fn resolve_mode(has_wmi: bool, has_ddc: bool) -> BrightnessMode {
    if has_wmi {
        BrightnessMode::Wmi
    } else if has_ddc {
        BrightnessMode::Ddc
    } else {
        BrightnessMode::Gamma
    }
}

fn load_saved_mode() -> Option<BrightnessMode> {
    std::fs::read_to_string(mode_path())
        .ok()
        .and_then(|s| parse_mode(&s))
}

fn save_mode(mode: BrightnessMode) {
    let _ = std::fs::write(mode_path(), mode_as_str(mode));
}

fn default_true() -> bool {
    true
}

#[link(name = "gdi32")]
extern "system" {
    fn SetDeviceGammaRamp(hdc: *mut c_void, ramp: *const c_void) -> i32;
}

#[derive(Deserialize, Debug)]
#[serde(rename = "WmiMonitorBrightness")]
#[serde(rename_all = "PascalCase")]
struct MonitorBrightness {
    #[serde(default = "default_true")]
    active: bool,
    current_brightness: u8,
}

#[derive(Deserialize, Debug)]
#[serde(rename = "WmiMonitorBrightnessMethods")]
#[serde(rename_all = "PascalCase")]
struct MonitorMethods {
    #[serde(rename = "__Path")]
    path: String,
    #[serde(default = "default_true")]
    active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct SetBrightnessIn {
    // WMI IWbemClassObject::Put requires VT_I4 for uint32 Timeout and VT_UI1 for uint8 Brightness.
    timeout: i32,
    brightness: u8,
}

#[derive(Deserialize, Debug)]
struct NoOut {}

// ───────────────────────── layers ─────────────────────────

fn wmi_connect() -> Option<wmi::WMIConnection> {
    let com = wmi::COMLibrary::new().ok()?;
    wmi::WMIConnection::with_namespace_path("root\\WMI", com).ok()
}

/// Runs `f` on every physical monitor of the primary display.
unsafe fn for_each_primary_monitor<T>(mut f: impl FnMut(*mut c_void) -> Option<T>) -> Option<T> {
    let hmon = MonitorFromWindow(GetDesktopWindow(), MONITOR_DEFAULTTOPRIMARY);
    let mut count = 0u32;
    if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count) == 0 || count == 0 {
        return None;
    }
    let mut mons: Vec<PHYSICAL_MONITOR> = vec![std::mem::zeroed(); count as usize];
    if GetPhysicalMonitorsFromHMONITOR(hmon, count, mons.as_mut_ptr()) == 0 {
        return None;
    }
    let mut out = None;
    for m in &mons {
        let handle = m.hPhysicalMonitor; // packed struct: copy the field, never borrow it
        if let Some(v) = f(handle) {
            out = Some(v);
        }
    }
    DestroyPhysicalMonitors(count, mons.as_ptr());
    out
}

fn ddc_get() -> Option<u32> {
    unsafe {
        for_each_primary_monitor(|h| {
            let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
            if GetMonitorBrightness(h, &mut min, &mut cur, &mut max) == 0 || max <= min {
                return None;
            }
            Some(((cur.saturating_sub(min)) * 100 + (max - min) / 2) / (max - min))
        })
    }
}

fn ddc_set(level: u32) -> bool {
    unsafe {
        for_each_primary_monitor(|h| {
            let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
            if GetMonitorBrightness(h, &mut min, &mut cur, &mut max) == 0 || max <= min {
                return None;
            }
            let raw = min + (level * (max - min) + 50) / 100;
            if SetMonitorBrightness(h, raw) != 0 {
                Some(())
            } else {
                None
            }
        })
        .is_some()
    }
}

fn has_wmi_methods(con: &wmi::WMIConnection) -> bool {
    con.raw_query::<MonitorMethods>("SELECT * FROM WmiMonitorBrightnessMethods")
        .map(|items| !items.is_empty())
        .unwrap_or(false)
}

fn read_wmi_brightness(con: &wmi::WMIConnection) -> Option<u32> {
    let list = con.query::<MonitorBrightness>().ok()?;
    list.iter()
        .find(|b| b.active)
        .or_else(|| list.first())
        .map(|b| (b.current_brightness as u32).min(100))
}

fn wmi_get() -> Option<u32> {
    let con = wmi_connect()?;
    read_wmi_brightness(&con)
}

fn wmi_set(level: u32) -> bool {
    let Some(con) = wmi_connect() else { return false };
    let items: Vec<MonitorMethods> = con
        .raw_query("SELECT * FROM WmiMonitorBrightnessMethods")
        .unwrap_or_default();
    if items.is_empty() {
        return false;
    }
    let has_active = items.iter().any(|m| m.active);
    let mut ok = false;
    for m in items.iter().filter(|m| !has_active || m.active) {
        ok |= con
            .exec_instance_method::<MonitorMethods, SetBrightnessIn, NoOut>(
                &m.path,
                "WmiSetBrightness",
                SetBrightnessIn { timeout: 0, brightness: level.min(100) as u8 },
            )
            .is_ok();
    }
    ok
}

fn gamma_set(level: u32) -> bool {
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return false;
        }
        // 0..100 → factor 0.15..1.0 so the screen never goes pitch black
        let factor = 0.15 + (level.min(100) as f64 / 100.0) * 0.85;
        let mut ramp = [0u16; 768];
        for i in 0..256usize {
            let v = ((i as f64) * 256.0 * factor).min(65535.0) as u16;
            ramp[i] = v;
            ramp[256 + i] = v;
            ramp[512 + i] = v;
        }
        let ok = SetDeviceGammaRamp(dc, ramp.as_ptr() as *const c_void) != 0;
        ReleaseDC(std::ptr::null_mut(), dc);
        ok
    }
}

// ───────────────────────── public API ─────────────────────────

fn on_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::spawn(f).join().ok()
}

fn ensure_mode() -> BrightnessMode {
    if let Some(&m) = MODE.get() {
        return m;
    }
    if let Some(saved) = load_saved_mode() {
        let _ = MODE.set(saved);
        return saved;
    }
    let mode = on_thread(|| {
        let has_wmi = wmi_connect()
            .as_ref()
            .filter(|c| has_wmi_methods(c))
            .and_then(read_wmi_brightness)
            .is_some();
        let has_ddc = if !has_wmi { ddc_get().is_some() } else { false };
        resolve_mode(has_wmi, has_ddc)
    })
    .unwrap_or(BrightnessMode::Gamma);
    save_mode(mode);
    let _ = MODE.set(mode);
    println!("🔆 Detected exclusive brightness backend: {}", mode_as_str(mode));
    mode
}

/// Current brightness 0..100 from the detected exclusive backend. None if unreadable.
pub fn get() -> Option<u32> {
    let mode = ensure_mode();
    on_thread(move || match mode {
        BrightnessMode::Wmi => wmi_get(),
        BrightnessMode::Ddc => ddc_get(),
        BrightnessMode::Gamma => None,
    })
    .flatten()
}

/// Sets brightness 0..100 using ONLY the cached exclusive backend (matches Inex Island).
pub fn set(level: u32) -> bool {
    let level = level.min(100);
    let mode = ensure_mode();
    on_thread(move || match mode {
        BrightnessMode::Wmi => wmi_set(level),
        BrightnessMode::Ddc => ddc_set(level),
        BrightnessMode::Gamma => gamma_set(level),
    })
    .unwrap_or(false)
}

/// Moves brightness by `delta` percent points (clamped to 0..100).
pub fn change(delta: i32) -> bool {
    let cur = get().unwrap_or(UNKNOWN_LEVEL) as i32;
    set((cur + delta).clamp(0, 100) as u32)
}

// ───────────────────────── voice parsing ─────────────────────────

fn word_number(w: &str) -> Option<u32> {
    Some(match w {
        "zero" => 0,
        "five" => 5,
        "ten" => 10,
        "fifteen" => 15,
        "twenty" => 20,
        "twentyfive" => 25,
        "thirty" => 30,
        "thirtyfive" => 35,
        "forty" => 40,
        "fortyfive" => 45,
        "fifty" => 50,
        "fiftyfive" => 55,
        "sixty" => 60,
        "sixtyfive" => 65,
        "seventy" => 70,
        "seventyfive" => 75,
        "eighty" => 80,
        "eightyfive" => 85,
        "ninety" => 90,
        "ninetyfive" => 95,
        "hundred" => 100,
        _ => return None,
    })
}

fn find_number(words: &[&str]) -> Option<u32> {
    for w in words {
        if w.chars().all(|c| c.is_ascii_digit()) && !w.is_empty() {
            if let Ok(v) = w.parse::<u32>() {
                if v <= 100 {
                    return Some(v);
                }
            }
        } else if let Some(v) = word_number(w) {
            return Some(v);
        }
    }
    None
}

fn mentions_brightness(l: &str) -> bool {
    l.contains("brightness")
        || l.contains("bright ness")
        || l.contains("brightnes")
        || l.contains("britness")
        || l.contains("brightner")
}

/// `l` is the already-normalised command line (lower-case, punctuation → spaces).
/// Some(result) when the line is a brightness command, None otherwise.
pub fn handle_voice_command(l: &str) -> Option<bool> {
    let words: Vec<&str> = l.split_whitespace().collect();
    let has = |w: &str| words.contains(&w);

    let named = mentions_brightness(l);
    // "make it brighter" / "dimmer" work without the word "brightness"
    let comparative = has("brighter") || has("dimmer") || has("dim");
    if !named && !comparative {
        return None;
    }

    let up = has("up") || has("increase") || has("raise") || has("higher") || has("more")
        || has("brighter") || has("barao") || has("badhao") || has("bara") || has("barau");
    let down = has("down") || has("decrease") || has("lower") || has("less") || has("reduce")
        || has("dimmer") || has("dim") || has("kom") || has("kam") || has("komao") || has("kamao");

    let by = has("by");
    let number = find_number(&words);

    if let Some(n) = number {
        if by && (up || down) {
            let sign = if down && !up { -1 } else { 1 };
            return Some(change(sign * n as i32));
        }
        println!("🔆 Brightness → {n}%");
        return Some(set(n));
    }
    if has("max") || has("maximum") || has("full") {
        println!("🔆 Brightness → 100%");
        return Some(set(100));
    }
    if has("min") || has("minimum") || has("lowest") {
        println!("🔅 Brightness → 0%");
        return Some(set(0));
    }
    if up && !down {
        println!("🔆 Brightness +{STEP}%");
        return Some(change(STEP));
    }
    if down && !up {
        println!("🔅 Brightness -{STEP}%");
        return Some(change(-STEP));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_and_roundtrips_brightness_modes_exclusively() {
        assert_eq!(resolve_mode(true, true), BrightnessMode::Wmi);
        assert_eq!(resolve_mode(true, false), BrightnessMode::Wmi);
        assert_eq!(resolve_mode(false, true), BrightnessMode::Ddc);
        assert_eq!(resolve_mode(false, false), BrightnessMode::Gamma);

        for mode in [BrightnessMode::Wmi, BrightnessMode::Ddc, BrightnessMode::Gamma] {
            assert_eq!(parse_mode(mode_as_str(mode)), Some(mode));
        }
        assert_eq!(parse_mode(" WMI \n"), Some(BrightnessMode::Wmi));
        assert_eq!(parse_mode("unknown"), None);
    }
}
