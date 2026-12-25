//! vad.rs — Voice Activity Detection (VAD) using acoustic energy and zero-crossing analysis.
//!
//! Enforces:
//! - Continuous stream invariant: VAD drives local speech detection, visualizer states, and
//!   barge-in thresholding. It does NOT drop silence frames from continuous realtime transport.
//! - Provides both legacy `EnergyVad` and adaptive `AdaptiveRoomVad` (rolling 3s 5th-percentile
//!   noise floor, onset peak capping, and steady-noise escape) plus multilingual `is_stop_phrase`.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Configuration parameters for Voice Activity Detection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VadConfig {
    /// Energy threshold below which audio is classified as silence [0.0, 1.0]
    pub energy_threshold: f32,
    /// Minimum zero-crossing rate for unvoiced speech / fricatives
    pub zcr_threshold: f32,
    /// Number of consecutive silent frames before transitioning to unvoiced
    pub hangover_frames: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            energy_threshold: 0.02,
            zcr_threshold: 0.05,
            hangover_frames: 5,
        }
    }
}

/// Abstract contract for Voice Activity Detectors.
pub trait VoiceActivityDetector: Send + Sync {
    /// Computes speech probability in [0.0, 1.0] for the given PCM buffer.
    fn detect_speech(&mut self, samples: &[f32], sample_rate: u32) -> f32;

    /// Evaluates whether the buffer contains human speech exceeding the threshold.
    fn is_speech(&mut self, samples: &[f32], sample_rate: u32) -> bool;

    /// Resets internal hangover and energy filters.
    fn reset(&mut self);
}

/// Lightweight energy and zero-crossing rate VAD.
pub struct EnergyVad {
    config: VadConfig,
    consecutive_silent_frames: u32,
    is_in_speech: bool,
}

impl EnergyVad {
    pub fn new(config: VadConfig) -> Self {
        Self {
            config,
            consecutive_silent_frames: 0,
            is_in_speech: false,
        }
    }

    /// Computes Root Mean Square (RMS) energy.
    fn calculate_rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    /// Computes Zero-Crossing Rate (ZCR).
    fn calculate_zcr(samples: &[f32]) -> f32 {
        if samples.len() < 2 {
            return 0.0;
        }
        let mut crossings = 0;
        for i in 1..samples.len() {
            if (samples[i] >= 0.0 && samples[i - 1] < 0.0)
                || (samples[i] < 0.0 && samples[i - 1] >= 0.0)
            {
                crossings += 1;
            }
        }
        crossings as f32 / (samples.len() - 1) as f32
    }
}

impl Default for EnergyVad {
    fn default() -> Self {
        Self::new(VadConfig::default())
    }
}

impl VoiceActivityDetector for EnergyVad {
    fn detect_speech(&mut self, samples: &[f32], _sample_rate: u32) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }

        let rms = Self::calculate_rms(samples);
        let zcr = Self::calculate_zcr(samples);

        let energy_ratio = if self.config.energy_threshold > 0.0 {
            (rms / self.config.energy_threshold).clamp(0.0, 1.0)
        } else if rms > 0.0 {
            1.0
        } else {
            0.0
        };
        let zcr_ratio = if self.config.zcr_threshold > 0.0 {
            (zcr / self.config.zcr_threshold).clamp(0.0, 1.0)
        } else if zcr > 0.0 {
            1.0
        } else {
            0.0
        };

        // Weighted confidence score
        let confidence = (energy_ratio * 0.75) + (zcr_ratio * 0.25);

        if rms >= self.config.energy_threshold.max(f32::EPSILON) {
            self.consecutive_silent_frames = 0;
            self.is_in_speech = true;
            confidence
        } else {
            self.consecutive_silent_frames += 1;
            if self.is_in_speech && self.consecutive_silent_frames <= self.config.hangover_frames {
                // Hangover grace period keeps speech active across brief inter-word pauses
                confidence.max(0.5)
            } else {
                self.is_in_speech = false;
                confidence * 0.2
            }
        }
    }

    fn is_speech(&mut self, samples: &[f32], sample_rate: u32) -> bool {
        self.detect_speech(samples, sample_rate) >= 0.5
    }

    fn reset(&mut self) {
        self.consecutive_silent_frames = 0;
        self.is_in_speech = false;
    }
}

/// Configuration for `AdaptiveRoomVad`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdaptiveRoomVadConfig {
    /// Rolling noise floor history size in frames (150 * 20ms = 3.0 seconds).
    pub noise_window_frames: usize,
    /// Minimum baseline noise floor RMS.
    pub min_noise_floor: f32,
    /// Multiplier over the 5th-percentile noise floor for speech onset.
    pub snr_ratio: f32,
    /// Absolute minimum speech RMS threshold even in a dead-quiet room.
    pub min_speech_rms: f32,
    /// Maximum effective RMS allowed during pre-speech onset checks (prevents transient spikes).
    pub onset_peak_cap: f32,
    /// Consecutive above-threshold frames required to confirm speech onset.
    pub onset_confirm_frames: u32,
    /// Hangover frames after speech drops below threshold (14 * 20ms = 280ms).
    pub hangover_frames: u32,
    /// Consecutive steady low-level frames that trigger noise escape (38 * 20ms = 760ms).
    pub noise_escape_frames: usize,
    /// Maximum coefficient of variation (std/mean) considered steady hum/fan noise.
    pub noise_escape_cov_max: f32,
}

impl Default for AdaptiveRoomVadConfig {
    fn default() -> Self {
        Self {
            noise_window_frames: 150,
            min_noise_floor: 0.002,
            snr_ratio: 3.2,
            min_speech_rms: 0.012,
            onset_peak_cap: 0.30,
            onset_confirm_frames: 2,
            hangover_frames: 14,
            noise_escape_frames: 38,
            noise_escape_cov_max: 0.25,
        }
    }
}

/// Rich decision returned by `AdaptiveRoomVad::process_frame`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VadDecision {
    pub is_speech: bool,
    pub speech_started: bool,
    pub speech_ended: bool,
    pub noise_escaped: bool,
    pub rms: f32,
    pub noise_floor: f32,
    pub threshold: f32,
}

/// Adaptive room-noise-tracking Voice Activity Detector.
///
/// Features:
/// - Rolling 3-second (150 x 20ms) noise floor estimator using the **5th percentile** energy.
/// - Onset peak capping + impulse crest-factor rejection so keyboard clacks don't trigger speech.
/// - **Noise escape**: closes an utterance after ~750ms of steady low-level fan/hum noise.
pub struct AdaptiveRoomVad {
    config: AdaptiveRoomVadConfig,
    noise_history: VecDeque<f32>,
    active_energy_history: VecDeque<f32>,
    in_speech: bool,
    onset_streak: u32,
    silent_streak: u32,
}

impl Default for AdaptiveRoomVad {
    fn default() -> Self {
        Self::new(AdaptiveRoomVadConfig::default())
    }
}

impl AdaptiveRoomVad {
    pub fn new(config: AdaptiveRoomVadConfig) -> Self {
        let cap = config.noise_window_frames.max(10);
        let escape_cap = config.noise_escape_frames.max(8);
        Self {
            config,
            noise_history: VecDeque::with_capacity(cap),
            active_energy_history: VecDeque::with_capacity(escape_cap),
            in_speech: false,
            onset_streak: 0,
            silent_streak: 0,
        }
    }

    /// Computes the rolling 5th-percentile noise floor RMS.
    pub fn noise_floor(&self) -> f32 {
        if self.noise_history.is_empty() {
            return self.config.min_noise_floor;
        }
        let mut sorted: Vec<f32> = self.noise_history.iter().copied().collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let idx = ((sorted.len() as f32 - 1.0) * 0.05).round() as usize;
        sorted[idx.min(sorted.len() - 1)].max(self.config.min_noise_floor)
    }

    /// Returns the dynamic speech detection threshold based on current noise floor.
    pub fn speech_threshold(&self) -> f32 {
        (self.noise_floor() * self.config.snr_ratio).max(self.config.min_speech_rms)
    }

    /// Evaluates one frame (ideally 20ms mono PCM) and returns a rich VAD state transition decision.
    pub fn process_frame(&mut self, samples: &[f32], _sample_rate: u32) -> VadDecision {
        if samples.is_empty() {
            return VadDecision {
                is_speech: self.in_speech,
                speech_started: false,
                speech_ended: false,
                noise_escaped: false,
                rms: 0.0,
                noise_floor: self.noise_floor(),
                threshold: self.speech_threshold(),
            };
        }

        let rms = EnergyVad::calculate_rms(samples);
        let peak = samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);

        // Crest factor impulse guard (single-sample click / keyboard clack)
        let is_transient_impulse = peak > 0.15 && rms < peak * 0.12;

        // Always update rolling 3s noise floor with capped energy (so loud speech spikes don't
        // explode the floor, while steady room noise settles cleanly at the 5th percentile).
        let capped_for_floor = rms.min(self.config.onset_peak_cap);
        if self.noise_history.len() >= self.config.noise_window_frames.max(10) {
            self.noise_history.pop_front();
        }
        self.noise_history.push_back(capped_for_floor);

        let noise_floor = self.noise_floor();
        let threshold = (noise_floor * self.config.snr_ratio).max(self.config.min_speech_rms);

        let effective_rms = if !self.in_speech {
            if is_transient_impulse {
                0.0
            } else {
                rms.min(self.config.onset_peak_cap)
            }
        } else {
            rms
        };

        let mut speech_started = false;
        let mut speech_ended = false;
        let mut noise_escaped = false;

        if !self.in_speech {
            if effective_rms >= threshold {
                self.onset_streak += 1;
                if self.onset_streak >= self.config.onset_confirm_frames.max(1) {
                    self.in_speech = true;
                    self.onset_streak = 0;
                    self.silent_streak = 0;
                    self.active_energy_history.clear();
                    self.active_energy_history.push_back(effective_rms);
                    speech_started = true;
                }
            } else {
                self.onset_streak = 0;
            }
        } else {
            // Track recent energy during active speech for noise-escape detection
            if self.active_energy_history.len() >= self.config.noise_escape_frames.max(8) {
                self.active_energy_history.pop_front();
            }
            self.active_energy_history.push_back(rms);

            if rms >= threshold {
                self.silent_streak = 0;

                // Noise escape: ~750ms of steady low-level hum/fan noise closes the utterance
                if self.active_energy_history.len() >= self.config.noise_escape_frames.max(8) {
                    let n = self.active_energy_history.len() as f32;
                    let mean = self.active_energy_history.iter().sum::<f32>() / n;
                    let var = self
                        .active_energy_history
                        .iter()
                        .map(|v| {
                            let d = v - mean;
                            d * d
                        })
                        .sum::<f32>()
                        / n;
                    let std_dev = var.sqrt();
                    let cov = if mean > 1e-6 { std_dev / mean } else { 0.0 };

                    if mean < threshold * 2.0 && cov < self.config.noise_escape_cov_max {
                        self.in_speech = false;
                        self.silent_streak = 0;
                        self.onset_streak = 0;
                        self.active_energy_history.clear();
                        speech_ended = true;
                        noise_escaped = true;
                    }
                }
            } else {
                self.silent_streak += 1;
                if self.silent_streak > self.config.hangover_frames {
                    self.in_speech = false;
                    self.silent_streak = 0;
                    self.active_energy_history.clear();
                    speech_ended = true;
                }
            }
        }

        VadDecision {
            is_speech: self.in_speech,
            speech_started,
            speech_ended,
            noise_escaped,
            rms,
            noise_floor,
            threshold,
        }
    }

    pub fn is_in_speech(&self) -> bool {
        self.in_speech
    }
}

impl VoiceActivityDetector for AdaptiveRoomVad {
    fn detect_speech(&mut self, samples: &[f32], sample_rate: u32) -> f32 {
        let d = self.process_frame(samples, sample_rate);
        if d.is_speech {
            (d.rms / d.threshold.max(1e-5)).clamp(0.55, 1.0)
        } else {
            (d.rms / d.threshold.max(1e-5) * 0.4).clamp(0.0, 0.45)
        }
    }

    fn is_speech(&mut self, samples: &[f32], sample_rate: u32) -> bool {
        self.process_frame(samples, sample_rate).is_speech
    }

    fn reset(&mut self) {
        self.noise_history.clear();
        self.active_energy_history.clear();
        self.in_speech = false;
        self.onset_streak = 0;
        self.silent_streak = 0;
    }
}

/// Strips bracketed/parenthesized/angle-bracketed noise tags like `[laughter]`, `(cough)`, `<noise>`.
fn strip_noise_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth_sq = 0usize;
    let mut depth_par = 0usize;
    let mut depth_ang = 0usize;

    for ch in text.chars() {
        match ch {
            '[' => depth_sq += 1,
            ']' => depth_sq = depth_sq.saturating_sub(1),
            '(' => depth_par += 1,
            ')' => depth_par = depth_par.saturating_sub(1),
            '<' => depth_ang += 1,
            '>' => depth_ang = depth_ang.saturating_sub(1),
            _ if depth_sq == 0 && depth_par == 0 && depth_ang == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Multilingual stop-phrase detector for instant barge-in / abort commands.
///
/// Strips punctuation and bracketed noise tags (e.g. `[laughter]`), then checks concise
/// stop commands across English, Hindi/Hinglish, French, Spanish/Portuguese, German,
/// Chinese, Japanese, Korean, Russian, and Arabic.
pub fn is_stop_phrase(text: &str) -> bool {
    let stripped = strip_noise_tags(text);
    let cleaned: String = stripped
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() || c == '-' {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .to_lowercase();

    let normalized = cleaned
        .split_whitespace()
        .collect::<Vec<&str>>()
        .join(" ");
    if normalized.is_empty() {
        return false;
    }

    const EXACT_PHRASES: &[&str] = &[
        // English
        "stop",
        "stop it",
        "stop now",
        "cancel",
        "abort",
        "quiet",
        "be quiet",
        "shut up",
        "hold on",
        "freeze",
        "enough",
        "stop talking",
        "stop speaking",
        "never mind",
        "nevermind",
        // Hindi / Hinglish
        "ruko",
        "ruk",
        "ruk jao",
        "band karo",
        "band",
        "chup",
        "chup raho",
        "bas",
        "bas karo",
        // French
        "arrête",
        "arrete",
        "arrêtez",
        "arretez",
        "tais-toi",
        "tais toi",
        "annule",
        "silence",
        // Spanish / Portuguese
        "para",
        "parar",
        "alto",
        "basta",
        "cancela",
        "cancelar",
        "silencio",
        "cállate",
        "callate",
        "detente",
        // German
        "stopp",
        "halt",
        "abbrechen",
        "ruhe",
        "aufhören",
        "aufhoeren",
        // Chinese
        "停",
        "停止",
        "停下",
        "取消",
        "安静",
        "闭嘴",
        // Japanese
        "止めて",
        "やめて",
        "ストップ",
        "キャンセル",
        "静かに",
        // Korean
        "멈춰",
        "중지",
        "취소",
        "조용히",
        "그만",
        // Russian
        "стоп",
        "хватит",
        "отмена",
        "тихо",
        "остановись",
        // Arabic
        "توقف",
        "إيقاف",
        "ايقاف",
        "إلغاء",
        "الغاء",
        "اصمت",
    ];

    if EXACT_PHRASES.contains(&normalized.as_str()) {
        return true;
    }

    // Handle optional polite prefix/address: "hey stop", "please stop", "joren stop"
    let words: Vec<&str> = normalized.split_whitespace().collect();
    if words.len() <= 3 {
        let stripped_prefix = if matches!(words[0], "hey" | "ok" | "okay" | "please" | "joren")
            && words.len() >= 2
        {
            words[1..].join(" ")
        } else {
            normalized.clone()
        };
        if EXACT_PHRASES.contains(&stripped_prefix.as_str()) {
            return true;
        }
    }

    // Compact non-space-delimited scripts (CJK / Arabic)
    let non_space_len = normalized.chars().filter(|c| !c.is_whitespace()).count();
    if non_space_len <= 10 {
        for cue in &[
            "停", "止めて", "やめて", "멈춰", "стоп", "توقف", "ストップ", "キャンセル",
        ] {
            if normalized.contains(cue) {
                return true;
            }
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adaptive_vad_noise_floor_5th_percentile_and_speech_onset() {
        let mut vad = AdaptiveRoomVad::default();

        // Feed 150 quiet room frames (~0.004 RMS)
        let quiet = vec![0.004f32; 320];
        for _ in 0..150 {
            let d = vad.process_frame(&quiet, 16000);
            assert!(!d.is_speech);
        }
        assert!(vad.noise_floor() < 0.006);

        // Single-sample keyboard clack must NOT trigger speech onset
        let mut click = vec![0.0f32; 320];
        click[50] = 0.9;
        let d_click = vad.process_frame(&click, 16000);
        assert!(!d_click.is_speech);
        assert!(!d_click.speech_started);

        // Sustained speech (~0.08 RMS) triggers onset on frame 2
        let speech = vec![0.08f32; 320];
        let d1 = vad.process_frame(&speech, 16000);
        assert!(!d1.is_speech);
        let d2 = vad.process_frame(&speech, 16000);
        assert!(d2.is_speech);
        assert!(d2.speech_started);
    }

    #[test]
    fn test_adaptive_vad_noise_escape_closes_steady_hum() {
        let cfg = AdaptiveRoomVadConfig {
            noise_escape_frames: 38,
            onset_confirm_frames: 1,
            ..Default::default()
        };
        let mut vad = AdaptiveRoomVad::new(cfg);

        // Baseline quiet room
        let quiet = vec![0.002f32; 320];
        for _ in 0..50 {
            vad.process_frame(&quiet, 16000);
        }

        // Steady fan hum slightly above speech threshold (~0.018 RMS constant)
        let hum = vec![0.018f32; 320];
        let mut escaped = false;
        for _ in 0..60 {
            let d = vad.process_frame(&hum, 16000);
            if d.noise_escaped {
                escaped = true;
                assert!(d.speech_ended);
                assert!(!d.is_speech);
                break;
            }
        }
        assert!(escaped, "Steady low-level hum should trigger noise escape");
    }

    #[test]
    fn test_multilingual_stop_phrase_detection() {
        let positives = [
            "stop",
            "Stop!",
            "cancel",
            "abort",
            "quiet",
            "[laughter] stop!",
            "ruko",
            "band karo",
            "chup",
            "arrête",
            "para",
            "stopp",
            "停",
            "止めて",
            "멈춰",
            "стоп",
            "توقف",
            "joren stop",
            "please cancel",
            " (cough) quiet ",
        ];
        for p in positives {
            assert!(is_stop_phrase(p), "Expected stop phrase match for {:?}", p);
        }

        let negatives = [
            "tell me about bus stop schedules",
            "don't cancel the meeting tomorrow please",
            "how does rust handle async",
            "[laughter]",
            "",
        ];
        for n in negatives {
            assert!(!is_stop_phrase(n), "Unexpected stop match for {:?}", n);
        }
    }
}
