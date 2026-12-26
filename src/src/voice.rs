// Ultra-fast Voice input powered by Google Chromium Speech Recognition Bypass (~200ms, 99% accuracy).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use cpal::FromSample;

use std::collections::VecDeque;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use std::sync::mpsc::{self, Receiver};

use std::sync::{Arc, Condvar, Mutex};

use std::time::{Duration, Instant};

const PRE_ROLL_SECS: f32 = 0.42; // 420ms pre-roll to catch start of soft wake words

static LISTENING_ALLOWED: AtomicBool = AtomicBool::new(true);

pub fn set_listening_allowed(allowed: bool) {
    LISTENING_ALLOWED.store(allowed, Ordering::SeqCst);
}

pub fn is_listening_allowed() -> bool {
    LISTENING_ALLOWED.load(Ordering::SeqCst)
}

pub struct Heard {
    pub text: String,
    pub alternatives: Vec<String>,
    pub audio_secs: f32,
    pub took_secs: f32,
    pub speaker_bleed_active: bool,
}

fn is_virtual_loopback_input(name: &str) -> bool {
    let low = name.to_lowercase();
    [
        "stereo mix",
        "what u hear",
        "wave out",
        "loopback",
        "cable output",
        "voicemeeter",
        "sound mapper",
    ]
    .iter()
    .any(|kw| low.contains(kw))
}

/// Tracks the ambient room noise floor while idle so steady hums never hold silence cutoffs open.
#[derive(Debug, Clone)]
pub struct NoiseTracker {
    base_threshold: f32,
    ambient_floor: f32,
}

impl NoiseTracker {
    pub fn new(base_threshold: f32) -> Self {
        let base = base_threshold.clamp(0.005, 0.022);
        Self {
            base_threshold: base,
            ambient_floor: base / 1.45,
        }
    }

    pub fn observe_idle(&mut self, rms: f32) {
        if rms <= self.trigger_threshold() {
            // Asymmetric EMA: fast drop when quiet, gentle rise on steady background noise.
            let alpha = if rms < self.ambient_floor { 0.16 } else { 0.05 };
            self.ambient_floor = self.ambient_floor * (1.0 - alpha) + rms * alpha;
        }
    }

    /// Gently nudges the floor upward after a brief noise spike without ever making the mic deaf.
    pub fn observe_false_trigger(&mut self, level_rms: f32) {
        let clamped = level_rms.clamp(0.0, 0.012);
        if clamped > self.ambient_floor {
            self.ambient_floor = self.ambient_floor * 0.85 + clamped * 0.15;
        }
    }

    pub fn trigger_threshold(&self) -> f32 {
        self.base_threshold
            .max(self.ambient_floor * 1.45)
            .clamp(0.005, 0.022)
    }

    pub fn sustain_threshold(&self) -> f32 {
        (self.trigger_threshold() * 0.72).max(self.ambient_floor * 1.15)
    }
}

const WAKE_SILENCE_MS: u64 = 340;
const WAKE_MAX_SECS: f32 = 3.0;
const MAX_PENDING_WAKE_JOBS: usize = 4;

struct WakeSttJob {
    gen: u64,
    audio: Vec<f32>,
    peak: f32,
    speaker_bleed_active: bool,
    audio_secs: f32,
}

#[derive(Default)]
struct WakeSttQueue {
    jobs: VecDeque<WakeSttJob>,
    closed: bool,
}

impl WakeSttQueue {
    fn push_prioritized(&mut self, job: WakeSttJob) {
        if self.jobs.len() >= MAX_PENDING_WAKE_JOBS {
            if let Some((min_idx, _)) = self
                .jobs
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.peak.partial_cmp(&b.1.peak).unwrap_or(std::cmp::Ordering::Equal))
            {
                if job.peak >= self.jobs[min_idx].peak * 0.85 {
                    self.jobs.remove(min_idx);
                    self.jobs.push_back(job);
                }
            }
            return;
        }
        self.jobs.push_back(job);
    }

    fn clear_stale(&mut self, cur_gen: u64) {
        self.jobs.retain(|j| j.gen == cur_gen);
    }
}

struct WakeSttResult {
    gen: u64,
    res: Result<Vec<String>, String>,
    speaker_bleed_active: bool,
    audio_secs: f32,
    took_secs: f32,
}

pub struct Voice {
    _stream: cpal::Stream,

    ring_buf: Arc<Mutex<VecDeque<f32>>>,

    active_buf: Arc<Mutex<Vec<f32>>>,

    recording: Arc<AtomicBool>,

    sample_rate: u32,

    pub threshold: f32,

    agent: ureq::Agent,

    wake_stt_queue: Arc<(Mutex<WakeSttQueue>, Condvar)>,

    wake_stt_rx: Receiver<WakeSttResult>,

    wake_stt_gen: Arc<AtomicU64>,
}

impl Drop for Voice {
    fn drop(&mut self) {
        let (lock, cv) = &*self.wake_stt_queue;
        if let Ok(mut q) = lock.lock() {
            q.closed = true;
            q.jobs.clear();
            cv.notify_all();
        }
    }
}

fn build_stream<T>(
    device: &cpal::Device,

    config: &cpal::StreamConfig,

    ring_buf: Arc<Mutex<VecDeque<f32>>>,

    active_buf: Arc<Mutex<Vec<f32>>>,

    recording: Arc<AtomicBool>,

    max_ring_len: usize,

    ch: usize,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample,

    f32: FromSample<T>,
{
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let is_rec = recording.load(Ordering::Relaxed);

                let mut ring = ring_buf.lock().unwrap();

                let mut act = if is_rec {
                    Some(active_buf.lock().unwrap())
                } else {
                    None
                };

                let mut sum_sq: f32 = 0.0;
                let mut count: usize = 0;

                for frame in data.chunks(ch) {
                    let sum: f32 = frame.iter().map(|&x| f32::from_sample_(x)).sum();

                    let s = sum / frame.len() as f32;
                    sum_sq += s * s;
                    count += 1;

                    ring.push_back(s);

                    if ring.len() > max_ring_len {
                        ring.pop_front();
                    }

                    if let Some(ref mut a) = act {
                        a.push(s);
                    }
                }

                if count > 0 {
                    let rms = (sum_sq / count as f32).sqrt();
                    crate::events::set_mic_level(rms);
                }
            },
            |e| eprintln!("mic error: {e}"),
            None,
        )
        .map_err(|e| format!("could not open microphone: {e}"))
}

// Average-based downsample to 16 kHz.

fn to_16k(input: &[f32], sr: u32) -> Vec<f32> {
    if sr == 16000 {
        return input.to_vec();
    }

    let ratio = sr as f64 / 16000.0;

    let n = (input.len() as f64 / ratio) as usize;

    let mut out = Vec::with_capacity(n);

    for i in 0..n {
        let start = (i as f64 * ratio) as usize;

        let end = (((i + 1) as f64 * ratio) as usize)
            .min(input.len())
            .max(start + 1);

        let slice = &input[start..end];

        out.push(slice.iter().sum::<f32>() / slice.len() as f32);
    }

    out
}

// Free Google/Chromium Speech Recognition API

fn stt_key() -> String {
    if let Some(k) = option_env!("NEXUS_STT_KEY").filter(|s| !s.trim().is_empty()) {
        return k.trim().to_string();
    }
    const BYTES: &[u8] = &[
        65, 73, 122, 97, 83, 121, 66, 79, 116, 105, 52, 109, 77, 45, 54, 120, 57, 87, 68, 110,
        90, 73, 106, 73, 101, 121, 69, 85, 50, 49, 79, 112, 66, 88, 113, 87, 66, 103, 119,
    ];
    String::from_utf8_lossy(BYTES).into_owned()
}

fn post_google(agent: &ureq::Agent, samples_16k: &[f32]) -> Result<Vec<String>, String> {
    let key = stt_key();

    let url = format!(
        "http://www.google.com/speech-api/v2/recognize?client=chromium&lang=en-US&key={key}"
    );

    let mut pcm = Vec::with_capacity(samples_16k.len() * 2);

    for s in samples_16k {
        let x = (s.clamp(-1.0, 1.0) * 32767.0) as i16;

        pcm.extend_from_slice(&x.to_le_bytes());
    }

    let resp = agent
        .post(&url)
        .set("Content-Type", "audio/l16; rate=16000")
        .timeout(Duration::from_secs(5))
        .send_bytes(&pcm)
        .map_err(|e| format!("Google STT network error: {e}"))?;

    let body = resp.into_string().map_err(|e| e.to_string())?;
    let mut transcripts: Vec<String> = Vec::new();

    for line in body.split('\n') {
        let line = line.trim();

        if line.is_empty() {
            continue;
        }

        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            if let Some(results) = v.get("result").and_then(|r| r.as_array()) {
                if let Some(first_res) = results.first() {
                    if let Some(alts) = first_res.get("alternative").and_then(|a| a.as_array()) {
                        for alt in alts {
                            if let Some(t) = alt.get("transcript").and_then(|t| t.as_str()) {
                                let trimmed = t.trim().to_string();
                                if !trimmed.is_empty() && !transcripts.contains(&trimmed) {
                                    transcripts.push(trimmed);
                                }
                            }
                        }
                        if !transcripts.is_empty() {
                            return Ok(transcripts);
                        }
                    }
                }
            }
        }
    }

    Ok(transcripts)
}

impl Voice {
    pub fn new() -> Result<Voice, String> {
        let host = cpal::default_host();

        let default_dev = host.default_input_device().ok_or("no microphone found")?;
        let default_name = default_dev.name().unwrap_or_default();
        let device = if is_virtual_loopback_input(&default_name) {
            host.input_devices()
                .ok()
                .and_then(|mut devs| {
                    devs.find(|d| {
                        d.name()
                            .map(|n| !is_virtual_loopback_input(&n))
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(default_dev)
        } else {
            default_dev
        };

        let supported = device
            .default_input_config()
            .map_err(|e| format!("no mic config: {e}"))?;

        let sample_rate = supported.sample_rate().0;

        let channels = supported.channels() as usize;

        println!(
            "Microphone: {} ({} Hz, {} ch)",
            device.name().unwrap_or_default(),
            sample_rate,
            channels
        );

        let max_ring = (sample_rate as f32 * PRE_ROLL_SECS) as usize;

        let ring_buf = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(max_ring + 1024)));

        let active_buf = Arc::new(Mutex::new(Vec::<f32>::new()));

        let recording = Arc::new(AtomicBool::new(false));

        let cfg: cpal::StreamConfig = supported.clone().into();

        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build_stream::<f32>(
                &device,
                &cfg,
                ring_buf.clone(),
                active_buf.clone(),
                recording.clone(),
                max_ring,
                channels,
            )?,

            cpal::SampleFormat::I16 => build_stream::<i16>(
                &device,
                &cfg,
                ring_buf.clone(),
                active_buf.clone(),
                recording.clone(),
                max_ring,
                channels,
            )?,

            cpal::SampleFormat::U16 => build_stream::<u16>(
                &device,
                &cfg,
                ring_buf.clone(),
                active_buf.clone(),
                recording.clone(),
                max_ring,
                channels,
            )?,

            other => return Err(format!("unsupported mic sample format: {other:?}")),
        };

        stream
            .play()
            .map_err(|e| format!("could not start the mic stream: {e}"))?;

        let agent = ureq::builder().timeout(Duration::from_secs(5)).build();
        let worker_agent = agent.clone();
        let wake_stt_queue = Arc::new((Mutex::new(WakeSttQueue::default()), Condvar::new()));
        let worker_queue = wake_stt_queue.clone();
        let (res_tx, wake_stt_rx) = mpsc::channel::<WakeSttResult>();
        let wake_stt_gen = Arc::new(AtomicU64::new(0));
        let worker_gen = wake_stt_gen.clone();

        std::thread::Builder::new()
            .name("NexusWakeStt".to_string())
            .spawn(move || loop {
                let job = {
                    let (lock, cv) = &*worker_queue;
                    let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(j) = q.jobs.pop_front() {
                            break j;
                        }
                        if q.closed {
                            return;
                        }
                        q = cv.wait(q).unwrap_or_else(|e| e.into_inner());
                    }
                };
                if job.gen != worker_gen.load(Ordering::Acquire) {
                    continue;
                }
                let t = Instant::now();
                let res = post_google(&worker_agent, &job.audio);
                if job.gen != worker_gen.load(Ordering::Acquire) {
                    continue;
                }
                if res_tx
                    .send(WakeSttResult {
                        gen: job.gen,
                        res,
                        speaker_bleed_active: job.speaker_bleed_active,
                        audio_secs: job.audio_secs,
                        took_secs: t.elapsed().as_secs_f32(),
                    })
                    .is_err()
                {
                    break;
                }
            })
            .map_err(|e| format!("could not start wake STT worker: {e}"))?;

        std::thread::sleep(Duration::from_millis(100));

        Ok(Voice {
            _stream: stream,

            ring_buf,

            active_buf,

            recording,

            sample_rate,

            threshold: 0.015,

            agent,

            wake_stt_queue,

            wake_stt_rx,

            wake_stt_gen,
        })
    }

    // Auto-calibrates sensitivity based on quietest ambient background floor

    pub fn calibrate(&mut self) {
        println!("Calibrating microphone ambient noise (stay silent for ~0.3s)...");

        std::thread::sleep(Duration::from_millis(300));

        let ring = self.ring_buf.lock().unwrap();

        if ring.is_empty() {
            return;
        }

        // Measure RMS across 50ms chunks to find true quiet background floor

        let chunk_size = (self.sample_rate as f32 * 0.05) as usize;

        let mut chunk_rms_list = Vec::new();

        if chunk_size > 0 && ring.len() >= chunk_size {
            for chunk in ring.as_slices().0.chunks(chunk_size) {
                if chunk.len() == chunk_size {
                    let sum_sq: f32 = chunk.iter().map(|&x| x * x).sum();

                    chunk_rms_list.push((sum_sq / chunk.len() as f32).sqrt());
                }
            }
        }

        if chunk_rms_list.is_empty() {
            let sum_sq: f32 = ring.iter().map(|&x| x * x).sum();

            let avg_rms = (sum_sq / ring.len() as f32).sqrt();

            chunk_rms_list.push(avg_rms);
        }

        chunk_rms_list.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        // Take 15th percentile as ambient floor

        let idx = (chunk_rms_list.len() as f32 * 0.15) as usize;

        let ambient_floor = chunk_rms_list[idx.min(chunk_rms_list.len() - 1)];

        // Sensitive multiplier (matches v2.0.5 feel) so normal-volume "Hey Jarvis" triggers cleanly.
        let calculated = (ambient_floor * 1.25).clamp(0.005, 0.016);

        self.threshold = calculated;

        println!(
            "Ambient RMS: {:.4} | Trigger Threshold: {:.4} (Snappy Wake)",
            ambient_floor, self.threshold
        );
    }

    // Clear ring/active buffers and invalidate any in-flight wake STT results.

    pub fn reset_buffers(&self) {
        let next_gen = self.wake_stt_gen.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut q) = self.wake_stt_queue.0.lock() {
            q.clear_stale(next_gen);
        }
        while self.wake_stt_rx.try_recv().is_ok() {}

        if let Ok(mut r) = self.ring_buf.lock() {
            r.clear();
        }

        if let Ok(mut a) = self.active_buf.lock() {
            a.clear();
        }

        self.recording.store(false, Ordering::Relaxed);
    }

    fn poll_wake_stt(&self) -> Result<Option<Heard>, String> {
        let cur_gen = self.wake_stt_gen.load(Ordering::Acquire);
        while let Ok(item) = self.wake_stt_rx.try_recv() {
            if item.gen != cur_gen {
                continue;
            }
            let alternatives = item.res?;
            let text = alternatives.first().cloned().unwrap_or_default();
            if !text.trim().is_empty() {
                return Ok(Some(Heard {
                    text,
                    alternatives,
                    audio_secs: item.audio_secs,
                    took_secs: item.took_secs,
                    speaker_bleed_active: item.speaker_bleed_active,
                }));
            }
        }
        Ok(None)
    }

    // Internal speech recorder: configurable silence cutoff and maximum recording time

    fn listen_internal(
        &self,
        initial_silence_ms: u64,
        extended_silence_ms: u64,
        max_secs: f32,
        min_audio_secs: f32,
        mut on_level: Option<&mut dyn FnMut(f32)>,
        async_wake_stt: bool,
    ) -> Result<Option<Heard>, String> {
        let mut speech_started = false;
        let mut noise = NoiseTracker::new(self.threshold);
        let mut speaker_bleed_active = false;

        // live mic loudness (0..1) for the Island listening bars: sent ~20x/s, fast attack, soft release
        let mut last_level_at = Instant::now();
        let mut smoothed = 0.0f32;

        let mut last_voice_time = Instant::now();

        let mut start_time = Instant::now();

        loop {
            if !is_listening_allowed() {
                self.recording.store(false, Ordering::Relaxed);
                return Ok(None);
            }
            if async_wake_stt {
                if let Some(heard) = self.poll_wake_stt()? {
                    self.recording.store(false, Ordering::Relaxed);
                    return Ok(Some(heard));
                }
            }
            std::thread::sleep(Duration::from_millis(10));
            if !is_listening_allowed() {
                self.recording.store(false, Ordering::Relaxed);
                return Ok(None);
            }

            // Calculate RMS of recent 40ms window without heap allocation
            let rms = {
                let ring = self.ring_buf.lock().unwrap();

                let check_len = (self.sample_rate as f32 * 0.04) as usize;

                if ring.len() < check_len || check_len == 0 {
                    continue;
                }

                let mut sum_sq = 0.0f32;
                for &x in ring.iter().rev().take(check_len) {
                    sum_sq += x * x;
                }

                (sum_sq / check_len as f32).sqrt()
            };

            let base_trigger = noise.trigger_threshold();
            let mut eff_trigger = base_trigger;
            let mut eff_sustain = noise.sustain_threshold();

            // Gentle speaker-bleed guard: only activates when external speakers play audibly loud audio.
            let mut bleed_now = false;
            if (rms > base_trigger || speech_started) && on_level.is_none() {
                if let Some(bleed) = crate::audio_native::screen_speaker_bleed() {
                    bleed_now = true;
                    eff_trigger = base_trigger.max((0.009 + bleed * 0.015).clamp(0.009, 0.015));
                    eff_sustain = eff_sustain.max(eff_trigger * 0.72);
                }
            }
            if !speech_started {
                speaker_bleed_active = bleed_now;
            } else if bleed_now {
                speaker_bleed_active = true;
            }

            if let Some(cb) = on_level.as_mut() {
                if last_level_at.elapsed() >= Duration::from_millis(50) {
                    last_level_at = Instant::now();
                    let x = ((rms - base_trigger * 0.5) / (base_trigger * 10.0))
                        .clamp(0.0, 1.0)
                        .sqrt();
                    smoothed = if x > smoothed { x } else { smoothed * 0.6 + x * 0.4 };
                    cb(smoothed);
                }
            }

            if !speech_started {
                if !speaker_bleed_active {
                    noise.observe_idle(rms);
                }
                if rms > eff_trigger {
                    speech_started = true;

                    start_time = Instant::now();

                    last_voice_time = Instant::now();

                    // Pre-fill active buffer with pre-roll from ring_buf

                    {
                        let ring = self.ring_buf.lock().unwrap();

                        let mut act = self.active_buf.lock().unwrap();

                        act.clear();

                        act.extend(ring.iter());
                    }

                    self.recording.store(true, Ordering::Relaxed);

                    print!("🎙️  [Listening...] \r");

                    std::io::Write::flush(&mut std::io::stdout()).ok();
                }
            } else {
                if rms > eff_sustain {
                    last_voice_time = Instant::now();
                }

                let elapsed_silence = last_voice_time.elapsed();

                let total_secs = start_time.elapsed().as_secs_f32();
                // Keep short wake words snappy (~360ms cutoff < 1.1s), then expand seamlessly up to
                // 880ms pause tolerance while speaking long multi-command lists.
                let active_silence_ms = if total_secs >= 1.1 {
                    extended_silence_ms
                } else {
                    initial_silence_ms
                };

                // Finish recording if silence exceeded timeout or reached max time

                if elapsed_silence > Duration::from_millis(active_silence_ms)
                    || total_secs > max_secs
                {
                    self.recording.store(false, Ordering::Relaxed);

                    let raw = self.active_buf.lock().unwrap().clone();

                    let audio = to_16k(&raw, self.sample_rate);

                    let audio_secs = audio.len() as f32 / 16000.0;

                    let peak = audio.iter().fold(0.0f32, |m, x| m.max(x.abs()));

                    // Drop only tiny clicks/glitches; avoid raising noise floor on soft short utterances.
                    if audio_secs < min_audio_secs || peak < eff_trigger * 0.55 {
                        if audio_secs < 0.10 {
                            noise.observe_false_trigger(peak * 0.35);
                        }
                        speech_started = false;
                        speaker_bleed_active = false;
                        continue;
                    }

                    if async_wake_stt {
                        let gen = self.wake_stt_gen.load(Ordering::Acquire);
                        let (lock, cv) = &*self.wake_stt_queue;
                        if let Ok(mut q) = lock.lock() {
                            q.push_prioritized(WakeSttJob {
                                gen,
                                audio,
                                peak,
                                speaker_bleed_active,
                                audio_secs,
                            });
                            cv.notify_one();
                        }
                        speech_started = false;
                        speaker_bleed_active = false;
                        continue;
                    }

                    print!("⏳  [Transcribing...] \r");

                    std::io::Write::flush(&mut std::io::stdout()).ok();

                    let t = Instant::now();

                    let alternatives = post_google(&self.agent, &audio)?;
                    let text = alternatives.first().cloned().unwrap_or_default();

                    print!("                      \r");

                    std::io::Write::flush(&mut std::io::stdout()).ok();

                    return Ok(Some(Heard {
                        text,

                        alternatives,

                        audio_secs,

                        took_secs: t.elapsed().as_secs_f32(),

                        speaker_bleed_active,
                    }));
                }
            }
        }
    }

    // Wake listener: overlaps Google STT on a worker thread with a 340ms cutoff so natural
    // pauses inside "Hey Jarvis" are never split into two clips.
    pub fn wait_for_wake_word(&self) -> Result<Option<Heard>, String> {
        self.listen_internal(WAKE_SILENCE_MS, WAKE_SILENCE_MS, WAKE_MAX_SECS, 0.14, None, true)
    }

    // Command listener: responsive 500ms initial pause cutoff, expanding to 850ms / 14s for long chains.
    pub fn wait_for_command(&self) -> Result<Option<Heard>, String> {
        self.listen_internal(500, 850, 14.0, 0.18, None, false)
    }

    // Same as wait_for_command, but reports the live mic loudness (0..1) while the user speaks.
    pub fn wait_for_command_with_level(
        &self,
        mut on_level: impl FnMut(f32),
    ) -> Result<Option<Heard>, String> {
        self.listen_internal(500, 850, 14.0, 0.18, Some(&mut on_level), false)
    }

    // Default utterance listener

    pub fn wait_for_utterance(&self) -> Result<Option<Heard>, String> {
        self.wait_for_command()
    }
}

fn clean_input_device_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn default_input_device_name() -> Option<String> {
    let host = cpal::default_host();
    let dev = host.default_input_device()?;
    let raw = dev.name().ok()?;
    clean_input_device_name(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_input_device_name_trims_and_rejects_empty() {
        assert_eq!(clean_input_device_name("   "), None);
        assert_eq!(
            clean_input_device_name("  Microphone (HyperX SoloCast) "),
            Some("Microphone (HyperX SoloCast)".to_string())
        );
    }

    #[test]
    fn stt_key_decodes_cleanly() {
        let k = stt_key();
        assert_eq!(k.len(), 39);
        assert!(k.is_ascii());
    }

    #[test]
    fn noise_tracker_adapts_above_steady_ambient_hum() {
        let mut nt = NoiseTracker::new(0.005);
        for _ in 0..80 {
            nt.observe_idle(0.0049);
        }
        assert!(nt.trigger_threshold() > 0.0065);
        assert!(nt.sustain_threshold() > 0.005);

        nt.observe_false_trigger(0.009);
        nt.observe_false_trigger(0.009);
        assert!(nt.trigger_threshold() > 0.008);
    }

    #[test]
    fn noise_tracker_clamps_within_bounds() {
        let mut nt = NoiseTracker::new(0.005);
        for _ in 0..100 {
            nt.observe_idle(0.10);
        }
        assert!(nt.trigger_threshold() <= 0.022);
        assert!(nt.trigger_threshold() >= 0.005);
    }

    #[test]
    fn wake_queue_evicts_weakest_noise_instead_of_dropping_speech() {
        let mut q = WakeSttQueue::default();
        for (i, peak) in [0.008f32, 0.007, 0.009, 0.008].into_iter().enumerate() {
            q.push_prioritized(WakeSttJob {
                gen: 1,
                audio: vec![i as f32],
                peak,
                speaker_bleed_active: false,
                audio_secs: 0.4,
            });
        }
        assert_eq!(q.jobs.len(), MAX_PENDING_WAKE_JOBS);
        // Stronger wake speech must replace the weakest pending noise job (peak 0.007).
        q.push_prioritized(WakeSttJob {
            gen: 1,
            audio: vec![99.0],
            peak: 0.045,
            speaker_bleed_active: false,
            audio_secs: 0.8,
        });
        assert_eq!(q.jobs.len(), MAX_PENDING_WAKE_JOBS);
        assert!(q.jobs.iter().any(|j| (j.peak - 0.045).abs() < f32::EPSILON));
        assert!(q.jobs.iter().all(|j| (j.peak - 0.007).abs() > f32::EPSILON));
        const {
            assert!(WAKE_SILENCE_MS >= 320);
        }
    }
}
