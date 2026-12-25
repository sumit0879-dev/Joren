import React, { useState, useEffect, useRef } from 'react';
import {
  Monitor,
  MonitorOff,
  Hash,
  Eraser,
  Mic,
  MicOff,
  Send,
  Keyboard,
  Shield,
  MousePointerClick,
  Eye,
  Volume2,
  X,
  ArrowRight,
  Radio,
  Square,
  Check,
  Loader2,
} from 'lucide-react';
import { useApp } from '../context/AppContext';
import { ArcReactor, type VoiceOrbStatus } from '../components/ArcReactor';
import * as tauriService from '../services/tauri';
import type { ControlMode } from '../types';

const PROVIDER_META: Record<
  string,
  { short: string; liveLabel: string; keyField: string; placeholder: string }
> = {
  gemini: {
    short: 'Gemini',
    liveLabel: 'Google Gemini Live',
    keyField: 'apiKey_gemini',
    placeholder: 'AIzaSy…',
  },
  openai: {
    short: 'OpenAI',
    liveLabel: 'OpenAI Realtime',
    keyField: 'apiKey_openai',
    placeholder: 'sk-proj-…',
  },
  openrouter: {
    short: 'OpenRouter',
    liveLabel: 'OpenRouter Live',
    keyField: 'apiKey_openrouter',
    placeholder: 'sk-or-v1-…',
  },
};

const MODE_OPTIONS: Array<{
  id: ControlMode;
  label: string;
  desc: string;
  icon: React.ComponentType<{ className?: string }>;
}> = [
  { id: 'guide', label: 'Guide', desc: 'Draws arrows & boxes, never clicks', icon: Eye },
  { id: 'background', label: 'Background', desc: 'Uses UI Automation, cursor stays yours', icon: Shield },
  { id: 'execute', label: 'Execute', desc: 'Full desktop control with Esc stop', icon: MousePointerClick },
];

export const VoiceStageView: React.FC = () => {
  const {
    settings,
    updateSetting,
    setActiveTab,
    isSpeaking,
    isRecording,
    toggleRecording,
    liveStatus,
    liveTranscript,
    clearLiveTranscript,
    startLive,
    stopLive,
    toggleScreenShare,
    sendLiveText,
    controlMode,
    setControlMode,
    wakeEnrollment,
    refreshWakeEnrollment,
    overlayState,
    toggleOverlayNumbers,
    clearOverlay,
    lastLiveAction,
    showToast,
  } = useApp();

  const [isComposerOpen, setIsComposerOpen] = useState(false);
  const [typedInput, setTypedInput] = useState('');
  const [isEnrolling, setIsEnrolling] = useState(false);
  const [enrollProgress, setEnrollProgress] = useState(0);
  const transcriptEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    transcriptEndRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' });
  }, [liveTranscript]);

  const activeProviderId = ['gemini', 'openai', 'openrouter'].includes(settings.selectedProvider)
    ? settings.selectedProvider
    : 'gemini';
  const activeMeta = PROVIDER_META[activeProviderId] || PROVIDER_META.gemini;
  const hasActiveKey = Boolean(settings[activeMeta.keyField]?.trim());

  const orbStatus: VoiceOrbStatus = (() => {
    if (liveStatus.state === 'error') return 'error';
    if (isRecording) return 'listening';
    if (isSpeaking || liveStatus.state === 'speaking') return 'speaking';
    if (liveStatus.state === 'acting' || liveStatus.state === 'connecting') return 'acting';
    if (liveStatus.active) return 'listening';
    return 'idle';
  })();

  const statusCopy = (() => {
    if (liveStatus.state === 'error') {
      return liveStatus.lastError || 'Voice connection paused — tap to retry';
    }
    if (liveStatus.state === 'connecting') return `Connecting to ${activeMeta.liveLabel}…`;
    if (liveStatus.screenShare && liveStatus.active) {
      return lastLiveAction || 'Watching screen & guiding';
    }
    if (isSpeaking || liveStatus.state === 'speaking') return 'Speaking';
    if (liveStatus.state === 'acting') return lastLiveAction || 'Working on your request';
    if (isRecording || liveStatus.active) return 'Listening';
    return 'Say "Joren" or tap to start live voice';
  })();

  const handleOrbClick = () => {
    if (liveStatus.active) {
      stopLive();
    } else if (!hasActiveKey) {
      showToast(`Add your ${activeMeta.short} API key in Settings to start live voice.`, 'warning');
      setActiveTab('settings');
    } else {
      startLive(activeProviderId);
    }
  };

  const handleSendTyped = async (e?: React.FormEvent) => {
    e?.preventDefault();
    const trimmed = typedInput.trim();
    if (!trimmed) return;
    setTypedInput('');
    await sendLiveText(trimmed);
  };

  const captureWakeSample = async (nextIndex: number) => {
    if (!navigator.mediaDevices?.getUserMedia) {
      // Fallback sample call when mic API unavailable
      const st = await tauriService.wakeWordEnrollSample(nextIndex);
      setEnrollProgress(st.samplesCount);
      await refreshWakeEnrollment();
      return st;
    }

    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    const chunks: Blob[] = [];
    const recorder = new MediaRecorder(stream);

    await new Promise<void>((resolve, reject) => {
      recorder.ondataavailable = (ev) => {
        if (ev.data.size > 0) chunks.push(ev.data);
      };
      recorder.onerror = (ev) => reject(ev);
      recorder.onstop = () => resolve();
      recorder.start();
      setTimeout(() => {
        if (recorder.state !== 'inactive') recorder.stop();
      }, 1500);
    });

    stream.getTracks().forEach((t) => t.stop());

    let samples: number[] | undefined;
    let sampleRate: number | undefined;
    try {
      const AudioCtx = window.AudioContext || (window as any).webkitAudioContext;
      if (AudioCtx && chunks.length > 0) {
        const ctx = new AudioCtx();
        const buf = await new Blob(chunks, { type: recorder.mimeType || 'audio/webm' }).arrayBuffer();
        const decoded = await ctx.decodeAudioData(buf);
        samples = Array.from(decoded.getChannelData(0));
        sampleRate = decoded.sampleRate;
        await ctx.close();
      }
    } catch {}

    const status = await tauriService.wakeWordEnrollSample(nextIndex, samples, sampleRate);
    setEnrollProgress(status.samplesCount);
    await refreshWakeEnrollment();
    return status;
  };

  const handleEnrollTap = async () => {
    if (isEnrolling) return;
    const nextIndex = Math.min(3, (wakeEnrollment.samplesCount || enrollProgress) + 1);
    setIsEnrolling(true);
    try {
      showToast(`Recording sample ${nextIndex}/3 — say "Joren"`, 'info');
      const status = await captureWakeSample(nextIndex);
      if (status.enrolled) {
        showToast('Offline wake word "Joren" is ready', 'success');
      } else {
        showToast(`Sample ${status.samplesCount}/3 saved. Tap again for the next sample.`, 'info');
      }
    } catch (err: any) {
      showToast('Wake word enrollment failed: ' + (err?.message || err), 'error');
    } finally {
      setIsEnrolling(false);
    }
  };

  const handleSwitchProvider = async (pid: string) => {
    await updateSetting('aiMode', 'api');
    await updateSetting('selectedProvider', pid);
  };

  const recentTranscript = liveTranscript.slice(-6);
  const currentSamples = wakeEnrollment.samplesCount || enrollProgress;

  return (
    <div className="flex-1 flex flex-col bg-[#0D0E11] text-[#F3F4F6] overflow-hidden relative min-h-0">
      {/* Subtle ambient studio wash behind orb */}
      <div
        className="pointer-events-none absolute inset-x-0 top-0 h-[520px] opacity-80"
        style={{
          background:
            orbStatus === 'speaking'
              ? 'radial-gradient(ellipse 50% 45% at 50% 35%, rgba(245, 165, 36, 0.08), transparent 70%)'
              : 'radial-gradient(ellipse 50% 45% at 50% 35%, rgba(110, 123, 255, 0.09), transparent 70%)',
        }}
      />

      {/* Top minimal status line */}
      <div className="relative z-10 px-6 pt-5 pb-2 flex items-center justify-between gap-4 shrink-0">
        <div className="flex items-center gap-2.5 text-[13px] text-[#9CA3AF]">
          <span
            className={`w-2 h-2 rounded-full ${
              liveStatus.active
                ? orbStatus === 'speaking'
                  ? 'bg-[#F5A524] animate-pulse'
                  : 'bg-[#6E7BFF] animate-pulse'
                : hasActiveKey
                ? 'bg-[#34D399]'
                : 'bg-[#6B7280]'
            }`}
          />
          <span className="font-medium text-[#F3F4F6]">{activeMeta.liveLabel}</span>
          <span className="text-[#6B7280]">·</span>
          <span>
            {liveStatus.active ? 'Connected' : hasActiveKey ? 'Ready' : 'Key needed'}
          </span>
          {liveStatus.screenShare && (
            <span className="inline-flex items-center gap-1.5 ml-1 px-2 py-0.5 rounded-full bg-[#F5A524]/15 border border-[#F5A524]/30 text-[#F5A524] text-[11px] font-medium">
              <Monitor className="w-3 h-3" />
              Sharing screen
            </span>
          )}
        </div>

        {/* Provider quick-switch pills */}
        <div className="flex items-center gap-1 p-0.5 rounded-full bg-[#14161B] border border-white/[0.07]">
          {(['gemini', 'openai', 'openrouter'] as const).map((pid) => {
            const meta = PROVIDER_META[pid];
            const isSelected = activeProviderId === pid;
            const configured = Boolean(settings[meta.keyField]?.trim());
            return (
              <button
                key={pid}
                type="button"
                onClick={() => handleSwitchProvider(pid)}
                className={`px-2.5 py-1 rounded-full text-[12px] font-medium transition flex items-center gap-1.5 cursor-pointer ${
                  isSelected
                    ? 'bg-[#1C1F26] text-[#F3F4F6] border border-white/[0.1]'
                    : 'text-[#9CA3AF] hover:text-[#F3F4F6] border border-transparent'
                }`}
              >
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    configured ? 'bg-[#34D399]' : 'bg-[#6B7280]'
                  }`}
                />
                <span>{meta.short}</span>
              </button>
            );
          })}
        </div>
      </div>

      {/* Inline missing-key callout */}
      {!hasActiveKey && (
        <div className="relative z-10 mx-auto mt-2 px-4 py-2 rounded-full bg-[#14161B] border border-white/[0.09] flex items-center gap-3 text-[12px] text-[#9CA3AF] shrink-0">
          <span>No {activeMeta.short} API key saved yet.</span>
          <button
            type="button"
            onClick={() => setActiveTab('settings')}
            className="text-[#8C96FF] hover:text-[#A5ADFF] font-medium inline-flex items-center gap-1 cursor-pointer"
          >
            <span>Add {activeMeta.short} key</span>
            <ArrowRight className="w-3.5 h-3.5" />
          </button>
        </div>
      )}

      {/* Center Stage: Hero Orb + Status Copy + Transcript */}
      <div className="relative z-10 flex-1 flex flex-col items-center justify-center px-6 min-h-0 overflow-y-auto custom-scrollbar">
        <div className="flex flex-col items-center max-w-2xl w-full py-4">
          <ArcReactor
            variant="lg"
            size={240}
            status={orbStatus}
            isListening={isRecording || (liveStatus.active && liveStatus.state === 'listening')}
            onTriggerMic={handleOrbClick}
          />

          <p className="mt-4 text-[15px] font-medium text-[#F3F4F6] text-center min-h-[24px]">
            {statusCopy}
          </p>

          {/* Primary Action & Control Dock */}
          <div className="mt-6 flex flex-col items-center gap-3 w-full">
            <div className="flex flex-wrap items-center justify-center gap-2">
              {/* Primary Live Toggle Pill */}
              {liveStatus.active ? (
                <button
                  type="button"
                  onClick={stopLive}
                  className="h-10 px-5 rounded-full bg-[#F25F5C] hover:bg-[#e54f4c] text-white text-[13px] font-medium flex items-center gap-2 transition cursor-pointer shadow-red-glow"
                >
                  <Square className="w-3.5 h-3.5 fill-current" />
                  <span>End Live</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={handleOrbClick}
                  className="h-10 px-5 rounded-full bg-[#6E7BFF] hover:bg-[#7D89FF] text-white text-[13px] font-medium flex items-center gap-2 transition cursor-pointer shadow-cyan-glow-sm"
                >
                  <Radio className="w-4 h-4" />
                  <span>Start Live</span>
                </button>
              )}

              {/* Mode Segmented Control */}
              <div
                className="flex items-center p-1 rounded-full bg-[#14161B] border border-white/[0.08]"
                role="radiogroup"
                aria-label="Desktop control mode"
              >
                {MODE_OPTIONS.map((opt) => {
                  const Icon = opt.icon;
                  const active = controlMode === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      role="radio"
                      aria-checked={active}
                      onClick={() => setControlMode(opt.id)}
                      title={opt.desc}
                      className={`h-8 px-3 rounded-full text-[12px] font-medium flex items-center gap-1.5 transition cursor-pointer ${
                        active
                          ? opt.id === 'execute'
                            ? 'bg-[#F5A524]/18 text-[#F5A524] border border-[#F5A524]/35'
                            : 'bg-[#1C1F26] text-[#F3F4F6] border border-white/[0.12]'
                          : 'text-[#9CA3AF] hover:text-[#F3F4F6] border border-transparent'
                      }`}
                    >
                      <Icon className="w-3.5 h-3.5" />
                      <span>{opt.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Secondary Controls Row */}
            <div className="flex flex-wrap items-center justify-center gap-2">
              <button
                type="button"
                onClick={toggleScreenShare}
                className={`h-8 px-3 rounded-full text-[12px] font-medium border flex items-center gap-1.5 transition cursor-pointer ${
                  liveStatus.screenShare
                    ? 'bg-[#F5A524]/15 border-[#F5A524]/35 text-[#F5A524]'
                    : 'bg-[#14161B] border-white/[0.07] text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26]'
                }`}
              >
                {liveStatus.screenShare ? (
                  <MonitorOff className="w-3.5 h-3.5" />
                ) : (
                  <Monitor className="w-3.5 h-3.5" />
                )}
                <span>{liveStatus.screenShare ? 'Stop Sharing' : 'Share Screen'}</span>
              </button>

              <button
                type="button"
                onClick={toggleOverlayNumbers}
                className={`h-8 px-3 rounded-full text-[12px] font-medium border flex items-center gap-1.5 transition cursor-pointer ${
                  overlayState.numbersShown
                    ? 'bg-[#6E7BFF]/15 border-[#6E7BFF]/35 text-[#C7CEFF]'
                    : 'bg-[#14161B] border-white/[0.07] text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26]'
                }`}
              >
                <Hash className="w-3.5 h-3.5" />
                <span>Number Badges (1–48)</span>
              </button>

              <button
                type="button"
                onClick={clearOverlay}
                className="h-8 px-3 rounded-full text-[12px] font-medium bg-[#14161B] border border-white/[0.07] text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] flex items-center gap-1.5 transition cursor-pointer"
              >
                <Eraser className="w-3.5 h-3.5" />
                <span>Clear Overlay</span>
              </button>

              <button
                type="button"
                onClick={() =>
                  toggleRecording((txt) => {
                    if (txt.trim()) sendLiveText(txt.trim());
                  })
                }
                className={`h-8 px-3 rounded-full text-[12px] font-medium border flex items-center gap-1.5 transition cursor-pointer ${
                  isRecording
                    ? 'bg-[#F25F5C]/15 border-[#F25F5C]/35 text-[#F25F5C]'
                    : 'bg-[#14161B] border-white/[0.07] text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26]'
                }`}
              >
                {isRecording ? <MicOff className="w-3.5 h-3.5" /> : <Mic className="w-3.5 h-3.5" />}
                <span>{isRecording ? 'Stop' : 'Push-to-Talk'}</span>
              </button>

              <button
                type="button"
                onClick={() => setIsComposerOpen((v) => !v)}
                className={`h-8 px-3 rounded-full text-[12px] font-medium border flex items-center gap-1.5 transition cursor-pointer ${
                  isComposerOpen
                    ? 'bg-[#1C1F26] border-white/[0.14] text-[#F3F4F6]'
                    : 'bg-[#14161B] border-white/[0.07] text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26]'
                }`}
              >
                <Keyboard className="w-3.5 h-3.5" />
                <span>Type</span>
              </button>
            </div>
          </div>

          {/* Live Streaming Transcript Feed */}
          {recentTranscript.length > 0 && (
            <div className="mt-6 w-full max-w-xl rounded-2xl bg-[#14161B]/80 border border-white/[0.07] p-4 space-y-3">
              <div className="flex items-center justify-between text-[11px] text-[#6B7280]">
                <span>Live captions</span>
                <button
                  type="button"
                  onClick={clearLiveTranscript}
                  className="hover:text-[#F3F4F6] transition cursor-pointer"
                >
                  Clear
                </button>
              </div>
              <div className="space-y-2.5 max-h-44 overflow-y-auto custom-scrollbar pr-1">
                {recentTranscript.map((entry) => (
                  <div
                    key={entry.id}
                    className={`flex flex-col ${
                      entry.role === 'user' ? 'items-end' : 'items-start'
                    }`}
                  >
                    <div
                      className={`max-w-[88%] px-3.5 py-2 rounded-2xl text-[13px] leading-relaxed ${
                        entry.role === 'user'
                          ? 'bg-[#6E7BFF]/15 text-[#F3F4F6] border border-[#6E7BFF]/25 rounded-br-sm'
                          : entry.role === 'system'
                          ? 'bg-transparent text-[#6B7280] text-[12px] px-0 py-0.5'
                          : 'bg-[#1C1F26] text-[#F3F4F6] border border-white/[0.06] rounded-bl-sm'
                      }`}
                    >
                      {entry.text}
                    </div>
                  </div>
                ))}
                <div ref={transcriptEndRef} />
              </div>
            </div>
          )}

          {/* Expandable mid-voice typed composer */}
          {isComposerOpen && (
            <form
              onSubmit={handleSendTyped}
              className="mt-4 w-full max-w-xl flex items-center gap-2 p-1.5 pl-4 rounded-full bg-[#14161B] border border-white/[0.1] focus-within:border-[#6E7BFF]/60 transition"
            >
              <input
                type="text"
                value={typedInput}
                onChange={(e) => setTypedInput(e.target.value)}
                placeholder="Type a message during voice…"
                autoFocus
                className="flex-1 bg-transparent text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none"
              />
              <button
                type="submit"
                disabled={!typedInput.trim()}
                aria-label="Send message"
                className="w-8 h-8 rounded-full bg-[#6E7BFF] hover:bg-[#7D89FF] text-white flex items-center justify-center transition disabled:opacity-35 cursor-pointer"
              >
                <Send className="w-3.5 h-3.5" />
              </button>
              <button
                type="button"
                onClick={() => setIsComposerOpen(false)}
                aria-label="Close text input"
                className="w-8 h-8 rounded-full text-[#6B7280] hover:text-[#F3F4F6] hover:bg-[#1C1F26] flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </form>
          )}
        </div>
      </div>

      {/* Bottom Offline "Joren" Wake Word Strip */}
      <div className="relative z-10 px-6 py-3.5 border-t border-white/[0.06] flex flex-wrap items-center justify-between gap-3 bg-[#0D0E11]/90 shrink-0">
        <div className="flex items-center gap-2.5 text-[12px]">
          <Volume2
            className={`w-4 h-4 ${
              wakeEnrollment.enrolled ? 'text-[#34D399]' : 'text-[#6B7280]'
            }`}
          />
          {wakeEnrollment.enrolled ? (
            <span className="text-[#F3F4F6]">
              Enrolled ({currentSamples}/3) · <span className="text-[#34D399]">Offline</span>
            </span>
          ) : (
            <span className="text-[#9CA3AF]">
              Not enrolled — <span className="text-[#F3F4F6]">0% cloud audio</span>
            </span>
          )}
        </div>

        <div className="flex items-center gap-2.5">
          {/* 3 progress pills */}
          <div className="flex items-center gap-1" aria-label="Enrollment progress">
            {[1, 2, 3].map((step) => {
              const filled = currentSamples >= step;
              return (
                <span
                  key={step}
                  className={`h-1.5 w-6 rounded-full transition-colors ${
                    filled ? 'bg-[#34D399]' : 'bg-[#1C1F26]'
                  }`}
                />
              );
            })}
          </div>

          {wakeEnrollment.enrolled ? (
            <button
              type="button"
              onClick={() => setActiveTab('settings')}
              className="h-7 px-3 rounded-full bg-[#14161B] hover:bg-[#1C1F26] border border-white/[0.08] text-[12px] text-[#9CA3AF] hover:text-[#F3F4F6] flex items-center gap-1.5 transition cursor-pointer"
            >
              <Check className="w-3.5 h-3.5 text-[#34D399]" />
              <span>Manage wake word</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={handleEnrollTap}
              disabled={isEnrolling}
              className="h-7 px-3 rounded-full bg-[#6E7BFF]/15 hover:bg-[#6E7BFF]/25 border border-[#6E7BFF]/35 text-[12px] font-medium text-[#C7CEFF] flex items-center gap-1.5 transition cursor-pointer disabled:opacity-60"
            >
              {isEnrolling ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Mic className="w-3.5 h-3.5" />
              )}
              <span>
                {currentSamples === 0
                  ? "Enroll 'Joren' (3 taps)"
                  : `Record sample ${Math.min(3, currentSamples + 1)}/3`}
              </span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
};
