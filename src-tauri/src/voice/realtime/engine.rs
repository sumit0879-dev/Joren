//! engine.rs — Realtime duplex voice engine for E.D.I.T.H. / Joren.
//!
//! Enforces:
//! 1. Turn ownership strictly in `ConversationCore` (zero independent TurnId authority).
//! 2. Tool execution strictly through `ToolRouter` and `PolicyEngine` (UTR).
//! 3. Single authoritative capture driver and single authoritative audio output sink.
//! 4. Dual backpressure: safe stale assistant frame discard + intact mic jitter buffer with explicit stream discontinuity on saturation.
//! 5. Real `rustfft` 8-band log-spaced spectral visualizer energy.
//! 6. Live `cpal` mic pump & change-gated <=1fps `FrameGate` screen-share pump.
//! 7. Concurrency safety: no locks held across `.await` points.

use super::adapter::{RealtimeProviderEvent, RealtimeSessionAdapter};
use super::frame::{AudioFrame, FrameDirection};
use super::frame_gate::{capture_primary_screen, FrameGate, DEFAULT_JPEG_QUALITY, DEFAULT_MAX_EDGE};
use super::session::RealtimeVoiceSession;
use crate::conversation::ConversationCore;
use crate::events::{
    ConversationId, EdithPayload, EventCorrelation, EventEmitter, TurnId, VoicePayload,
    VoiceSessionId,
};
use crate::tools::{ToolExecutionId, ToolRequest, ToolRouter};
use crate::voice::capture::AudioCaptureDriver;
use crate::voice::errors::VoiceError;
use crate::voice::output::AudioOutputDriver;
use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::SampleFormat;
use rustfft::{num_complex::Complex, FftPlanner};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::RwLock;

/// Configuration options for the realtime voice engine.
#[derive(Debug, Clone)]
pub struct RealtimeEngineConfig {
    pub max_reconnect_attempts: u32,
    pub initial_reconnect_delay_ms: u64,
    pub input_channel_capacity: usize,
    pub backpressure_timeout_ms: u64,
}

impl Default for RealtimeEngineConfig {
    fn default() -> Self {
        Self {
            max_reconnect_attempts: 3,
            initial_reconnect_delay_ms: 500,
            input_channel_capacity: 32, // ~640ms at 20ms frames
            backpressure_timeout_ms: 500,
        }
    }
}

/// Snapshot of the current Live S2S voice session status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveSessionStatus {
    pub active: bool,
    pub session_id: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub mode: String,
    pub state: String,
    pub screen_share: bool,
    pub frames_sent: u64,
    pub frames_skipped: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
struct LiveSessionMeta {
    provider: Option<String>,
    model: Option<String>,
    mode: String,
    state: String,
    error: Option<String>,
}

impl Default for LiveSessionMeta {
    fn default() -> Self {
        Self {
            provider: None,
            model: None,
            mode: "voice".to_string(),
            state: "idle".to_string(),
            error: None,
        }
    }
}

/// Computes 8 log-spaced FFT spectral magnitude bands (80 Hz .. min(8 kHz, Nyquist))
/// scaled to basis points `[0, 10000]` for the live voice visualizer.
pub fn compute_spectral_bands(samples: &[f32], sample_rate: u32) -> [u32; 8] {
    if samples.is_empty() || sample_rate == 0 {
        return [0u32; 8];
    }

    let used = samples.len().min(2048);
    let fft_len = used.next_power_of_two().max(64).min(2048);
    let mut buffer = vec![Complex::new(0.0f32, 0.0f32); fft_len];

    let denom = (used.saturating_sub(1)).max(1) as f32;
    for i in 0..used {
        let hann = 0.5 * (1.0 - (2.0 * PI * i as f32 / denom).cos());
        buffer[i] = Complex::new(samples[i] * hann, 0.0);
    }

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(fft_len);
    fft.process(&mut buffer);

    let nyquist = (sample_rate as f32) * 0.5;
    let f_min = 80.0f32.min(nyquist * 0.25).max(20.0);
    let f_max = nyquist.min(8000.0).max(f_min * 2.0);
    let bin_hz = sample_rate as f32 / fft_len as f32;
    let half_bins = fft_len / 2;
    let norm_scale = (used as f32 * 0.25).max(1.0);

    let mut bands = [0u32; 8];
    let log_ratio = (f_max / f_min).ln();

    for (b_idx, band_out) in bands.iter_mut().enumerate() {
        let t0 = b_idx as f32 / 8.0;
        let t1 = (b_idx + 1) as f32 / 8.0;
        let freq_lo = f_min * (log_ratio * t0).exp();
        let freq_hi = f_min * (log_ratio * t1).exp();

        let bin_lo = (freq_lo / bin_hz).floor() as usize;
        let mut bin_hi = (freq_hi / bin_hz).ceil() as usize;
        let bin_lo = bin_lo.clamp(1, half_bins.saturating_sub(1));
        if bin_hi <= bin_lo {
            bin_hi = bin_lo + 1;
        }
        bin_hi = bin_hi.min(half_bins);

        let mut sum_sq = 0.0f32;
        let mut count = 0usize;
        for bin in &buffer[bin_lo..bin_hi] {
            let mag = bin.norm() / norm_scale;
            sum_sq += mag * mag;
            count += 1;
        }

        if count > 0 {
            let rms_mag = (sum_sq / count as f32).sqrt();
            // Gentle perceptual curve so quiet harmonics remain visible
            let perceptual = rms_mag.clamp(0.0, 1.0).powf(0.6);
            *band_out = (perceptual * 10000.0).clamp(0.0, 10000.0) as u32;
        }
    }

    bands
}

/// Central engine orchestrating duplex realtime voice sessions.
pub struct RealtimeVoiceEngine {
    conversation_core: Arc<ConversationCore>,
    tool_router: Arc<ToolRouter>,
    audio_output: Arc<dyn AudioOutputDriver>,
    capture_driver: Arc<dyn AudioCaptureDriver>,
    event_emitter: Option<Arc<EventEmitter>>,
    active_session: Arc<RwLock<Option<Arc<RealtimeVoiceSession>>>>,
    active_adapter: Arc<RwLock<Option<Arc<dyn RealtimeSessionAdapter>>>>,
    live_meta: Arc<RwLock<LiveSessionMeta>>,
    screen_share_enabled: Arc<AtomicBool>,
    frames_sent: Arc<AtomicU64>,
    frames_skipped: Arc<AtomicU64>,
    config: RealtimeEngineConfig,
    is_fallback_triggered: Arc<AtomicBool>,
}

impl RealtimeVoiceEngine {
    pub fn new(
        conversation_core: Arc<ConversationCore>,
        tool_router: Arc<ToolRouter>,
        audio_output: Arc<dyn AudioOutputDriver>,
        capture_driver: Arc<dyn AudioCaptureDriver>,
        event_emitter: Option<Arc<EventEmitter>>,
    ) -> Self {
        Self {
            conversation_core,
            tool_router,
            audio_output,
            capture_driver,
            event_emitter,
            active_session: Arc::new(RwLock::new(None)),
            active_adapter: Arc::new(RwLock::new(None)),
            live_meta: Arc::new(RwLock::new(LiveSessionMeta::default())),
            screen_share_enabled: Arc::new(AtomicBool::new(false)),
            frames_sent: Arc::new(AtomicU64::new(0)),
            frames_skipped: Arc::new(AtomicU64::new(0)),
            config: RealtimeEngineConfig::default(),
            is_fallback_triggered: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Emits a correlated voice event if event emitter is configured.
    fn emit_voice_event(
        &self,
        session: &RealtimeVoiceSession,
        turn_id: Option<&TurnId>,
        payload: VoicePayload,
    ) {
        if let Some(ref emitter) = self.event_emitter {
            let mut correlation = EventCorrelation::for_voice(
                session.id.to_string(),
                Some(session.conversation_id.to_string()),
            );
            if let Some(tid) = turn_id {
                correlation.turn_id = Some(tid.to_string());
            }
            let _ = emitter.emit_payload(correlation, EdithPayload::Voice(payload));
        }
    }

    /// Returns a snapshot of the current Live S2S session status.
    pub async fn status(&self) -> LiveSessionStatus {
        let session_id = {
            let s = self.active_session.read().await;
            s.as_ref().map(|sess| sess.id.to_string())
        };
        let meta = self.live_meta.read().await.clone();
        LiveSessionStatus {
            active: session_id.is_some(),
            session_id,
            provider: meta.provider,
            model: meta.model,
            mode: meta.mode,
            state: meta.state,
            screen_share: self.screen_share_enabled.load(Ordering::Relaxed),
            frames_sent: self.frames_sent.load(Ordering::Relaxed),
            frames_skipped: self.frames_skipped.load(Ordering::Relaxed),
            error: meta.error,
        }
    }

    /// Toggles live change-gated screen sharing during an active session.
    pub async fn set_screen_share(&self, enabled: bool) {
        self.screen_share_enabled.store(enabled, Ordering::Relaxed);
    }

    /// Updates the session mode metadata (e.g. "voice", "vision", "assistant").
    pub async fn set_mode(&self, mode: String) {
        let mut meta = self.live_meta.write().await;
        meta.mode = mode;
    }

    /// Sends an explicit user text turn to the currently active realtime adapter.
    pub async fn send_text(&self, text: String) -> Result<(), VoiceError> {
        let adapter_opt = self.active_adapter.read().await.clone();
        let adapter = adapter_opt.ok_or_else(|| {
            VoiceError::ProviderUnavailable("No active realtime voice session".to_string())
        })?;
        adapter.send_text_turn(text, None).await
    }

    /// Authoritatively allocates or retrieves the active conversational turn in ConversationCore.
    pub async fn ensure_active_turn(
        &self,
        session: &RealtimeVoiceSession,
    ) -> Result<TurnId, VoiceError> {
        let mut turn_lock = session.active_turn_id.write().await;
        if let Some(ref tid) = *turn_lock {
            return Ok(tid.clone());
        }

        // Request authoritative turn directly from ConversationCore
        let turn_id = self
            .conversation_core
            .start_realtime_turn(
                &session.conversation_id.to_string(),
                Some(session.provider_id.clone()),
                None,
            )
            .await
            .map_err(|e| {
                VoiceError::Internal(format!("ConversationCore turn creation failed: {}", e))
            })?;

        *turn_lock = Some(turn_id.clone());
        Ok(turn_id)
    }

    /// Finalizes the active turn in ConversationCore with completed user transcript and assistant response.
    pub async fn finalize_active_turn(
        &self,
        session: &RealtimeVoiceSession,
        user_transcript: Option<String>,
        assistant_response: Option<String>,
    ) -> Result<(), VoiceError> {
        let mut turn_lock = session.active_turn_id.write().await;
        if let Some(tid) = turn_lock.take() {
            self.conversation_core
                .complete_realtime_turn(&tid, user_transcript, assistant_response)
                .await
                .map_err(|e| VoiceError::Internal(format!("Failed to finalize turn: {}", e)))?;
        }
        Ok(())
    }

    /// Cancels the active turn in ConversationCore.
    pub async fn cancel_active_turn(
        &self,
        session: &RealtimeVoiceSession,
        reason: &str,
    ) -> Result<(), VoiceError> {
        let mut turn_lock = session.active_turn_id.write().await;
        if let Some(tid) = turn_lock.take() {
            let _ = self
                .conversation_core
                .cancel_turn(&tid, Some(reason.to_string()))
                .await;
        }
        Ok(())
    }

    /// Commences a new realtime duplex session.
    pub async fn start_session(
        &self,
        conversation_id: ConversationId,
        provider_id: impl Into<String>,
        adapter: Arc<dyn RealtimeSessionAdapter>,
    ) -> Result<VoiceSessionId, VoiceError> {
        // Detach any previous session without holding active_session lock across .await points
        let prev_session = {
            let mut lock = self.active_session.write().await;
            lock.take()
        };

        if let Some(prev) = prev_session {
            prev.cancellation_token.cancel();
            let _ = self.cancel_active_turn(&prev, "new_session_started").await;
            let _ = self.capture_driver.cancel_capture();
            let _ = self.audio_output.stop();
        }

        let prov = provider_id.into();
        let session = Arc::new(RealtimeVoiceSession::new(
            conversation_id,
            prov.clone(),
            "realtime_stream",
        ));
        let session_id = session.id.clone();

        // Bind shared atomic generation counter so live adapters stamp inbound frames accurately
        adapter.set_generation_counter(Arc::clone(&session.active_generation_id));

        // 1. Acquire single authoritative microphone capture
        self.capture_driver.start_capture(&session_id)?;

        // 2. Store active session & adapter under brief locks
        {
            let mut lock = self.active_session.write().await;
            *lock = Some(Arc::clone(&session));
        }
        {
            let mut lock = self.active_adapter.write().await;
            *lock = Some(Arc::clone(&adapter));
        }
        {
            let mut meta = self.live_meta.write().await;
            meta.provider = Some(prov.clone());
            meta.state = "listening".to_string();
            meta.error = None;
        }
        self.is_fallback_triggered.store(false, Ordering::SeqCst);

        self.emit_voice_event(
            &session,
            None,
            VoicePayload::SessionStarted {
                session_id: session_id.to_string(),
            },
        );

        self.emit_voice_event(
            &session,
            None,
            VoicePayload::RealtimeConnected {
                provider: prov,
                transport: session.transport_type.clone(),
            },
        );

        self.emit_voice_event(
            &session,
            None,
            VoicePayload::StateChanged {
                state: "listening".to_string(),
                decibel: None,
            },
        );

        // 3. Spawn event processing and output loop
        let engine_self = self.clone_for_task();
        let session_clone = Arc::clone(&session);
        let adapter_clone = Arc::clone(&adapter);

        tokio::spawn(async move {
            engine_self
                .run_event_loop(session_clone, adapter_clone)
                .await;
        });

        Ok(session_id)
    }

    /// Commences a live realtime duplex session with dedicated `cpal` 20ms microphone capture
    /// pump and optional change-gated `<=1fps` screen-share frame pump.
    pub async fn start_live_session_with_screen(
        &self,
        conversation_id: ConversationId,
        provider_id: impl Into<String>,
        model_id: Option<String>,
        mode: impl Into<String>,
        screen_share: bool,
        adapter: Arc<dyn RealtimeSessionAdapter>,
    ) -> Result<VoiceSessionId, VoiceError> {
        let prov = provider_id.into();
        let mode_str = mode.into();
        self.frames_sent.store(0, Ordering::Relaxed);
        self.frames_skipped.store(0, Ordering::Relaxed);
        self.screen_share_enabled
            .store(screen_share, Ordering::Relaxed);
        crate::voice::wake_word::GLOBAL_WAKE_WORD_SVC.set_paused(true);

        let session_id = match self
            .start_session(conversation_id, prov.clone(), Arc::clone(&adapter))
            .await
        {
            Ok(id) => id,
            Err(e) => {
                crate::voice::wake_word::GLOBAL_WAKE_WORD_SVC.set_paused(false);
                return Err(e);
            }
        };

        {
            let mut meta = self.live_meta.write().await;
            meta.provider = Some(prov);
            meta.model = model_id;
            meta.mode = mode_str;
            meta.state = "listening".to_string();
            meta.error = None;
        }

        let session_opt = self.active_session.read().await.clone();
        if let Some(session) = session_opt {
            // Spawn dedicated cpal microphone capture pump (20ms PCM frames)
            let engine_mic = self.clone_for_task();
            let session_mic = Arc::clone(&session);
            let adapter_mic = Arc::clone(&adapter);
            tokio::spawn(async move {
                run_live_mic_pump(engine_mic, session_mic, adapter_mic).await;
            });

            // Spawn adaptive change-gated <=1fps screen-share pump
            let engine_scr = self.clone_for_task();
            let session_scr = Arc::clone(&session);
            let adapter_scr = Arc::clone(&adapter);
            tokio::spawn(async move {
                run_screen_share_pump(engine_scr, session_scr, adapter_scr).await;
            });
        }

        Ok(session_id)
    }

    /// Handles continuous streaming events arriving from the provider session adapter.
    async fn run_event_loop(
        &self,
        session: Arc<RealtimeVoiceSession>,
        adapter: Arc<dyn RealtimeSessionAdapter>,
    ) {
        let mut accumulated_transcript = String::new();
        let mut accumulated_assistant = String::new();

        while !session.cancellation_token.is_cancelled() {
            let next_res = tokio::select! {
                _ = async {
                    while !session.cancellation_token.is_cancelled() {
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                } => {
                    break;
                }
                res = adapter.next_event() => res,
            };

            match next_res {
                Ok(Some(event)) => match event {
                    RealtimeProviderEvent::Connected => {
                        {
                            let mut meta = self.live_meta.write().await;
                            meta.state = "listening".to_string();
                            meta.error = None;
                        }
                        self.emit_voice_event(
                            &session,
                            None,
                            VoicePayload::RealtimeConnected {
                                provider: session.provider_id.clone(),
                                transport: session.transport_type.clone(),
                            },
                        );
                    }
                    RealtimeProviderEvent::TranscriptDelta { text, is_final } => {
                        let active_tid = match self.ensure_active_turn(&session).await {
                            Ok(tid) => tid,
                            Err(_) => continue,
                        };

                        accumulated_transcript.push_str(&text);
                        self.emit_voice_event(
                            &session,
                            Some(&active_tid),
                            VoicePayload::TranscriptDelta {
                                text: text.clone(),
                                is_final,
                                role: Some("user".to_string()),
                            },
                        );
                    }
                    RealtimeProviderEvent::AssistantTranscriptDelta { text, is_final } => {
                        let active_tid = match self.ensure_active_turn(&session).await {
                            Ok(tid) => tid,
                            Err(_) => continue,
                        };

                        accumulated_assistant.push_str(&text);
                        {
                            let mut meta = self.live_meta.write().await;
                            meta.state = "speaking".to_string();
                        }
                        if !text.is_empty() || is_final {
                            self.emit_voice_event(
                                &session,
                                Some(&active_tid),
                                VoicePayload::TranscriptDelta {
                                    text,
                                    is_final,
                                    role: Some("assistant".to_string()),
                                },
                            );
                        }
                    }
                    RealtimeProviderEvent::AudioDelta { frame } => {
                        // Dual Backpressure Rule A: Obsolete Assistant Frame Discard
                        let current_gen = session.current_generation();
                        if frame.generation_id < current_gen {
                            continue;
                        }

                        let active_tid = match self.ensure_active_turn(&session).await {
                            Ok(tid) => tid,
                            Err(_) => continue,
                        };

                        {
                            let mut meta = self.live_meta.write().await;
                            meta.state = "speaking".to_string();
                        }

                        let duration = frame.duration_ms();
                        let seq = frame.sequence;

                        self.emit_voice_event(
                            &session,
                            Some(&active_tid),
                            VoicePayload::AssistantAudioDelta {
                                sequence: seq,
                                duration_ms: duration,
                            },
                        );

                        // Real FFT 8-band log-spaced spectral visualizer energy for assistant speech
                        let rms = frame.rms_energy();
                        let peak = frame.samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
                        let bands_bp = compute_spectral_bands(&frame.samples, frame.sample_rate);
                        let rms_bp = (rms * 10000.0).clamp(0.0, 10000.0) as u32;
                        let peak_bp = (peak * 10000.0).clamp(0.0, 10000.0) as u32;

                        self.emit_voice_event(
                            &session,
                            Some(&active_tid),
                            VoicePayload::VisualizerEnergy {
                                rms: rms_bp,
                                peak: peak_bp,
                                bands: bands_bp,
                                is_speech: true,
                                direction: "output".to_string(),
                            },
                        );

                        // Direct streaming to single authoritative hardware audio sink
                        let _ = self
                            .audio_output
                            .play(frame.to_audio_buffer(), session.id.clone());
                    }
                    RealtimeProviderEvent::ToolCall {
                        call_id,
                        tool_name,
                        arguments,
                    } => {
                        let active_tid = match self.ensure_active_turn(&session).await {
                            Ok(tid) => tid,
                            Err(_) => continue,
                        };

                        {
                            let mut meta = self.live_meta.write().await;
                            meta.state = "acting".to_string();
                        }

                        // Realtime Tool Calling Invariant: Strict execution through Universal Tool Runtime
                        let exec_id = format!("exec_{}", uuid::Uuid::new_v4());
                        let mut correlation = EventCorrelation::for_voice(
                            session.id.to_string(),
                            Some(session.conversation_id.to_string()),
                        );
                        correlation.turn_id = Some(active_tid.to_string());
                        correlation.tool_execution_id = Some(exec_id.clone());

                        let tool_request = ToolRequest::new(tool_name, arguments, correlation)
                            .with_execution_id(ToolExecutionId::from_string(exec_id));

                        // Dispatch to ToolRouter with full PolicyEngine gating
                        let result = self.tool_router.execute(tool_request).await;

                        // Return result to provider
                        let _ = adapter.send_tool_result(call_id, result).await;
                    }
                    RealtimeProviderEvent::Interrupted { reason } => {
                        self.handle_barge_in(&session, adapter.as_ref(), &reason)
                            .await;
                        let mut meta = self.live_meta.write().await;
                        meta.state = "listening".to_string();
                    }
                    RealtimeProviderEvent::TurnComplete => {
                        let u_text = if accumulated_transcript.is_empty() {
                            None
                        } else {
                            Some(accumulated_transcript.clone())
                        };
                        let a_text = if accumulated_assistant.is_empty() {
                            None
                        } else {
                            Some(accumulated_assistant.clone())
                        };

                        let _ = self.finalize_active_turn(&session, u_text, a_text).await;

                        accumulated_transcript.clear();
                        accumulated_assistant.clear();

                        let mut meta = self.live_meta.write().await;
                        meta.state = "listening".to_string();
                    }
                    RealtimeProviderEvent::Error { message } => {
                        {
                            let mut meta = self.live_meta.write().await;
                            meta.error = Some(message.clone());
                        }
                        self.emit_voice_event(
                            &session,
                            None,
                            VoicePayload::RealtimeError { error: message },
                        );
                    }
                },
                Ok(None) => break,
                Err(e) => {
                    let msg = format!("Transport error: {}", e);
                    {
                        let mut meta = self.live_meta.write().await;
                        meta.state = "error".to_string();
                        meta.error = Some(msg.clone());
                    }
                    self.emit_voice_event(&session, None, VoicePayload::RealtimeError { error: msg });
                    break;
                }
            }
        }

        // Close provider adapter and teardown turn/resources cleanly on exit
        session.cancellation_token.cancel();
        let _ = adapter.close();
        let _ = self.cancel_active_turn(&session, "session_ended").await;

        let cleared_active = {
            let mut lock = self.active_session.write().await;
            if lock
                .as_ref()
                .is_some_and(|active| active.id == session.id)
            {
                lock.take();
                true
            } else {
                false
            }
        };
        if cleared_active {
            {
                let mut a_lock = self.active_adapter.write().await;
                a_lock.take();
            }
            self.screen_share_enabled.store(false, Ordering::Relaxed);
            {
                let mut meta = self.live_meta.write().await;
                if meta.state != "error" {
                    meta.state = "idle".to_string();
                }
            }
            let _ = self.capture_driver.cancel_capture();
            let _ = self.audio_output.stop();
            crate::voice::wake_word::GLOBAL_WAKE_WORD_SVC.set_paused(false);
        }
    }

    /// Executes low-latency barge-in interruption.
    pub async fn handle_barge_in(
        &self,
        session: &RealtimeVoiceSession,
        adapter: &dyn RealtimeSessionAdapter,
        reason: &str,
    ) {
        // 1. Increment generation atomically — all queued or pending output frames are instantly invalid
        let _ = session.increment_generation();

        // 2. Halt soundcard output immediately
        let _ = self.audio_output.stop();

        // 3. Cancel active turn in ConversationCore
        let _ = self.cancel_active_turn(session, reason).await;

        // 4. Notify provider adapter
        let _ = adapter.interrupt();

        // 5. Emit barge-in events
        self.emit_voice_event(
            session,
            None,
            VoicePayload::BargeInTriggered {
                interrupted_source: "realtime_assistant_speech".to_string(),
            },
        );

        self.emit_voice_event(
            session,
            None,
            VoicePayload::RealtimeInterrupted {
                reason: reason.to_string(),
            },
        );
    }

    /// Dispatches captured microphone audio frame with dual backpressure enforcement.
    pub async fn dispatch_input_frame(
        &self,
        session: &RealtimeVoiceSession,
        adapter: &dyn RealtimeSessionAdapter,
        samples: Vec<f32>,
        sample_rate: u32,
    ) -> Result<(), VoiceError> {
        if session.cancellation_token.is_cancelled() {
            return Ok(());
        }

        let seq = session.next_input_sequence();
        let frame = AudioFrame::new(
            session.id.clone(),
            seq,
            session.elapsed_ms(),
            sample_rate,
            1,
            samples,
            FrameDirection::Input,
            session.current_generation(),
        );

        // Real FFT 8-band spectral visualizer energy for live microphone speech
        let rms = frame.rms_energy();
        let peak = frame.samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        let bands_bp = compute_spectral_bands(&frame.samples, frame.sample_rate);
        let is_speech = rms >= 0.02;

        let rms_bp = (rms * 10000.0).clamp(0.0, 10000.0) as u32;
        let peak_bp = (peak * 10000.0).clamp(0.0, 10000.0) as u32;

        self.emit_voice_event(
            session,
            None,
            VoicePayload::VisualizerEnergy {
                rms: rms_bp,
                peak: peak_bp,
                bands: bands_bp,
                is_speech,
                direction: "input".to_string(),
            },
        );

        // Send outbound with timeout to avoid stalling on network slowdown
        let send_res = tokio::time::timeout(
            Duration::from_millis(self.config.backpressure_timeout_ms),
            adapter.send_audio(frame),
        )
        .await;

        match send_res {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                // Dual Backpressure Rule B: Buffer Saturation & Explicit Stream Discontinuity
                self.emit_voice_event(
                    session,
                    None,
                    VoicePayload::RealtimeError {
                        error: "Network backpressure exceeded: input audio buffer saturated"
                            .to_string(),
                    },
                );

                // Invalidate current in-flight turn
                let _ = self
                    .cancel_active_turn(session, "input_buffer_saturation")
                    .await;

                // Signal fallback if backpressure continues
                self.is_fallback_triggered.store(true, Ordering::SeqCst);
                self.emit_voice_event(
                    session,
                    None,
                    VoicePayload::RealtimeFallbackTriggered {
                        reason: "persistent_input_backpressure".to_string(),
                    },
                );

                Err(VoiceError::Internal(
                    "Input stream backpressure timeout; stream discontinuity triggered".to_string(),
                ))
            }
        }
    }

    /// Halts active session and releases capture and playback devices.
    pub async fn stop_session(&self) -> Result<(), VoiceError> {
        let session_opt = {
            let mut lock = self.active_session.write().await;
            lock.take()
        };
        let adapter_opt = {
            let mut lock = self.active_adapter.write().await;
            lock.take()
        };
        self.screen_share_enabled.store(false, Ordering::Relaxed);
        crate::voice::wake_word::GLOBAL_WAKE_WORD_SVC.set_paused(false);
        {
            let mut meta = self.live_meta.write().await;
            meta.state = "idle".to_string();
        }
        if let Some(adapter) = adapter_opt {
            let _ = adapter.close();
        }
        if let Some(session) = session_opt {
            session.cancellation_token.cancel();
            let _ = self
                .cancel_active_turn(&session, "session_stopped_by_user")
                .await;
            let _ = self.capture_driver.cancel_capture();
            let _ = self.audio_output.stop();

            self.emit_voice_event(
                &session,
                None,
                VoicePayload::SessionEnded {
                    session_id: session.id.to_string(),
                    reason: Some("stopped_by_user".to_string()),
                },
            );
        }
        Ok(())
    }

    /// Returns whether the engine has flagged a need to fall back to Phase 9.
    pub fn is_fallback_needed(&self) -> bool {
        self.is_fallback_triggered.load(Ordering::SeqCst)
    }

    /// Active session reader.
    pub fn active_session(&self) -> &Arc<RwLock<Option<Arc<RealtimeVoiceSession>>>> {
        &self.active_session
    }

    /// Sets custom engine configuration.
    pub fn with_config(mut self, config: RealtimeEngineConfig) -> Self {
        self.config = config;
        self
    }

    pub fn tool_router(&self) -> &Arc<ToolRouter> {
        &self.tool_router
    }

    pub fn audio_output(&self) -> &Arc<dyn AudioOutputDriver> {
        &self.audio_output
    }

    pub fn capture_driver(&self) -> &Arc<dyn AudioCaptureDriver> {
        &self.capture_driver
    }

    pub fn config_mut(&mut self) -> &mut RealtimeEngineConfig {
        &mut self.config
    }

    /// Clones internal references to pass into spawned worker tasks.
    fn clone_for_task(&self) -> Self {
        Self {
            conversation_core: Arc::clone(&self.conversation_core),
            tool_router: Arc::clone(&self.tool_router),
            audio_output: Arc::clone(&self.audio_output),
            capture_driver: Arc::clone(&self.capture_driver),
            event_emitter: self.event_emitter.clone(),
            active_session: Arc::clone(&self.active_session),
            active_adapter: Arc::clone(&self.active_adapter),
            live_meta: Arc::clone(&self.live_meta),
            screen_share_enabled: Arc::clone(&self.screen_share_enabled),
            frames_sent: Arc::clone(&self.frames_sent),
            frames_skipped: Arc::clone(&self.frames_skipped),
            config: self.config.clone(),
            is_fallback_triggered: Arc::clone(&self.is_fallback_triggered),
        }
    }
}

/// Continuously captures 20ms mono PCM chunks from the default `cpal` microphone
/// (never panicking inside audio callbacks) and forwards them into `dispatch_input_frame`.
async fn run_live_mic_pump(
    engine: RealtimeVoiceEngine,
    session: Arc<RealtimeVoiceSession>,
    adapter: Arc<dyn RealtimeSessionAdapter>,
) {
    let ring = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(16000)));
    let sample_rate_cell = Arc::new(AtomicU64::new(0));
    let mic_err = Arc::new(Mutex::new(Option::<String>::None));

    let ring_thread = Arc::clone(&ring);
    let sr_thread = Arc::clone(&sample_rate_cell);
    let err_thread = Arc::clone(&mic_err);
    let cancel_thread = session.cancellation_token.clone();

    let capture_handle = tokio::task::spawn_blocking(move || {
        let host = rodio::cpal::default_host();
        let device = match host.default_input_device() {
            Some(d) => d,
            None => {
                if let Ok(mut g) = err_thread.lock() {
                    *g = Some("No default microphone found".to_string());
                }
                return;
            }
        };

        let config = match device.default_input_config() {
            Ok(c) => c,
            Err(e) => {
                if let Ok(mut g) = err_thread.lock() {
                    *g = Some(format!("Mic config error: {}", e));
                }
                return;
            }
        };

        let sr = config.sample_rate();
        let channels = (config.channels() as usize).max(1);
        let max_buf = (sr as usize).saturating_mul(2);
        sr_thread.store(sr as u64, Ordering::Relaxed);

        let err_fn = {
            let err_cb = Arc::clone(&err_thread);
            move |err| {
                if let Ok(mut g) = err_cb.lock() {
                    *g = Some(format!("Mic stream error: {}", err));
                }
            }
        };

        let ring_cb = Arc::clone(&ring_thread);
        let stream = match config.sample_format() {
            SampleFormat::F32 => device.build_input_stream(
                &config.into(),
                move |data: &[f32], _| {
                    if let Ok(mut buf) = ring_cb.try_lock() {
                        for frame in data.chunks(channels) {
                            let mono = frame.iter().sum::<f32>() / channels as f32;
                            if buf.len() >= max_buf {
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
                            if buf.len() >= max_buf {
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
                            if buf.len() >= max_buf {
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
                            if buf.len() >= max_buf {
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
                if let Ok(mut g) = err_thread.lock() {
                    *g = Some(format!("Unsupported mic sample format: {:?}", other));
                }
                return;
            }
        };

        let stream = match stream {
            Ok(s) => s,
            Err(e) => {
                if let Ok(mut g) = err_thread.lock() {
                    *g = Some(format!("Failed to build mic stream: {}", e));
                }
                return;
            }
        };

        if let Err(e) = stream.play() {
            if let Ok(mut g) = err_thread.lock() {
                *g = Some(format!("Failed to start mic stream: {}", e));
            }
            return;
        }

        while !cancel_thread.is_cancelled() {
            std::thread::sleep(Duration::from_millis(25));
        }
        drop(stream);
    });

    'pump: while !session.cancellation_token.is_cancelled() {
        tokio::time::sleep(Duration::from_millis(20)).await;

        let pending_err = {
            let mut guard = mic_err.lock().unwrap_or_else(|e| e.into_inner());
            guard.take()
        };
        if let Some(err_msg) = pending_err {
            {
                let mut meta = engine.live_meta.write().await;
                meta.error = Some(err_msg.clone());
            }
            engine.emit_voice_event(
                &session,
                None,
                VoicePayload::RealtimeError { error: err_msg },
            );
        }

        let sr = sample_rate_cell.load(Ordering::Relaxed) as u32;
        if sr == 0 {
            continue;
        }
        let chunk_len = ((sr as usize) / 50).max(160); // 20ms frame

        loop {
            let chunk: Option<Vec<f32>> = {
                let mut buf = ring.lock().unwrap_or_else(|e| e.into_inner());
                if buf.len() >= chunk_len {
                    Some(buf.drain(0..chunk_len).collect())
                } else {
                    None
                }
            };

            let Some(samples) = chunk else {
                break;
            };

            if engine
                .dispatch_input_frame(&session, adapter.as_ref(), samples, sr)
                .await
                .is_err()
            {
                session.cancellation_token.cancel();
                break 'pump;
            }
        }
    }

    let _ = capture_handle.await;
}

/// Polls the primary display while `screen_share_enabled` is true and streams
/// change-gated <=1fps JPEG frames into the active realtime adapter.
async fn run_screen_share_pump(
    engine: RealtimeVoiceEngine,
    session: Arc<RealtimeVoiceSession>,
    adapter: Arc<dyn RealtimeSessionAdapter>,
) {
    let mut gate = FrameGate::new();

    while !session.cancellation_token.is_cancelled() {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if !engine.screen_share_enabled.load(Ordering::Relaxed) {
            continue;
        }

        let is_busy = {
            let meta = engine.live_meta.read().await;
            matches!(meta.state.as_str(), "speaking" | "acting" | "processing")
        };

        let capture_res = tokio::task::spawn_blocking(capture_primary_screen).await;
        let img = match capture_res {
            Ok(Ok(i)) => i,
            _ => continue,
        };

        let should_send = gate.should_send(&img, is_busy);
        engine
            .frames_sent
            .store(gate.frames_sent(), Ordering::Relaxed);
        engine
            .frames_skipped
            .store(gate.frames_skipped(), Ordering::Relaxed);

        if !should_send {
            continue;
        }

        let jpeg_res = tokio::task::spawn_blocking(move || {
            FrameGate::encode_jpeg(&img, DEFAULT_MAX_EDGE, DEFAULT_JPEG_QUALITY)
        })
        .await;

        if let Ok(Ok(jpeg)) = jpeg_res {
            let _ = adapter.send_image_frame(jpeg, None).await;
        }
    }
}

#[cfg(test)]
mod spectral_tests {
    use super::compute_spectral_bands;
    use std::f32::consts::PI;

    #[test]
    fn test_compute_spectral_bands_distinguishes_low_vs_high_freq() {
        let sr = 16_000u32;
        let n = 1024usize;
        let low_tone: Vec<f32> = (0..n)
            .map(|i| 0.5 * (2.0 * PI * 250.0 * i as f32 / sr as f32).sin())
            .collect();
        let high_tone: Vec<f32> = (0..n)
            .map(|i| 0.5 * (2.0 * PI * 5000.0 * i as f32 / sr as f32).sin())
            .collect();

        let low_bands = compute_spectral_bands(&low_tone, sr);
        let high_bands = compute_spectral_bands(&high_tone, sr);

        let low_peak_idx = low_bands
            .iter()
            .enumerate()
            .max_by_key(|(_, &v)| v)
            .unwrap()
            .0;
        let high_peak_idx = high_bands
            .iter()
            .enumerate()
            .max_by_key(|(_, &v)| v)
            .unwrap()
            .0;

        assert!(low_peak_idx <= 3, "low tone peaked at band {}", low_peak_idx);
        assert!(high_peak_idx >= 5, "high tone peaked at band {}", high_peak_idx);
    }
}
