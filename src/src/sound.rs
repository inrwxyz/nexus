use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

static SCREENSHOT_SOUND_WAV: &[u8] = include_bytes!("../assets/screenshot.wav");

/// Plays the camera shutter sound asynchronously without blocking.
/// Zero runtime allocation / disk overhead (embedded directly in .rdata).
pub fn play_screenshot_sound() {
    unsafe {
        PlaySoundW(
            SCREENSHOT_SOUND_WAV.as_ptr() as *const u16,
            std::ptr::null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}
