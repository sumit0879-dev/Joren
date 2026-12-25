//! realtime/mod.rs — Realtime Duplex Speech-to-Speech Subsystem for E.D.I.T.H. / Joren.
//!
//! Subsystem architecture:
//! - `frame`: Canonical streaming `AudioFrame`, directional metadata, monotonic sequencing.
//! - `transport`: Transport abstraction (`AudioFrameTransport`), explicit states, and deterministic mock.
//! - `adapter`: Provider adapter boundary (`RealtimeSessionAdapter`, `RealtimeProviderEvent`).
//! - `gemini_live`: Real Gemini Multimodal Live (`BidiGenerateContent`) WebSocket adapter.
//! - `openai_realtime`: Real OpenAI & OpenRouter Realtime WebSocket adapter.
//! - `frame_gate`: Change-gated adaptive <=1fps JPEG screen-frame pump.
//! - `session`: `RealtimeVoiceSession` lifecycle, turn management in `ConversationCore`.
//! - `engine`: `RealtimeVoiceEngine` coordinating transport, UTR tool calling, barge-in, and fallback.

pub mod adapter;
pub mod engine;
pub mod frame;
pub mod frame_gate;
pub mod gemini_live;
pub mod openai_realtime;
pub mod recovery;
pub mod session;
pub mod transport;

#[cfg(test)]
pub mod production_tests;
#[cfg(test)]
pub mod tests;

pub use adapter::{MockRealtimeSessionAdapter, RealtimeProviderEvent, RealtimeSessionAdapter};
pub use engine::{
    compute_spectral_bands, LiveSessionStatus, RealtimeEngineConfig, RealtimeVoiceEngine,
};
pub use frame::{AudioFrame, FrameDirection};
pub use frame_gate::{capture_primary_screen, DiffBbox, FrameGate};
pub use gemini_live::GeminiLiveAdapter;
pub use openai_realtime::OpenAIRealtimeAdapter;
pub use recovery::{RecoveryConfig, RecoveryManager, RecoveryState};
pub use session::{RealtimeSessionState, RealtimeVoiceSession};
pub use transport::{AudioFrameTransport, MockAudioFrameTransport, TransportEvent, TransportState};
