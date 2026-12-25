//! voice/mod.rs — Voice Pipeline & Live S2S Subsystem for E.D.I.T.H. / Joren.
//!
//! Subsystem architecture:
//! - `audio`: Canonical AudioBuffer, conversions, mono normalization.
//! - `capture`: AudioCaptureDriver, single authoritative capture owner.
//! - `errors`: Normalized VoiceError domain errors.
//! - `stt`: WebSpeechSTTBridge (Mode A) and STTAdapter (Mode B).
//! - `tts`: TTSAdapter, EdgeTtsAdapter, MockTtsAdapter, LocalTtsAdapter.
//! - `output`: AudioOutputDriver, single authoritative hardware playback sink.
//! - `session`: VoiceSession lifecycle, ConversationCore turn convergence, barge-in, VoiceController.
//! - `realtime`: Duplex S2S adapters (`GeminiLiveAdapter`, `OpenAIRealtimeAdapter`), `FrameGate`, and engine.
//! - `wake_word`: 100% offline MFCC + DTW wake-word detector.

pub mod audio;
pub mod capture;
pub mod devices;
pub mod dsp;
pub mod errors;
pub mod output;
pub mod realtime;
pub mod session;
pub mod stt;
pub mod telemetry;
pub mod tts;
pub mod wake_word;

#[cfg(test)]
pub mod tests;

pub use audio::{
    AudioBuffer, CANONICAL_CHANNELS, CANONICAL_STT_SAMPLE_RATE, CANONICAL_TTS_SAMPLE_RATE,
    MAX_CAPTURE_DURATION_MS,
};
pub use capture::{
    AudioCaptureDriver, BrowserCaptureBridge, CaptureOwner, CaptureState, MockAudioCaptureDriver,
    NativeCpalCaptureDriver,
};
pub use devices::{
    compute_opaque_device_id, AudioDeviceInfo, AudioDeviceManager, AudioDeviceProvider,
    AudioDevicesSummary, CpalAudioDeviceProvider, MockAudioDeviceProvider,
};
pub use dsp::vad::{is_stop_phrase, AdaptiveRoomVad, AdaptiveRoomVadConfig, VadDecision};
pub use dsp::{
    AudioNormalizer, AudioPreprocessor, EchoCanceller, EnergyVad, SoftwareDuckingEchoCanceller,
    VadConfig, VoiceActivityDetector,
};
pub use errors::VoiceError;
pub use output::{AudioOutputDriver, MockAudioOutputDriver, RodioAudioOutputDriver};
pub use realtime::{
    capture_primary_screen, compute_spectral_bands, AudioFrame, AudioFrameTransport, DiffBbox,
    FrameDirection, FrameGate, GeminiLiveAdapter, LiveSessionStatus, MockAudioFrameTransport,
    MockRealtimeSessionAdapter, OpenAIRealtimeAdapter, RealtimeEngineConfig,
    RealtimeProviderEvent, RealtimeSessionAdapter, RealtimeSessionState, RealtimeVoiceEngine,
    RealtimeVoiceSession, TransportEvent, TransportState,
};
pub use session::{VoiceController, VoiceSession, VoiceSessionState, VoiceStatusSummary};
pub use stt::{
    CloudSTTAdapter, MockSTTAdapter, STTAdapter, STTOptions, Transcript, WebSpeechSTTBridge,
};
pub use telemetry::{VoiceTelemetryCollector, VoiceTelemetryReport};
pub use tts::{
    EdgeTtsAdapter, LocalTtsAdapter, MockTtsAdapter, TTSAdapter, TTSOptions, VoiceDescriptor,
};
pub use wake_word::{
    dtw_distance, extract_mfcc, matches_joren_wake_word, WakeEnrollment, WakeWordService,
    WakeWordStatus, GLOBAL_WAKE_WORD_SVC,
};
