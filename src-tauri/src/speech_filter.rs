//! Pure-Rust voice-band DSP gate (300-3400 Hz) to drop room knocks, clicks, fan hum,
//! and broadband hiss before any speech-to-text network request runs.

use std::f32::consts::PI;

const SAMPLE_RATE: f32 = 16_000.0;
const FRAME_SAMPLES: usize = 480; // 30ms @ 16 kHz

#[derive(Debug, Clone, Copy)]
struct BiquadBandPass {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl BiquadBandPass {
    /// Constant-skirt-gain 2nd-order bandpass centered around speech formants (1100 Hz, Q=0.7).
    fn new(center_hz: f32, q: f32) -> Self {
        let w0 = 2.0 * PI * center_hz / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: alpha / a0,
            b1: 0.0,
            b2: -alpha / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Validates that a 16 kHz capture contains sustained human speech-band vocal activity
/// rather than brief desk/keyboard clicks, sub-bass rumble, or high-frequency static.
pub fn is_likely_human_speech(samples_16k: &[f32], trigger_thresh: f32) -> bool {
    if samples_16k.len() < FRAME_SAMPLES * 3 {
        return false;
    }

    let min_voice_rms = (trigger_thresh * 0.45).clamp(0.0045, 0.025);
    let mut bp = BiquadBandPass::new(1100.0, 0.707);
    let mut voiced_frames = 0usize;

    for frame in samples_16k.as_chunks::<FRAME_SAMPLES>().0 {
        let mut raw_sq = 0.0f32;
        let mut voice_sq = 0.0f32;
        let mut crossings = 0usize;
        let mut prev_pos = bp.process(frame[0]) >= 0.0;
        let n = frame.len() as f32;

        for &s in frame {
            raw_sq += s * s;
            let v = bp.process(s);
            voice_sq += v * v;
            let pos = v >= 0.0;
            if pos != prev_pos {
                crossings += 1;
                prev_pos = pos;
            }
        }

        let raw_rms = (raw_sq / n).sqrt();
        let voice_rms = (voice_sq / n).sqrt();
        let zcr = crossings as f32 / n;
        let ratio = voice_rms / raw_rms.max(1e-6);

        if voice_rms >= min_voice_rms && ratio >= 0.30 && (0.015..=0.42).contains(&zcr) {
            voiced_frames += 1;
            if voiced_frames >= 3 {
                return true;
            }
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_wave(freq_hz: f32, secs: f32, amp: f32) -> Vec<f32> {
        let n = (SAMPLE_RATE * secs) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE;
                (2.0 * PI * freq_hz * t).sin() * amp
            })
            .collect()
    }

    #[test]
    fn accepts_human_speech_formants() {
        let n = (SAMPLE_RATE * 0.30) as usize;
        let speech: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE;
                0.04 * (2.0 * PI * 240.0 * t).sin()
                    + 0.05 * (2.0 * PI * 750.0 * t).sin()
                    + 0.03 * (2.0 * PI * 1850.0 * t).sin()
            })
            .collect();
        assert!(is_likely_human_speech(&speech, 0.012));
    }

    #[test]
    fn rejects_sub_bass_fan_or_table_rumble() {
        let rumble = sine_wave(80.0, 0.35, 0.09);
        assert!(!is_likely_human_speech(&rumble, 0.012));
    }

    #[test]
    fn rejects_brief_keyboard_or_mouse_click() {
        let mut buf = vec![0.0f32; (SAMPLE_RATE * 0.30) as usize];
        for (i, sample) in buf.iter_mut().take(320).enumerate() {
            let t = i as f32 / SAMPLE_RATE;
            *sample = 0.25 * (2.0 * PI * 1200.0 * t).sin();
        }
        assert!(!is_likely_human_speech(&buf, 0.012));
    }

    #[test]
    fn rejects_high_frequency_hiss() {
        let hiss = sine_wave(6200.0, 0.35, 0.06);
        assert!(!is_likely_human_speech(&hiss, 0.012));
    }
}
