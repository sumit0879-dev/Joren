//! wake_word.rs — Native Always-Listening "Joren" Wake Word Detector
//!
//! NOTE: Burst mode currently uses cloud STT (Groq/OpenAI Whisper) gated by RMS
//! voice activity detection. There is no local neural wake word model yet, so an
//! STT API key must be configured for wake word detection to actively listen.

use super::audio::{AudioBuffer, CANONICAL_STT_SAMPLE_RATE};
use super::stt::{CloudSTTAdapter, STTAdapter, STTOptions};
use crate::ai::credentials::{CredentialStore, SettingsCredentialStore};
use crate::task::CancellationToken;
use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::SampleFormat;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WakeWordStatus {
    pub enabled: bool,
    pub listening: bool,
    pub keyword: String,
    pub last_triggered_ms: Option<u64>,
    pub last_transcript: Option<String>,
    pub error: Option<String>,
}

pub struct WakeWordService {
    enabled: AtomicBool,
    listening: AtomicBool,
    last_triggered_ms: Mutex<Option<u64>>,
    last_transcript: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
}

impl Default for WakeWordService {
    fn default() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            listening: AtomicBool::new(false),
            last_triggered_ms: Mutex::new(None),
            last_transcript: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }
}

lazy_static::lazy_static! {
    pub static ref GLOBAL_WAKE_WORD_SVC: Arc<WakeWordService> = Arc::new(WakeWordService::default());
}

/// Matches direct "Joren" invocation (and phonetic Whisper variants like Jorin/Joran),
/// accepting "joren", "hey joren", "ok joren", and "hi joren" at the start of an utterance.
/// Rejects possessive forms ("joren's") and unrelated mid-sentence mentions ("ask joren", "tell joren").
/// NOTE: Burst mode uses cloud STT verification (no local neural wake word model yet).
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

fn resolve_stt_credentials(app: &AppHandle) -> Option<(String, String, String)> {
    let db_state = app.try_state::<crate::db::DbState>()?;
    let conn = db_state.conn.lock().ok()?;
    let settings = crate::db::get_all_settings(&conn).ok()?;
    let store = SettingsCredentialStore::new(settings);
    if let Ok(Some(groq_key)) = store.get_credential("groq") {
        return Some((
            "groq".to_string(),
            "https://api.groq.com/openai/v1/audio/transcriptions".to_string(),
            groq_key,
        ));
    }
    if let Ok(Some(openai_key)) = store.get_credential("openai") {
        return Some((
            "openai".to_string(),
            "https://api.openai.com/v1/audio/transcriptions".to_string(),
            openai_key,
        ));
    }
    None
}

impl WakeWordService {
    pub fn get_status(&self) -> WakeWordStatus {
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
        }
    }

    pub fn set_enabled(&self, enabled: bool) -> WakeWordStatus {
        self.enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            self.listening.store(false, Ordering::SeqCst);
        }
        self.get_status()
    }
}

/// Spawns the background wake word monitor loop anchored to the Tokio runtime.
pub fn start_wake_word_watcher(app: AppHandle, rt_handle: tokio::runtime::Handle) {
    // Sync initial preference from DB settings if present
    if let Some(db_state) = app.try_state::<crate::db::DbState>() {
        if let Ok(conn) = db_state.conn.lock() {
            if let Ok(settings) = crate::db::get_all_settings(&conn) {
                let enabled = settings
                    .get("wakeWordEnabled")
                    .map(|v| v == "true")
                    .unwrap_or(false);
                GLOBAL_WAKE_WORD_SVC.set_enabled(enabled);
            }
        }
    }

    let rt_spawn = rt_handle.clone();
    rt_handle.spawn(async move {
        loop {
            if !GLOBAL_WAKE_WORD_SVC.enabled.load(Ordering::SeqCst) {
                GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(600)).await;
                continue;
            }

            // Do not compete with active push-to-talk voice recording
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

            let app_clone = app.clone();
            let rt_inner = rt_spawn.clone();
            let _ = tokio::task::spawn_blocking(move || run_cpal_burst_loop(&app_clone, &rt_inner)).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });
}

fn run_cpal_burst_loop(app: &AppHandle, rt_handle: &tokio::runtime::Handle) {
    // Cloud STT burst mode requires a configured Groq or OpenAI API key.
    if resolve_stt_credentials(app).is_none() {
        GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
        *GLOBAL_WAKE_WORD_SVC
            .last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner()) =
            Some("No STT API key configured for wake word".to_string());
        return;
    }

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
    let max_samples = (sr as usize).saturating_mul(2); // 2-second rolling window
    let ring = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(max_samples + 1024)));
    let ring_cb = ring.clone();

    // Never panic on OS audio callback thread
    let err_fn = |err| {
        if let Ok(mut guard) = GLOBAL_WAKE_WORD_SVC.last_error.lock() {
            *guard = Some(format!("Mic stream err: {}", err));
        }
    };

    let stream = match config.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &config.into(),
            move |data: &[f32], _| {
                if let Ok(mut buf) = ring_cb.lock() {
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
                if let Ok(mut buf) = ring_cb.lock() {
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
                if let Ok(mut buf) = ring_cb.lock() {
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
                if let Ok(mut buf) = ring_cb.lock() {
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

    let mut speech_active = false;
    let mut last_voice_at = Instant::now();
    let mut last_stt_at = Instant::now() - Duration::from_secs(10);

    while GLOBAL_WAKE_WORD_SVC.enabled.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(120));

        let recent: Vec<f32> = {
            let guard = ring.lock().unwrap_or_else(|e| e.into_inner());
            let tail = (sr as usize / 6).min(guard.len());
            guard.iter().skip(guard.len().saturating_sub(tail)).copied().collect()
        };

        let rms = compute_rms(&recent);
        if rms > 0.025 {
            speech_active = true;
            last_voice_at = Instant::now();
            continue;
        }

        if speech_active
            && last_voice_at.elapsed() >= Duration::from_millis(280)
            && last_stt_at.elapsed() >= Duration::from_secs(3)
        {
            speech_active = false;
            last_stt_at = Instant::now();

            let clip: Vec<f32> = {
                let mut guard = ring.lock().unwrap_or_else(|e| e.into_inner());
                let data: Vec<f32> = guard.iter().copied().collect();
                guard.clear();
                data
            };
            if clip.len() < (sr as usize / 3) {
                continue;
            }

            if let Some((prov_id, endpoint, api_key)) = resolve_stt_credentials(app) {
                let raw_buf = AudioBuffer::new(sr, 1, clip);
                let canonical = if sr != CANONICAL_STT_SAMPLE_RATE {
                    raw_buf.resample_linear(CANONICAL_STT_SAMPLE_RATE)
                } else {
                    raw_buf
                };

                let adapter = CloudSTTAdapter::new(prov_id, endpoint);
                adapter.set_api_key(Some(api_key));
                let opts = STTOptions {
                    language: "en".to_string(),
                    model: Some("whisper-large-v3-turbo".to_string()),
                    temperature: Some(0.0),
                };
                let cancel = CancellationToken::new();
                if let Ok(transcript) =
                    rt_handle.block_on(adapter.transcribe(&canonical, &opts, &cancel))
                {
                    *GLOBAL_WAKE_WORD_SVC
                        .last_transcript
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = Some(transcript.text.clone());

                    if let Some(trailing) = matches_joren_wake_word(&transcript.text) {
                        let now_ms = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis() as u64;
                        *GLOBAL_WAKE_WORD_SVC
                            .last_triggered_ms
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) = Some(now_ms);
                        play_wake_chime();
                        let _ = app.emit(
                            "joren-wake-word",
                            serde_json::json!({
                                "wakeWord": "Joren",
                                "transcript": transcript.text,
                                "trailingCommand": trailing,
                                "timestamp": now_ms
                            }),
                        );
                    }
                }
            } else {
                GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
                *GLOBAL_WAKE_WORD_SVC
                    .last_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) =
                    Some("No STT API key configured for wake word".to_string());
                return;
            }
        }
    }
    GLOBAL_WAKE_WORD_SVC.listening.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::matches_joren_wake_word;

    #[test]
    fn test_joren_wake_word_matching_only() {
        assert_eq!(matches_joren_wake_word("Joren"), Some("".to_string()));
        assert_eq!(
            matches_joren_wake_word("Joren, open youtube"),
            Some("open youtube".to_string())
        );
        assert_eq!(matches_joren_wake_word("Hey Joren open youtube"), Some("open youtube".to_string()));
        assert_eq!(matches_joren_wake_word("Ok Joren, pause"), Some("pause".to_string()));
        assert_eq!(matches_joren_wake_word("Hi Joren"), Some("".to_string()));
        assert_eq!(matches_joren_wake_word("jorin check weather"), Some("check weather".to_string()));
        assert_eq!(matches_joren_wake_word("Joren's laptop is slow"), None);
        assert_eq!(matches_joren_wake_word("ask joren about it"), None);
        assert_eq!(matches_joren_wake_word("tell joren to come"), None);
        assert_eq!(matches_joren_wake_word("Hey siri open chrome"), None);
        assert_eq!(matches_joren_wake_word("random background speech"), None);
    }
}
