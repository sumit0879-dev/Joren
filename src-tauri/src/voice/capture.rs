//! capture.rs — Audio capture abstraction and capture owner management.
//!
//! Enforces the single-authoritative-capture-owner invariant:
//! - In Browser mode: WebView2 owns the microphone device exclusively.
//! - In Native mode: Native driver owns the microphone device exclusively.
//! - The backend never conflicts or competes for the microphone device.

#![allow(deprecated)]

use super::audio::AudioBuffer;
use super::errors::VoiceError;
use crate::events::VoiceSessionId;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

/// The authoritative owner of microphone audio capture for an active turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureOwner {
    BrowserWebSpeech,
    NativeDriver,
    None,
}

/// State of audio capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureState {
    Idle,
    Starting,
    Recording,
    Stopping,
    Stopped,
}

/// Hardware/system abstraction for capturing microphone audio into an `AudioBuffer`.
pub trait AudioCaptureDriver: Send + Sync {
    /// Commences audio capture for a given voice session.
    fn start_capture(&self, session_id: &VoiceSessionId) -> Result<(), VoiceError>;

    /// Concludes audio capture and returns the accumulated `AudioBuffer`.
    fn stop_capture(&self) -> Result<AudioBuffer, VoiceError>;

    /// Aborts capture immediately and discards any buffered audio.
    fn cancel_capture(&self) -> Result<(), VoiceError>;

    /// Current operational state of the capture driver.
    fn state(&self) -> CaptureState;

    /// The designated ownership domain.
    fn owner(&self) -> CaptureOwner;

    /// Dynamically selects an input microphone device without application restart.
    fn set_device(&self, device_id: Option<String>) -> Result<(), VoiceError>;

    /// Opaque identifier of currently selected microphone device.
    fn current_device_id(&self) -> Option<String>;

    /// Human-readable name of currently selected microphone device (UI-only).
    fn current_device_name(&self) -> Option<String>;
}

/// Bridge adapter for browser/WebView2 Web Speech capture mode.
/// Ensures the backend respects browser ownership of the microphone.
pub struct BrowserCaptureBridge {
    is_capturing: Arc<AtomicBool>,
}

impl BrowserCaptureBridge {
    pub fn new() -> Self {
        Self {
            is_capturing: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Default for BrowserCaptureBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioCaptureDriver for BrowserCaptureBridge {
    fn start_capture(&self, _session_id: &VoiceSessionId) -> Result<(), VoiceError> {
        if self.is_capturing.swap(true, Ordering::SeqCst) {
            return Err(VoiceError::CaptureConflict(
                "Browser speech capture is already active".to_string(),
            ));
        }
        Ok(())
    }

    fn stop_capture(&self) -> Result<AudioBuffer, VoiceError> {
        self.is_capturing.store(false, Ordering::SeqCst);
        // Web Speech mode delivers text directly via WebSpeechSTTBridge; no dummy AudioBuffer is created.
        Ok(AudioBuffer::empty(super::audio::CANONICAL_STT_SAMPLE_RATE))
    }

    fn cancel_capture(&self) -> Result<(), VoiceError> {
        self.is_capturing.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn state(&self) -> CaptureState {
        if self.is_capturing.load(Ordering::SeqCst) {
            CaptureState::Recording
        } else {
            CaptureState::Idle
        }
    }

    fn owner(&self) -> CaptureOwner {
        CaptureOwner::BrowserWebSpeech
    }

    fn set_device(&self, _device_id: Option<String>) -> Result<(), VoiceError> {
        Ok(())
    }

    fn current_device_id(&self) -> Option<String> {
        None
    }

    fn current_device_name(&self) -> Option<String> {
        Some("WebView2 Web Speech Bridge".to_string())
    }
}

/// Mock capture driver for deterministic unit and integration tests.
pub struct MockAudioCaptureDriver {
    state: RwLock<CaptureState>,
    mock_samples: RwLock<Option<AudioBuffer>>,
    current_device_id: RwLock<Option<String>>,
    current_device_name: RwLock<Option<String>>,
}

impl MockAudioCaptureDriver {
    pub fn new() -> Self {
        Self {
            state: RwLock::new(CaptureState::Idle),
            mock_samples: RwLock::new(None),
            current_device_id: RwLock::new(None),
            current_device_name: RwLock::new(None),
        }
    }

    pub fn set_mock_samples(&self, buffer: AudioBuffer) {
        *self.mock_samples.write().unwrap() = Some(buffer);
    }
}

impl Default for MockAudioCaptureDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioCaptureDriver for MockAudioCaptureDriver {
    fn start_capture(&self, _session_id: &VoiceSessionId) -> Result<(), VoiceError> {
        let mut st = self.state.write().unwrap();
        if *st == CaptureState::Recording {
            return Err(VoiceError::CaptureConflict(
                "Mock capture is already recording".to_string(),
            ));
        }
        *st = CaptureState::Recording;
        Ok(())
    }

    fn stop_capture(&self) -> Result<AudioBuffer, VoiceError> {
        let mut st = self.state.write().unwrap();
        *st = CaptureState::Idle;
        let buf = self
            .mock_samples
            .read()
            .unwrap()
            .clone()
            .unwrap_or_else(|| {
                // Default 1 second of 440Hz test sine tone at 16kHz
                let sr = super::audio::CANONICAL_STT_SAMPLE_RATE;
                let samples = (0..sr)
                    .map(|i| {
                        ((i as f32 * 440.0 * 2.0 * std::f32::consts::PI) / sr as f32).sin() * 0.5
                    })
                    .collect();
                AudioBuffer::new(sr, 1, samples)
            });
        Ok(buf)
    }

    fn cancel_capture(&self) -> Result<(), VoiceError> {
        *self.state.write().unwrap() = CaptureState::Idle;
        Ok(())
    }

    fn state(&self) -> CaptureState {
        *self.state.read().unwrap()
    }

    fn owner(&self) -> CaptureOwner {
        CaptureOwner::NativeDriver
    }

    fn set_device(&self, device_id: Option<String>) -> Result<(), VoiceError> {
        let name = device_id
            .as_ref()
            .map(|id| format!("Mock Input Device ({})", id));
        *self.current_device_id.write().unwrap() = device_id;
        *self.current_device_name.write().unwrap() = name;
        Ok(())
    }

    fn current_device_id(&self) -> Option<String> {
        self.current_device_id.read().unwrap().clone()
    }

    fn current_device_name(&self) -> Option<String> {
        self.current_device_name.read().unwrap().clone()
    }
}

use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::{SampleFormat, Stream};

struct ActiveCapture {
    _stream: Stream,
    sample_rate: u32,
    channels: u16,
    buffer: Arc<std::sync::Mutex<Vec<f32>>>,
}

/// Native hardware audio capture driver using `cpal`.
/// Never falls back to synthetic audio; returns explicit `VoiceError` on hardware or stream failure.
pub struct NativeCpalCaptureDriver {
    state: Arc<RwLock<CaptureState>>,
    current_device_id: Arc<RwLock<Option<String>>>,
    current_device_name: Arc<RwLock<Option<String>>>,
    device_provider: Arc<dyn super::devices::AudioDeviceProvider>,
    active_capture: Arc<std::sync::Mutex<Option<ActiveCapture>>>,
}

impl NativeCpalCaptureDriver {
    pub fn new() -> Self {
        Self::with_provider(Arc::new(super::devices::CpalAudioDeviceProvider::new()))
    }

    pub fn with_provider(device_provider: Arc<dyn super::devices::AudioDeviceProvider>) -> Self {
        Self {
            state: Arc::new(RwLock::new(CaptureState::Idle)),
            current_device_id: Arc::new(RwLock::new(None)),
            current_device_name: Arc::new(RwLock::new(None)),
            device_provider,
            active_capture: Arc::new(std::sync::Mutex::new(None)),
        }
    }
}

impl Default for NativeCpalCaptureDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioCaptureDriver for NativeCpalCaptureDriver {
    fn start_capture(&self, _session_id: &VoiceSessionId) -> Result<(), VoiceError> {
        let mut st = self.state.write().unwrap_or_else(|e| e.into_inner());
        if *st == CaptureState::Recording {
            return Err(VoiceError::CaptureConflict(
                "Native audio capture is already active".to_string(),
            ));
        }

        // Initialize real hardware input stream via CPAL (never emit synthetic fallback audio)
        let host = rodio::cpal::default_host();
        let target_device_id = self
            .current_device_id
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        let device = if let Some(ref target_id) = target_device_id {
            let mut found = None;
            if let Ok(devs) = host.input_devices() {
                for d in devs {
                    if let Ok(name) = d.name() {
                        let id = super::devices::compute_opaque_device_id(&name, true);
                        if id == *target_id || name == *target_id {
                            found = Some(d);
                            break;
                        }
                    }
                }
            }
            found
        } else {
            None
        }
        .or_else(|| host.default_input_device());

        let device = device.ok_or_else(|| {
            VoiceError::MicrophoneUnavailable(
                "No hardware microphone input device detected.".to_string(),
            )
        })?;

        let default_config = device.default_input_config().map_err(|e| {
            VoiceError::MicrophoneUnavailable(format!(
                "Failed to query default microphone input config: {}",
                e
            ))
        })?;

        let sample_rate = default_config.sample_rate();
        let channels = default_config.channels();
        let sample_format = default_config.sample_format();
        let max_samples = (sample_rate as usize)
            .saturating_mul(channels as usize)
            .saturating_mul(super::audio::MAX_CAPTURE_DURATION_MS as usize)
            / 1000;

        let buffer = Arc::new(std::sync::Mutex::new(Vec::<f32>::new()));
        let buffer_clone = buffer.clone();

        let err_fn = move |err| {
            eprintln!("[NativeCpalCaptureDriver] Input stream runtime error: {}", err);
        };

        let stream_result = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &default_config.into(),
                move |data: &[f32], _: &rodio::cpal::InputCallbackInfo| {
                    if let Ok(mut lock) = buffer_clone.lock() {
                        let remaining = max_samples.saturating_sub(lock.len());
                        if remaining == 0 {
                            return;
                        }
                        let take = data.len().min(remaining);
                        for &s in &data[..take] {
                            lock.push(s.clamp(-1.0, 1.0));
                        }
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::F64 => device.build_input_stream(
                &default_config.into(),
                move |data: &[f64], _: &rodio::cpal::InputCallbackInfo| {
                    if let Ok(mut lock) = buffer_clone.lock() {
                        let remaining = max_samples.saturating_sub(lock.len());
                        if remaining == 0 {
                            return;
                        }
                        let take = data.len().min(remaining);
                        for &s in &data[..take] {
                            lock.push((s as f32).clamp(-1.0, 1.0));
                        }
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::I32 => device.build_input_stream(
                &default_config.into(),
                move |data: &[i32], _: &rodio::cpal::InputCallbackInfo| {
                    if let Ok(mut lock) = buffer_clone.lock() {
                        let remaining = max_samples.saturating_sub(lock.len());
                        if remaining == 0 {
                            return;
                        }
                        let take = data.len().min(remaining);
                        for &s in &data[..take] {
                            lock.push((s as f32 / 2_147_483_648.0).clamp(-1.0, 1.0));
                        }
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                &default_config.into(),
                move |data: &[i16], _: &rodio::cpal::InputCallbackInfo| {
                    if let Ok(mut lock) = buffer_clone.lock() {
                        let remaining = max_samples.saturating_sub(lock.len());
                        if remaining == 0 {
                            return;
                        }
                        let take = data.len().min(remaining);
                        for &s in &data[..take] {
                            lock.push((s as f32 / 32768.0).clamp(-1.0, 1.0));
                        }
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_input_stream(
                &default_config.into(),
                move |data: &[u16], _: &rodio::cpal::InputCallbackInfo| {
                    if let Ok(mut lock) = buffer_clone.lock() {
                        let remaining = max_samples.saturating_sub(lock.len());
                        if remaining == 0 {
                            return;
                        }
                        let take = data.len().min(remaining);
                        for &s in &data[..take] {
                            lock.push(((s as f32 - 32768.0) / 32768.0).clamp(-1.0, 1.0));
                        }
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::I8 => device.build_input_stream(
                &default_config.into(),
                move |data: &[i8], _: &rodio::cpal::InputCallbackInfo| {
                    if let Ok(mut lock) = buffer_clone.lock() {
                        let remaining = max_samples.saturating_sub(lock.len());
                        if remaining == 0 {
                            return;
                        }
                        let take = data.len().min(remaining);
                        for &s in &data[..take] {
                            lock.push((s as f32 / 128.0).clamp(-1.0, 1.0));
                        }
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::U8 => device.build_input_stream(
                &default_config.into(),
                move |data: &[u8], _: &rodio::cpal::InputCallbackInfo| {
                    if let Ok(mut lock) = buffer_clone.lock() {
                        let remaining = max_samples.saturating_sub(lock.len());
                        if remaining == 0 {
                            return;
                        }
                        let take = data.len().min(remaining);
                        for &s in &data[..take] {
                            lock.push(((s as f32 - 128.0) / 128.0).clamp(-1.0, 1.0));
                        }
                    }
                },
                err_fn,
                None,
            ),
            other => {
                return Err(VoiceError::MicrophoneUnavailable(format!(
                    "Unsupported microphone sample format: {:?}",
                    other
                )));
            }
        };

        let stream = stream_result.map_err(|e| {
            VoiceError::MicrophoneUnavailable(format!(
                "Failed to build microphone input stream: {}",
                e
            ))
        })?;

        stream.play().map_err(|e| {
            VoiceError::MicrophoneUnavailable(format!(
                "Failed to start microphone input stream: {}",
                e
            ))
        })?;

        let mut lock = self
            .active_capture
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *lock = Some(ActiveCapture {
            _stream: stream,
            sample_rate,
            channels,
            buffer,
        });
        *st = CaptureState::Recording;

        Ok(())
    }

    fn stop_capture(&self) -> Result<AudioBuffer, VoiceError> {
        let mut st = self.state.write().unwrap_or_else(|e| e.into_inner());
        *st = CaptureState::Idle;

        let active = {
            let mut lock = self
                .active_capture
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            lock.take()
        };

        let active = active.ok_or_else(|| {
            VoiceError::MicrophoneUnavailable("No active microphone capture stream.".to_string())
        })?;

        let samples = {
            let mut buf_lock = active.buffer.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *buf_lock)
        };
        if samples.is_empty() {
            return Err(VoiceError::MicrophoneUnavailable(
                "Microphone capture produced 0 audio samples.".to_string(),
            ));
        }

        Ok(AudioBuffer::new(active.sample_rate, active.channels, samples))
    }

    fn cancel_capture(&self) -> Result<(), VoiceError> {
        let mut st = self.state.write().unwrap_or_else(|e| e.into_inner());
        *st = CaptureState::Idle;

        let mut lock = self
            .active_capture
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *lock = None;
        Ok(())
    }

    fn state(&self) -> CaptureState {
        *self.state.read().unwrap_or_else(|e| e.into_inner())
    }

    fn owner(&self) -> CaptureOwner {
        CaptureOwner::NativeDriver
    }

    fn set_device(&self, device_id: Option<String>) -> Result<(), VoiceError> {
        let name = if let Some(ref id) = device_id {
            self.device_provider
                .find_input_device(id)
                .ok()
                .flatten()
                .map(|d| d.name)
        } else {
            None
        };

        *self
            .current_device_id
            .write()
            .unwrap_or_else(|e| e.into_inner()) = device_id;
        *self
            .current_device_name
            .write()
            .unwrap_or_else(|e| e.into_inner()) = name;
        Ok(())
    }

    fn current_device_id(&self) -> Option<String> {
        self.current_device_id
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn current_device_name(&self) -> Option<String> {
        self.current_device_name
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}
