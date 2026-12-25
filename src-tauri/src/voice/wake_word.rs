//! wake_word.rs — 100% Offline Local "Joren" Wake Word Detector.
//!
//! Privacy invariant: ZERO microphone audio ever leaves the device in wake-word mode.
//! Uses `rustfft` 13-coefficient MFCC extraction with Cepstral Mean & Variance Normalization
//! (CMVN) and Sakoe-Chiba banded Dynamic Time Warping (DTW) against 3 locally enrolled voice
//! templates stored in SQLite (`wakeWordTemplates`).

use super::audio::{AudioBuffer, CANONICAL_STT_SAMPLE_RATE};
use super::dsp::vad::{AdaptiveRoomVad, AdaptiveRoomVadConfig};
use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::SampleFormat;
use rustfft::{num_complex::Complex, FftPlanner};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const WAKE_ENROLLMENT_SETTING_KEY: &str = "wakeWordTemplates";
pub const MAX_ENROLLMENT_TEMPLATES: usize = 3;
pub const MFCC_FRAME_LEN: usize = 400; // 25ms @ 16kHz
pub const MFCC_HOP_LEN: usize = 160; // 10ms @ 16kHz
pub const MFCC_FFT_SIZE: usize = 512;
pub const MFCC_NUM_MELS: usize = 26;
pub const MFCC_NUM_COEFFS: usize = 13;
pub const DEFAULT_DTW_THRESHOLD: f32 = 3.25;
pub const WAKE_COOLDOWN_MS: u64 = 1500;
const NOT_ENROLLED_MSG: &str =
    "Enroll your voice saying 'Joren' (3 samples) to enable offline wake word";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WakeWordStatus {
    pub enabled: bool,
    pub listening: bool,
    pub keyword: String,
    pub last_triggered_ms: Option<u64>,
    pub last_transcript: Option<String>,
    pub error: Option<String>,
    pub enrolled: bool,
    pub enrollment_count: usize,
    pub enrollment_required: usize,
    pub mode: String,
}

/// Locally persisted enrolled MFCC templates for the "Joren" wake word.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WakeEnrollment {
    pub templates: Vec<Vec<Vec<f32>>>,
}

impl WakeEnrollment {
    pub fn load_from_settings(settings: &HashMap<String, String>) -> Self {
        settings
            .get(WAKE_ENROLLMENT_SETTING_KEY)
            .and_then(|raw| serde_json::from_str::<Vec<Vec<Vec<f32>>>>(raw).ok())
            .map(|templates| Self { templates })
            .unwrap_or_default()
    }

    pub fn save_to_conn(&self, conn: &rusqlite::Connection) -> Result<(), String> {
        let json = serde_json::to_string(&self.templates)
            .map_err(|e| format!("Failed to serialize wake word templates: {}", e))?;
        crate::db::save_setting(conn, WAKE_ENROLLMENT_SETTING_KEY, &json)
            .map_err(|e| format!("Failed to save wake word templates: {}", e))
    }

    pub fn is_enrolled(&self) -> bool {
        self.templates.len() >= MAX_ENROLLMENT_TEMPLATES
    }

    pub fn push_template(&mut self, template: Vec<Vec<f32>>) {
        if self.templates.len() >= MAX_ENROLLMENT_TEMPLATES {
            self.templates.remove(0);
        }
        self.templates.push(template);
    }

    pub fn best_distance(&self, candidate: &[Vec<f32>]) -> f32 {
        self.templates
            .iter()
            .map(|tpl| dtw_distance(tpl, candidate))
            .fold(f32::INFINITY, f32::min)
    }
}

pub struct WakeWordService {
    enabled: AtomicBool,
    listening: AtomicBool,
    enrollment: Mutex<WakeEnrollment>,
    last_triggered_ms: Mutex<Option<u64>>,
    last_transcript: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
}

impl Default for WakeWordService {
    fn default() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            listening: AtomicBool::new(false),
            enrollment: Mutex::new(WakeEnrollment::default()),
            last_triggered_ms: Mutex::new(None),
            last_transcript: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }
}

pub static WAKE_PAUSED_BY_VOICE: AtomicBool = AtomicBool::new(false);

lazy_static::lazy_static! {
    pub static ref GLOBAL_WAKE_WORD_SVC: Arc<WakeWordService> = Arc::new(WakeWordService::default());
}

/// Matches direct "Joren" invocation (and phonetic variants like Jorin/Joran/Joreen),
/// accepting "joren", "hey joren", "ok joren", and "hi joren" at the start of an utterance.
/// Rejects possessive forms ("joren's") and unrelated mid-sentence mentions ("ask joren", "tell joren").
/// Used by Live S2S transcript checking; ambient wake detection runs 100% offline via MFCC + DTW.
pub fn matches_joren_wake_word(transcript: &str) -> Option<String> {
    let original_words: Vec<&str> = transcript.trim().split_whitespace().collect();
    if original_words.is_empty() {
        return None;
    }

    let normalize = |w: &str| {
        w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
            .to_lowercase()
    };

    let is_joren_token = |w: &str| {
        let norm = normalize(w);
        if norm.ends_with("'s") || norm.ends_with('\u{2019}') {
            return false;
        }
        matches!(norm.as_str(), "joren" | "jorin" | "joran" | "joreen")
    };

    let extract_rest = |start_idx: usize| -> String {
        if original_words.len() > start_idx {
            original_words[start_idx..]
                .join(" ")
                .trim_start_matches(|c: char| c == ',' || c == ':' || c == '-')
                .trim()
                .to_string()
        } else {
            String::new()
        }
    };

    let first = normalize(original_words[0]);
    if is_joren_token(original_words[0]) {
        return Some(extract_rest(1));
    }

    if original_words.len() >= 2
        && matches!(first.as_str(), "hey" | "ok" | "okay" | "hi")
        && is_joren_token(original_words[1])
    {
        return Some(extract_rest(2));
    }

    None
}

fn hz_to_mel(hz: f32) -> f32 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f32) -> f32 {
    700.0 * (10.0f32.powf(mel / 2595.0) - 1.0)
}

/// Extracts 13-coefficient MFCC feature vectors with Cepstral Mean & Variance Normalization (CMVN).
pub fn extract_mfcc(samples: &[f32], sample_rate: u32) -> Vec<Vec<f32>> {
    if samples.len() < MFCC_FRAME_LEN || sample_rate == 0 {
        return Vec::new();
    }

    // Canonicalize to 16kHz mono
    let canonical = if sample_rate != CANONICAL_STT_SAMPLE_RATE {
        AudioBuffer::new(sample_rate, 1, samples.to_vec())
            .resample_linear(CANONICAL_STT_SAMPLE_RATE)
            .samples
    } else {
        samples.to_vec()
    };

    if canonical.len() < MFCC_FRAME_LEN {
        return Vec::new();
    }

    // Pre-emphasis filter: y[n] = x[n] - 0.97 * x[n - 1]
    let mut pre = Vec::with_capacity(canonical.len());
    pre.push(canonical[0]);
    for i in 1..canonical.len() {
        pre.push(canonical[i] - 0.97 * canonical[i - 1]);
    }

    // Precompute Hamming window
    let hamming: Vec<f32> = (0..MFCC_FRAME_LEN)
        .map(|i| 0.54 - 0.46 * (2.0 * PI * i as f32 / (MFCC_FRAME_LEN - 1) as f32).cos())
        .collect();

    // Build 26 triangular Mel filterbanks spanning 80 Hz .. 7600 Hz
    let num_bins = MFCC_FFT_SIZE / 2 + 1;
    let mel_lo = hz_to_mel(80.0);
    let mel_hi = hz_to_mel(7600.0);
    let mel_points: Vec<f32> = (0..(MFCC_NUM_MELS + 2))
        .map(|i| mel_lo + (mel_hi - mel_lo) * (i as f32) / ((MFCC_NUM_MELS + 1) as f32))
        .collect();
    let bin_points: Vec<usize> = mel_points
        .iter()
        .map(|&m| {
            let hz = mel_to_hz(m);
            (((MFCC_FFT_SIZE + 1) as f32 * hz) / CANONICAL_STT_SAMPLE_RATE as f32)
                .floor()
                .clamp(0.0, (num_bins - 1) as f32) as usize
        })
        .collect();

    let mut filters = vec![vec![0.0f32; num_bins]; MFCC_NUM_MELS];
    for m in 0..MFCC_NUM_MELS {
        let left = bin_points[m];
        let center = bin_points[m + 1];
        let right = bin_points[m + 2];
        if center > left {
            for k in left..center {
                filters[m][k] = (k - left) as f32 / (center - left) as f32;
            }
        }
        if right > center {
            for k in center..right {
                filters[m][k] = (right - k) as f32 / (right - center) as f32;
            }
        }
    }

    // Precompute DCT-II matrix for 13 MFCC coefficients
    let mut dct = vec![vec![0.0f32; MFCC_NUM_MELS]; MFCC_NUM_COEFFS];
    for c in 0..MFCC_NUM_COEFFS {
        for m in 0..MFCC_NUM_MELS {
            dct[c][m] = (PI * c as f32 * (m as f32 + 0.5) / MFCC_NUM_MELS as f32).cos();
        }
    }

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(MFCC_FFT_SIZE);
    let mut fft_buf = vec![Complex::new(0.0f32, 0.0f32); MFCC_FFT_SIZE];
    let mut power = vec![0.0f32; num_bins];
    let mut log_mels = vec![0.0f32; MFCC_NUM_MELS];

    let mut frames = Vec::new();
    let mut start = 0usize;
    while start + MFCC_FRAME_LEN <= pre.len() {
        for i in 0..MFCC_FFT_SIZE {
            fft_buf[i] = if i < MFCC_FRAME_LEN {
                Complex::new(pre[start + i] * hamming[i], 0.0)
            } else {
                Complex::new(0.0, 0.0)
            };
        }
        fft.process(&mut fft_buf);

        for k in 0..num_bins {
            let re = fft_buf[k].re;
            let im = fft_buf[k].im;
            power[k] = (re * re + im * im) / (MFCC_FFT_SIZE as f32);
        }

        for m in 0..MFCC_NUM_MELS {
            let mut e = 0.0f32;
            for k in 0..num_bins {
                e += power[k] * filters[m][k];
            }
            log_mels[m] = e.max(1e-10).ln();
        }

        let mut coeffs = vec![0.0f32; MFCC_NUM_COEFFS];
        for c in 0..MFCC_NUM_COEFFS {
            let mut sum = 0.0f32;
            for m in 0..MFCC_NUM_MELS {
                sum += log_mels[m] * dct[c][m];
            }
            coeffs[c] = sum;
        }
        frames.push(coeffs);
        start += MFCC_HOP_LEN;
    }

    // Per-utterance Cepstral Mean & Variance Normalization (CMVN)
    if frames.len() >= 2 {
        let n = frames.len() as f32;
        let mut mean = [0.0f32; MFCC_NUM_COEFFS];
        for f in &frames {
            for c in 0..MFCC_NUM_COEFFS {
                mean[c] += f[c];
            }
        }
        for c in 0..MFCC_NUM_COEFFS {
            mean[c] /= n;
        }

        let mut var = [0.0f32; MFCC_NUM_COEFFS];
        for f in &frames {
            for c in 0..MFCC_NUM_COEFFS {
                let d = f[c] - mean[c];
                var[c] += d * d;
            }
        }
        let mut std_inv = [1.0f32; MFCC_NUM_COEFFS];
        for c in 0..MFCC_NUM_COEFFS {
            let std = (var[c] / n).sqrt();
            std_inv[c] = if std > 1e-5 { 1.0 / std } else { 0.0 };
        }

        for f in &mut frames {
            for c in 0..MFCC_NUM_COEFFS {
                f[c] = (f[c] - mean[c]) * std_inv[c];
            }
        }
    }

    frames
}

/// Computes normalized Sakoe-Chiba banded Dynamic Time Warping (DTW) distance
/// between two MFCC frame sequences.
pub fn dtw_distance(seq_a: &[Vec<f32>], seq_b: &[Vec<f32>]) -> f32 {
    let n = seq_a.len();
    let m = seq_b.len();
    if n == 0 || m == 0 {
        return f32::INFINITY;
    }

    let len_ratio = (n.max(m) as f32) / (n.min(m) as f32);
    if len_ratio > 2.2 {
        return f32::INFINITY;
    }

    let diff = n.abs_diff(m);
    let band = (((n.max(m) as f32) * 0.25).ceil() as usize + 2).max(diff + 1);

    let mut prev = vec![f32::INFINITY; m + 1];
    let mut curr = vec![f32::INFINITY; m + 1];
    prev[0] = 0.0;

    for i in 1..=n {
        curr.fill(f32::INFINITY);
        let j_start = i.saturating_sub(band).max(1);
        let j_end = (i + band).min(m);

        for j in j_start..=j_end {
            let a = &seq_a[i - 1];
            let b = &seq_b[j - 1];
            let dims = a.len().min(b.len());
            let mut sq = 0.0f32;
            for d in 0..dims {
                let delta = a[d] - b[d];
                sq += delta * delta;
            }
            let cost = sq.sqrt();
            let min_prev = prev[j].min(curr[j - 1]).min(prev[j - 1]);
            curr[j] = cost + min_prev;
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    let total = prev[m];
    if !total.is_finite() {
        f32::INFINITY
    } else {
        total / ((n + m) as f32 * 0.5)
    }
}

fn play_wake_chime() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn Beep(dwFreq: u32, dwDuration: u32) -> i32;
        }
        std::thread::spawn(|| unsafe {
            Beep(784, 70);
            Beep(1175, 95);
        });
    }
}

fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

fn trim_with_vad(samples: &[f32], sample_rate: u32) -> Vec<f32> {
    let frame_len = ((sample_rate as usize) / 50).max(160); // 20ms
    let mut vad = AdaptiveRoomVad::new(AdaptiveRoomVadConfig {
        onset_confirm_frames: 1,
        hangover_frames: 6,
        ..Default::default()
    });

    let mut first_speech: Option<usize> = None;
    let mut last_speech: Option<usize> = None;

    for (idx, chunk) in samples.chunks(frame_len).enumerate() {
        let d = vad.process_frame(chunk, sample_rate);
        if d.is_speech || d.rms >= d.threshold {
            if first_speech.is_none() {
                first_speech = Some(idx * frame_len);
            }
            last_speech = Some(((idx + 1) * frame_len).min(samples.len()));
        }
    }

    match (first_speech, last_speech) {
        (Some(s), Some(e)) if e > s => {
            let pad = frame_len.saturating_mul(2);
            let start = s.saturating_sub(pad);
            let end = (e + pad).min(samples.len());
            samples[start..end].to_vec()
        }
        _ => Vec::new(),
    }
}

fn capture_enrollment_clip(duration_ms: u64) -> Result<(Vec<f32>, u32), String> {
    let clamped_ms = duration_ms.clamp(800, 2500);
    let host = rodio::cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "No default microphone found".to_string())?;
    let config = device
        .default_input_config()
        .map_err(|e| format!("Failed to read microphone config: {}", e))?;

    let sr = config.sample_rate();
    let channels = (config.channels() as usize).max(1);
    let max_samples = ((sr as u64 * clamped_ms) / 1000) as usize + sr as usize / 10;
    let collected = Arc::new(Mutex::new(Vec::<f32>::with_capacity(max_buf_cap(max_samples))));
    let cb_buf = Arc::clone(&collected);
    let err_slot = Arc::new(Mutex::new(Option::<String>::None));
    let err_cb = Arc::clone(&err_slot);

    let err_fn = move |err| {
        if let Ok(mut g) = err_cb.lock() {
            *g = Some(format!("Mic stream err: {}", err));
        }
    };

    let stream = match config.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &config.into(),
            move |data: &[f32], _| {
                if let Ok(mut buf) = cb_buf.try_lock() {
                    for frame in data.chunks(channels) {
                        if buf.len() >= max_samples {
                            break;
                        }
                        let mono = frame.iter().sum::<f32>() / channels as f32;
                        buf.push(mono.clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            &config.into(),
            move |data: &[i16], _| {
                if let Ok(mut buf) = cb_buf.try_lock() {
                    for frame in data.chunks(channels) {
                        if buf.len() >= max_samples {
                            break;
                        }
                        let mono = frame
                            .iter()
                            .map(|&s| (s as f32 / 32768.0).clamp(-1.0, 1.0))
                            .sum::<f32>()
                            / channels as f32;
                        buf.push(mono.clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            &config.into(),
            move |data: &[u16], _| {
                if let Ok(mut buf) = cb_buf.try_lock() {
                    for frame in data.chunks(channels) {
                        if buf.len() >= max_samples {
                            break;
                        }
                        let mono = frame
                            .iter()
                            .map(|&s| ((s as f32 - 32768.0) / 32768.0).clamp(-1.0, 1.0))
                            .sum::<f32>()
                            / channels as f32;
                        buf.push(mono.clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            &config.into(),
            move |data: &[i32], _| {
                if let Ok(mut buf) = cb_buf.try_lock() {
                    for frame in data.chunks(channels) {
                        if buf.len() >= max_samples {
                            break;
                        }
                        let mono = frame
                            .iter()
                            .map(|&s| (s as f32 / 2_147_483_648.0).clamp(-1.0, 1.0))
                            .sum::<f32>()
                            / channels as f32;
                        buf.push(mono.clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        other => return Err(format!("Unsupported microphone format: {:?}", other)),
    }
    .map_err(|e| format!("Failed to open microphone stream: {}", e))?;

    stream
        .play()
        .map_err(|e| format!("Failed to start microphone stream: {}", e))?;
    std::thread::sleep(Duration::from_millis(clamped_ms));
    drop(stream);

    if let Some(err) = err_slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
        return Err(err);
    }

    let samples = collected.lock().unwrap_or_else(|e| e.into_inner()).clone();
    Ok((samples, sr))
}

fn max_buf_cap(max_samples: usize) -> usize {
    max_samples.min(192_000)
}

impl WakeWordService {
    pub fn get_status(&self) -> WakeWordStatus {
        let enrollment_count = self
            .enrollment
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .templates
            .len();
        WakeWordStatus {
            enabled: self.enabled.load(Ordering::SeqCst),
            listening: self.listening.load(Ordering::SeqCst),
            keyword: "Joren".to_string(),
            last_triggered_ms: *self
                .last_triggered_ms
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
            last_transcript: self
                .last_transcript
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            error: self
                .last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            enrolled: enrollment_count >= MAX_ENROLLMENT_TEMPLATES,
            enrollment_count,
            enrollment_required: MAX_ENROLLMENT_TEMPLATES,
            mode: "offline_mfcc_dtw".to_string(),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        WAKE_PAUSED_BY_VOICE.store(paused, Ordering::SeqCst);
        if paused {
            self.listening.store(false, Ordering::SeqCst);
        }
    }

    pub fn is_paused(&self) -> bool {
        WAKE_PAUSED_BY_VOICE.load(Ordering::SeqCst)
    }

    pub fn set_enabled(&self, enabled: bool) -> WakeWordStatus {
        self.enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            self.listening.store(false, Ordering::SeqCst);
        } else {
            let enrolled = self
                .enrollment
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_enrolled();
            if !enrolled {
                self.listening.store(false, Ordering::SeqCst);
                *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(NOT_ENROLLED_MSG.to_string());
            }
        }
        self.get_status()
    }

    pub fn set_templates(&self, templates: Vec<Vec<Vec<f32>>>) {
        let mut g = self.enrollment.lock().unwrap_or_else(|e| e.into_inner());
        g.templates = templates;
    }

    pub fn clear_enrollment(&self, app: Option<&AppHandle>) -> WakeWordStatus {
        {
            let mut g = self.enrollment.lock().unwrap_or_else(|e| e.into_inner());
            g.templates.clear();
        }
        self.listening.store(false, Ordering::SeqCst);
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(NOT_ENROLLED_MSG.to_string());

        if let Some(app_handle) = app {
            if let Some(db_state) = app_handle.try_state::<crate::db::DbState>() {
                if let Ok(conn) = db_state.conn.lock() {
                    let _ = crate::db::save_setting(&conn, WAKE_ENROLLMENT_SETTING_KEY, "[]");
                }
            }
        }
        self.get_status()
    }

    /// Captures one spoken sample of "Joren" from the local microphone, trims with
    /// `AdaptiveRoomVad`, validates energy & length, extracts MFCCs, and persists to SQLite.
    pub fn enroll_sample(
        &self,
        duration_ms: u64,
        app: Option<&AppHandle>,
    ) -> Result<WakeWordStatus, String> {
        let (raw, sr) = capture_enrollment_clip(duration_ms)?;
        let trimmed = trim_with_vad(&raw, sr);
        let target = if trimmed.len() >= (sr as usize / 6) {
            trimmed
        } else {
            raw
        };

        let rms = compute_rms(&target);
        if rms < 0.01 {
            return Err("No clear voice detected. Please speak 'Joren' clearly near the microphone."
                .to_string());
        }

        let dur_sec = target.len() as f32 / sr.max(1) as f32;
        if !(0.18..=2.6).contains(&dur_sec) {
            return Err(format!(
                "Enrollment sample duration ({:.2}s) is out of range (say 'Joren' once).",
                dur_sec
            ));
        }

        let mfcc = extract_mfcc(&target, sr);
        if mfcc.len() < 10 {
            return Err("Enrollment sample was too short to extract MFCC features.".to_string());
        }

        let snapshot = {
            let mut g = self.enrollment.lock().unwrap_or_else(|e| e.into_inner());
            g.push_template(mfcc);
            g.clone()
        };

        if let Some(app_handle) = app {
            if let Some(db_state) = app_handle.try_state::<crate::db::DbState>() {
                let conn = db_state
                    .conn
                    .lock()
                    .map_err(|_| "Failed to lock SQLite connection".to_string())?;
                snapshot.save_to_conn(&conn)?;
                if snapshot.is_enrolled() {
                    crate::db::save_setting(&conn, "wakeWordEnabled", "true")
                        .map_err(|e| format!("Failed to persist wakeWordEnabled: {}", e))?;
                }
            }
        }

        if snapshot.is_enrolled() {
            *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
            GLOBAL_WAKE_WORD_SVC.set_enabled(true);
        }
        Ok(self.get_status())
    }
}

/// Spawns the 100% offline background wake word monitor loop anchored to the Tokio runtime.
pub fn start_wake_word_watcher(app: AppHandle, rt_handle: tokio::runtime::Handle) {
    // Sync initial preference & enrolled templates from SQLite settings
    if let Some(db_state) = app.try_state::<crate::db::DbState>() {
        if let Ok(conn) = db_state.conn.lock() {
            if let Ok(settings) = crate::db::get_all_settings(&conn) {
                let loaded = WakeEnrollment::load_from_settings(&settings);
                GLOBAL_WAKE_WORD_SVC.set_templates(loaded.templates);
                let enabled = settings
                    .get("wakeWordEnabled")
                    .map(|v| v == "true")
                    .unwrap_or(false);
                GLOBAL_WAKE_WORD_SVC.set_enabled(enabled);
            }
        }
    }

    rt_handle.spawn(async move {
        loop {
            if !GLOBAL_WAKE_WORD_SVC.enabled.load(Ordering::SeqCst)
                || WAKE_PAUSED_BY_VOICE.load(Ordering::SeqCst)
            {
                GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(600)).await;
                continue;
            }

            let is_enrolled = GLOBAL_WAKE_WORD_SVC
                .enrollment
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_enrolled();
            if !is_enrolled {
                GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
                *GLOBAL_WAKE_WORD_SVC
                    .last_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(NOT_ENROLLED_MSG.to_string());
                tokio::time::sleep(Duration::from_millis(1000)).await;
                continue;
            }

            // Do not compete with active push-to-talk or live S2S voice session
            if let Some(vc) = app.try_state::<Arc<super::session::VoiceController>>() {
                let st = vc.status_summary().await;
                let st_lower = st.state.to_lowercase();
                if st_lower.contains("listen")
                    || st_lower.contains("captur")
                    || st_lower.contains("record")
                {
                    GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    continue;
                }
            }
            if let Some(rt_engine) = app.try_state::<Arc<super::realtime::RealtimeVoiceEngine>>() {
                if rt_engine.active_session().read().await.is_some() {
                    GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    continue;
                }
            }

            let app_clone = app.clone();
            let _ = tokio::task::spawn_blocking(move || run_offline_wake_loop(&app_clone)).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });
}

fn run_offline_wake_loop(app: &AppHandle) {
    let host = rodio::cpal::default_host();
    let device = match host.default_input_device() {
        Some(d) => d,
        None => {
            GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
            *GLOBAL_WAKE_WORD_SVC
                .last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner()) =
                Some("No default microphone found".to_string());
            return;
        }
    };

    let config = match device.default_input_config() {
        Ok(c) => c,
        Err(e) => {
            GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
            *GLOBAL_WAKE_WORD_SVC
                .last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
            return;
        }
    };

    let sr = config.sample_rate();
    let channels = (config.channels() as usize).max(1);
    let max_samples = (sr as usize).saturating_mul(2);
    let ring = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(max_samples + 512)));
    let ring_cb = Arc::clone(&ring);

    let err_fn = |err| {
        if let Ok(mut guard) = GLOBAL_WAKE_WORD_SVC.last_error.lock() {
            *guard = Some(format!("Mic stream err: {}", err));
        }
    };

    let stream = match config.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &config.into(),
            move |data: &[f32], _| {
                if let Ok(mut buf) = ring_cb.try_lock() {
                    for frame in data.chunks(channels) {
                        let mono = frame.iter().sum::<f32>() / channels as f32;
                        if buf.len() >= max_samples {
                            buf.pop_front();
                        }
                        buf.push_back(mono.clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            &config.into(),
            move |data: &[i16], _| {
                if let Ok(mut buf) = ring_cb.try_lock() {
                    for frame in data.chunks(channels) {
                        let mono = frame
                            .iter()
                            .map(|&s| (s as f32 / 32768.0).clamp(-1.0, 1.0))
                            .sum::<f32>()
                            / channels as f32;
                        if buf.len() >= max_samples {
                            buf.pop_front();
                        }
                        buf.push_back(mono.clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            &config.into(),
            move |data: &[u16], _| {
                if let Ok(mut buf) = ring_cb.try_lock() {
                    for frame in data.chunks(channels) {
                        let mono = frame
                            .iter()
                            .map(|&s| ((s as f32 - 32768.0) / 32768.0).clamp(-1.0, 1.0))
                            .sum::<f32>()
                            / channels as f32;
                        if buf.len() >= max_samples {
                            buf.pop_front();
                        }
                        buf.push_back(mono.clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            &config.into(),
            move |data: &[i32], _| {
                if let Ok(mut buf) = ring_cb.try_lock() {
                    for frame in data.chunks(channels) {
                        let mono = frame
                            .iter()
                            .map(|&s| (s as f32 / 2_147_483_648.0).clamp(-1.0, 1.0))
                            .sum::<f32>()
                            / channels as f32;
                        if buf.len() >= max_samples {
                            buf.pop_front();
                        }
                        buf.push_back(mono.clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        other => {
            GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
            *GLOBAL_WAKE_WORD_SVC
                .last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner()) =
                Some(format!("Unsupported wake word mic format: {:?}", other));
            return;
        }
    };

    let stream = match stream {
        Ok(s) => s,
        Err(e) => {
            GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
            *GLOBAL_WAKE_WORD_SVC
                .last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
            return;
        }
    };

    if let Err(e) = stream.play() {
        GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
        *GLOBAL_WAKE_WORD_SVC
            .last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
        return;
    }

    GLOBAL_WAKE_WORD_SVC.listening.store(true, Ordering::SeqCst);
    *GLOBAL_WAKE_WORD_SVC
        .last_error
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;

    let frame_len = ((sr as usize) / 50).max(160); // 20ms
    let min_utterance = ((sr as usize) * 25) / 100; // 0.25s
    let max_utterance = ((sr as usize) * 140) / 100; // 1.4s
    let mut vad = AdaptiveRoomVad::default();
    let mut utterance: Vec<f32> = Vec::with_capacity(max_utterance + frame_len);
    let mut last_trigger_at = Instant::now() - Duration::from_secs(10);

    while GLOBAL_WAKE_WORD_SVC.enabled.load(Ordering::SeqCst)
        && !WAKE_PAUSED_BY_VOICE.load(Ordering::SeqCst)
    {
        std::thread::sleep(Duration::from_millis(20));

        // Drain complete 20ms frames locally
        loop {
            let frame_opt: Option<Vec<f32>> = {
                let mut buf = ring.lock().unwrap_or_else(|e| e.into_inner());
                if buf.len() >= frame_len {
                    Some(buf.drain(0..frame_len).collect())
                } else {
                    None
                }
            };
            let Some(frame) = frame_opt else {
                break;
            };

            let d = vad.process_frame(&frame, sr);
            if d.is_speech {
                if utterance.len() <= max_utterance {
                    utterance.extend_from_slice(&frame);
                }
            }

            if d.speech_ended {
                let clip_len = utterance.len();
                if clip_len >= min_utterance
                    && clip_len <= max_utterance
                    && last_trigger_at.elapsed() >= Duration::from_millis(WAKE_COOLDOWN_MS)
                {
                    let candidate = extract_mfcc(&utterance, sr);
                    if candidate.len() >= 10 {
                        let dist = {
                            let guard = GLOBAL_WAKE_WORD_SVC
                                .enrollment
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            if !guard.is_enrolled() {
                                GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
                                *GLOBAL_WAKE_WORD_SVC
                                    .last_error
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner()) =
                                    Some(NOT_ENROLLED_MSG.to_string());
                                return;
                            }
                            guard.best_distance(&candidate)
                        };

                        if dist <= DEFAULT_DTW_THRESHOLD {
                            last_trigger_at = Instant::now();
                            let now_ms = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis() as u64;
                            *GLOBAL_WAKE_WORD_SVC
                                .last_triggered_ms
                                .lock()
                                .unwrap_or_else(|e| e.into_inner()) = Some(now_ms);
                            *GLOBAL_WAKE_WORD_SVC
                                .last_transcript
                                .lock()
                                .unwrap_or_else(|e| e.into_inner()) = Some("Joren".to_string());
                            play_wake_chime();
                            let _ = app.emit(
                                "joren-wake-word",
                                serde_json::json!({
                                    "wakeWord": "Joren",
                                    "transcript": "Joren",
                                    "trailingCommand": "",
                                    "distance": dist,
                                    "mode": "offline_mfcc_dtw",
                                    "timestamp": now_ms
                                }),
                            );
                        }
                    }
                }
                utterance.clear();
            } else if !d.is_speech && utterance.len() > max_utterance {
                utterance.clear();
            }
        }
    }

    GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_tone(freq_hz: f32, dur_sec: f32, sr: u32) -> Vec<f32> {
        let len = (dur_sec * sr as f32) as usize;
        (0..len)
            .map(|i| {
                let t = i as f32 / sr as f32;
                0.4 * (2.0 * PI * freq_hz * t).sin()
                    + 0.2 * (2.0 * PI * (freq_hz * 2.1) * t).sin()
            })
            .collect()
    }

    fn synth_sweep(f0: f32, f1: f32, dur_sec: f32, sr: u32) -> Vec<f32> {
        let len = (dur_sec * sr as f32) as usize;
        let mut phase = 0.0f32;
        (0..len)
            .map(|i| {
                let frac = i as f32 / len as f32;
                let freq = f0 + (f1 - f0) * frac;
                phase += 2.0 * PI * freq / sr as f32;
                0.45 * phase.sin() + 0.18 * (phase * 2.5).sin()
            })
            .collect()
    }

    #[test]
    fn test_joren_wake_word_matching_only() {
        assert_eq!(matches_joren_wake_word("Joren"), Some("".to_string()));
        assert_eq!(
            matches_joren_wake_word("Joren, open youtube"),
            Some("open youtube".to_string())
        );
        assert_eq!(
            matches_joren_wake_word("Hey Joren open youtube"),
            Some("open youtube".to_string())
        );
        assert_eq!(
            matches_joren_wake_word("Ok Joren, pause"),
            Some("pause".to_string())
        );
        assert_eq!(matches_joren_wake_word("Hi Joren"), Some("".to_string()));
        assert_eq!(
            matches_joren_wake_word("jorin check weather"),
            Some("check weather".to_string())
        );
        assert_eq!(matches_joren_wake_word("Joren's laptop is slow"), None);
        assert_eq!(matches_joren_wake_word("ask joren about it"), None);
        assert_eq!(matches_joren_wake_word("tell joren to come"), None);
        assert_eq!(matches_joren_wake_word("Hey siri open chrome"), None);
        assert_eq!(matches_joren_wake_word("random background speech"), None);
    }

    #[test]
    fn test_mfcc_shape_and_cmvn() {
        let sig = synth_sweep(220.0, 680.0, 0.5, 16_000);
        let mfcc = extract_mfcc(&sig, 16_000);
        assert!(mfcc.len() >= 40);
        assert!(mfcc.iter().all(|f| f.len() == MFCC_NUM_COEFFS));

        // Verify CMVN mean ~ 0 across frames for non-constant coefficient
        let mean_c1: f32 = mfcc.iter().map(|f| f[1]).sum::<f32>() / mfcc.len() as f32;
        assert!(mean_c1.abs() < 1e-4, "CMVN mean should be ~0, got {}", mean_c1);
    }

    #[test]
    fn test_dtw_self_match_and_mismatch_separation() {
        let sr = 16_000u32;
        let a = synth_sweep(250.0, 900.0, 0.55, sr);
        let a_warped = synth_sweep(250.0, 900.0, 0.65, sr);
        let b_other = synth_sweep(1800.0, 420.0, 0.55, sr);
        let noise: Vec<f32> = (0..8800u32)
            .map(|i| {
                // Deterministic pseudo-random noise in [-0.3, 0.3]
                let x = ((i.wrapping_mul(1103515245).wrapping_add(12345)) >> 16) & 0x7FFF;
                (x as f32 / 16384.0 - 1.0) * 0.3
            })
            .collect();
        let _ = synth_tone(440.0, 0.5, sr);

        let ma = extract_mfcc(&a, sr);
        let ma_warped = extract_mfcc(&a_warped, sr);
        let mb = extract_mfcc(&b_other, sr);
        let mn = extract_mfcc(&noise, sr);

        let self_d = dtw_distance(&ma, &ma);
        let warped_d = dtw_distance(&ma, &ma_warped);
        let other_d = dtw_distance(&ma, &mb);
        let noise_d = dtw_distance(&ma, &mn);

        assert!(self_d < 1e-4, "Self DTW should be ~0, got {}", self_d);
        assert!(
            warped_d < other_d && warped_d < noise_d,
            "Expected warped ({}) < other ({}) and noise ({})",
            warped_d,
            other_d,
            noise_d
        );
    }

    #[test]
    fn test_wake_enrollment_roundtrip() {
        let mut enr = WakeEnrollment::default();
        assert!(!enr.is_enrolled());
        let tpl = vec![vec![0.1f32; MFCC_NUM_COEFFS]; 12];
        enr.push_template(tpl.clone());
        enr.push_template(tpl.clone());
        enr.push_template(tpl.clone());
        assert!(enr.is_enrolled());

        let json = serde_json::to_string(&enr.templates).unwrap();
        let mut settings = HashMap::new();
        settings.insert(WAKE_ENROLLMENT_SETTING_KEY.to_string(), json);
        let loaded = WakeEnrollment::load_from_settings(&settings);
        assert_eq!(loaded.templates.len(), MAX_ENROLLMENT_TEMPLATES);
        assert!(loaded.is_enrolled());
    }
}
