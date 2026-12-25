import React, { createContext, useContext, useState, useEffect, useCallback, useRef } from 'react';
import type {
  ViewTab,
  Session,
  PluginWithState,
  ProviderDef,
  ProviderModel,
  CustomProvider,
  AppSettings,
  ControlMode,
  LiveSessionStatus,
  LiveTranscriptEntry,
  WakeEnrollmentStatus,
  OverlayStatus,
} from '../types';
import * as tauriService from '../services/tauri';
import { eventRouter } from '../events';

export type { LiveTranscriptEntry };

interface Toast {
  id: string;
  type: 'info' | 'success' | 'warning' | 'error';
  message: string;
}

const ALLOWED_PROVIDER_IDS = new Set(['gemini', 'openai', 'openrouter']);

const DEFAULT_LIVE_STATUS: LiveSessionStatus = {
  active: false,
  state: 'idle',
  provider: 'gemini',
  model: null,
  screenShare: false,
  sessionId: null,
  latencyMs: null,
  lastError: null,
};

const DEFAULT_WAKE_ENROLLMENT: WakeEnrollmentStatus = {
  enrolled: false,
  samplesCount: 0,
  requiredSamples: 3,
  keyword: 'Joren',
  offlineOnly: true,
  enabled: false,
};

const DEFAULT_OVERLAY_STATUS: OverlayStatus = {
  visible: false,
  activeShapes: 0,
  numbersShown: false,
  excludedFromCapture: true,
};

interface AppContextType {
  activeTab: ViewTab;
  setActiveTab: (tab: ViewTab) => void;
  sessions: Session[];
  activeSessionId: string | null;
  setActiveSessionId: (id: string | null) => void;
  settings: AppSettings;
  updateSetting: (key: string, value: string) => Promise<void>;
  providers: ProviderDef[];
  updateProviderModels: (providerId: string, models: ProviderModel[]) => Promise<void>;
  customProviders: CustomProvider[];
  addCustomProvider: (provider: CustomProvider) => Promise<void>;
  updateCustomProvider: (provider: CustomProvider) => Promise<void>;
  deleteCustomProvider: (id: string) => Promise<void>;
  plugins: PluginWithState[];
  togglePlugin: (id: string) => Promise<void>;
  refreshPlugins: () => Promise<void>;
  refreshSessions: () => Promise<void>;
  createSession: (title?: string) => Promise<string | null>;
  deleteSession: (id: string) => Promise<void>;
  renameSession: (id: string, newTitle: string) => Promise<void>;
  toasts: Toast[];
  showToast: (message: string, type?: Toast['type']) => void;
  removeToast: (id: string) => void;
  isSpeaking: boolean;
  speakText: (text: string) => Promise<void>;
  stopSpeaking: () => Promise<void>;
  isRecording: boolean;
  toggleRecording: (onTranscript: (text: string) => void) => void;
  isTelemetryOpen: boolean;
  toggleTelemetry: () => void;
  isStandbyMode: boolean;
  setIsStandbyMode: (val: boolean) => void;
  // Voice-First & Skydive Suite State
  liveStatus: LiveSessionStatus;
  liveTranscript: LiveTranscriptEntry[];
  appendLiveTranscript: (role: LiveTranscriptEntry['role'], text: string) => void;
  clearLiveTranscript: () => void;
  startLive: (providerOverride?: string) => Promise<void>;
  stopLive: () => Promise<void>;
  toggleScreenShare: () => Promise<void>;
  sendLiveText: (text: string) => Promise<void>;
  controlMode: ControlMode;
  setControlMode: (mode: ControlMode) => Promise<void>;
  wakeEnrollment: WakeEnrollmentStatus;
  refreshWakeEnrollment: () => Promise<void>;
  overlayState: OverlayStatus;
  refreshOverlayStatus: () => Promise<void>;
  toggleOverlayNumbers: () => Promise<void>;
  clearOverlay: () => Promise<void>;
  computerControl: tauriService.ComputerControlInfo | null;
  lastLiveAction: string | null;
}

const defaultSettings: AppSettings = {
  aiMode: 'api',
  selectedProvider: 'gemini',
  selectedModel: 'gemini-2.5-flash',
  temperature: '0.7',
  customInstructions:
    'You are Joren, a calm and capable desktop voice assistant. Keep spoken replies concise, natural, and clear.',
  nickname: '',
  occupation: '',
  moreAboutYou: '',
  tavilyApiKey: '',
  customProviders: '[]',
  ttsVoice: 'hi-IN-SwaraNeural',
  ttsEngine: 'cloud',
  kokoroModel: 'kokoro-v1.0.int8.onnx',
  autoSpeak: 'true',
};

const formatNow = () => {
  const now = new Date();
  return `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
};

const AppContext = createContext<AppContextType | null>(null);

export const AppProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [activeTab, setActiveTab] = useState<ViewTab>('voice');
  const [sessions, setSessions] = useState<Session[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [settings, setSettings] = useState<AppSettings>(defaultSettings);
  const [providers, setProviders] = useState<ProviderDef[]>(tauriService.DEFAULT_PROVIDERS);
  const [customProviders, setCustomProviders] = useState<CustomProvider[]>([]);
  const [plugins, setPlugins] = useState<PluginWithState[]>([]);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [isSpeaking, setIsSpeaking] = useState(false);
  const [isRecording, setIsRecording] = useState(false);
  const [isTelemetryOpen, setIsTelemetryOpen] = useState(false);
  const [isStandbyMode, setIsStandbyMode] = useState(false);

  // Voice-First & Skydive state
  const [liveStatus, setLiveStatus] = useState<LiveSessionStatus>(DEFAULT_LIVE_STATUS);
  const [liveTranscript, setLiveTranscript] = useState<LiveTranscriptEntry[]>([]);
  const [controlMode, setControlModeState] = useState<ControlMode>('guide');
  const [wakeEnrollment, setWakeEnrollment] = useState<WakeEnrollmentStatus>(DEFAULT_WAKE_ENROLLMENT);
  const [overlayState, setOverlayState] = useState<OverlayStatus>(DEFAULT_OVERLAY_STATUS);
  const [computerControl, setComputerControl] = useState<tauriService.ComputerControlInfo | null>(null);
  const [lastLiveAction, setLastLiveAction] = useState<string | null>(null);

  const mediaRecorderRef = useRef<MediaRecorder | null>(null);
  const mediaStreamRef = useRef<MediaStream | null>(null);
  const recordingTokenRef = useRef<number>(0);
  const ttsAbortControllerRef = useRef<AbortController | null>(null);

  const toggleTelemetry = useCallback(() => {
    setIsTelemetryOpen((prev) => !prev);
  }, []);

  const showToast = useCallback((message: string, type: Toast['type'] = 'info') => {
    const id = Math.random().toString(36).substring(2, 9);
    setToasts((prev) => [...prev, { id, type, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4000);
  }, []);

  const removeToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const appendLiveTranscript = useCallback((role: LiveTranscriptEntry['role'], text: string) => {
    const trimmed = text.trim();
    if (!trimmed) return;
    setLiveTranscript((prev) => {
      const next = [
        ...prev,
        {
          id: `${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
          role,
          text: trimmed,
          timestamp: formatNow(),
        },
      ];
      return next.slice(-60);
    });
  }, []);

  const clearLiveTranscript = useCallback(() => {
    setLiveTranscript([]);
  }, []);

  const refreshSessions = useCallback(async () => {
    try {
      const sess = await tauriService.getAllSessions();
      setSessions(sess);
      if (sess.length > 0 && !activeSessionId) {
        setActiveSessionId(sess[0].id);
      }
    } catch (e) {
      console.error('Failed to load sessions:', e);
    }
  }, [activeSessionId]);

  const refreshPlugins = useCallback(async () => {
    try {
      const p = await tauriService.getPlugins();
      setPlugins(p);
    } catch (e) {
      console.error('Failed to load plugins:', e);
    }
  }, []);

  const refreshWakeEnrollment = useCallback(async () => {
    try {
      const status = await tauriService.wakeWordGetEnrollmentStatus();
      setWakeEnrollment(status);
    } catch (e) {
      console.warn('Failed to refresh wake enrollment:', e);
    }
  }, []);

  const refreshOverlayStatus = useCallback(async () => {
    try {
      const status = await tauriService.overlayStatus();
      setOverlayState(status);
    } catch (e) {
      console.warn('Failed to refresh overlay status:', e);
    }
  }, []);

  const loadInitialData = useCallback(async () => {
    try {
      const savedSettings = await tauriService.getAllSettings();
      const merged: AppSettings = {
        ...defaultSettings,
        ...savedSettings,
      };

      // Cleanly migrate removed providers (groq/deepseek/together/huggingface/ollama/local) to gemini
      let needsProviderMigration = false;
      if (merged.aiMode === 'local') {
        merged.aiMode = 'api';
        needsProviderMigration = true;
      }
      if (!merged.selectedProvider || !ALLOWED_PROVIDER_IDS.has(merged.selectedProvider)) {
        merged.selectedProvider = 'gemini';
        merged.selectedModel = 'gemini-2.5-flash';
        needsProviderMigration = true;
      }

      setSettings(merged);

      if (needsProviderMigration) {
        tauriService.saveSetting('aiMode', 'api').catch(() => {});
        tauriService.saveSetting('selectedProvider', 'gemini').catch(() => {});
        tauriService.saveSetting('selectedModel', merged.selectedModel || 'gemini-2.5-flash').catch(() => {});
      }

      // Keep providers strictly scoped to the 3 Studio providers
      let baseProviders = tauriService.DEFAULT_PROVIDERS;
      try {
        const provRes = await tauriService.getProviders();
        if (provRes?.providers?.length) {
          const filtered = provRes.providers.filter((p) => ALLOWED_PROVIDER_IDS.has(p.id));
          if (filtered.length > 0) {
            baseProviders = tauriService.DEFAULT_PROVIDERS.map((def) => {
              const matched = filtered.find((f) => f.id === def.id);
              return matched ? { ...def, models: matched.models || [] } : def;
            });
          }
        }
      } catch (e) {
        console.warn('Failed to get providers from backend:', e);
      }

      baseProviders = baseProviders.map((bp) => {
        const customKey = `providerModels_${bp.id}`;
        if (savedSettings[customKey]) {
          try {
            const parsed = JSON.parse(savedSettings[customKey]);
            if (Array.isArray(parsed) && parsed.length > 0) {
              return { ...bp, models: parsed };
            }
          } catch {}
        }
        return bp;
      });

      setProviders(baseProviders);
      setCustomProviders([]);

      const [mode, wake, ovl, live, ctrl] = await Promise.all([
        tauriService.computerGetMode().catch(() => 'guide' as ControlMode),
        tauriService.wakeWordGetEnrollmentStatus().catch(() => DEFAULT_WAKE_ENROLLMENT),
        tauriService.overlayStatus().catch(() => DEFAULT_OVERLAY_STATUS),
        tauriService.realtimeVoiceStatus().catch(() => DEFAULT_LIVE_STATUS),
        tauriService.getComputerControlInfo().catch(() => null),
      ]);

      setControlModeState(mode);
      setWakeEnrollment(wake);
      setOverlayState(ovl);
      setLiveStatus((prev) => ({ ...prev, ...live, provider: live.provider || merged.selectedProvider }));
      setComputerControl(ctrl);

      await refreshPlugins();

      const sess = await tauriService.getAllSessions();
      setSessions(sess);
      if (sess.length > 0) {
        setActiveSessionId(sess[0].id);
      } else {
        const newId = 'session_' + Date.now();
        await tauriService.createSession(newId, 'Voice & Chat');
        setSessions([{ id: newId, title: 'Voice & Chat' }]);
        setActiveSessionId(newId);
      }
    } catch (err) {
      console.error('Error loading initial data:', err);
    }
  }, [refreshPlugins]);

  useEffect(() => {
    loadInitialData();
  }, [loadInitialData]);

  // Listen to backend computer control, vision steps, wake word, and realtime voice events
  useEffect(() => {
    let cancelled = false;
    const unsubs: Array<() => void> = [];

    tauriService
      .onComputerControlUpdated((info) => {
        if (cancelled) return;
        setComputerControl(info);
        if (info.control_state === 'AI_CONTROLLED') {
          setLiveStatus((prev) => (prev.active ? { ...prev, state: 'acting' } : prev));
        } else if (info.control_state === 'USER_CONTROLLED') {
          setLastLiveAction(null);
          setLiveStatus((prev) => (prev.active && prev.state === 'acting' ? { ...prev, state: 'listening' } : prev));
        }
      })
      .then((u) => (cancelled ? u() : unsubs.push(u)));

    tauriService
      .onVisionStepUpdated((step) => {
        if (cancelled) return;
        setLastLiveAction(step.action || step.thought || null);
      })
      .then((u) => (cancelled ? u() : unsubs.push(u)));

    tauriService
      .onWakeWord((evt) => {
        if (cancelled) return;
        setLastLiveAction(`Heard "${evt.wakeWord}"`);
      })
      .then((u) => (cancelled ? u() : unsubs.push(u)));

    const unsubVoice = eventRouter.onCategory('voice', (envelope) => {
      const data = envelope.payload?.data;
      if (!data) return;

      if (data.voice_event === 'duplex_state_changed') {
        const duplex = (data.data as any)?.state ?? data.data;
        setLiveStatus((prev) => {
          if (!prev.active) return prev;
          if (duplex?.output === 'assistant_speaking') return { ...prev, state: 'speaking' };
          if (duplex?.input === 'user_speaking') return { ...prev, state: 'listening' };
          if (duplex?.processing === 'tool_executing') return { ...prev, state: 'acting' };
          if (duplex?.session === 'error') return { ...prev, state: 'error' };
          return prev;
        });
      } else if (data.voice_event === 'transcript_delta') {
        const text = data.data?.text?.trim();
        if (!text) return;
        const role: LiveTranscriptEntry['role'] =
          data.data?.role === 'user' ? 'user' : 'assistant';
        const isFinal = Boolean(data.data?.is_final);
        setLiveTranscript((prev) => {
          const last = prev[prev.length - 1];
          // Merge incremental deltas for the same active speaker turn
          if (last && last.role === role && !last.id.endsWith('_final')) {
            const updatedText = isFinal && text.length >= last.text.length
              ? text
              : text.startsWith(last.text)
              ? text
              : `${last.text}${last.text.endsWith(' ') || text.startsWith(' ') ? '' : ' '}${text}`;
            const updated: LiveTranscriptEntry = {
              ...last,
              id: isFinal ? `${last.id}_final` : last.id,
              text: updatedText.trim(),
              timestamp: formatNow(),
            };
            return [...prev.slice(0, -1), updated];
          }
          const next: LiveTranscriptEntry[] = [
            ...prev,
            {
              id: `${Date.now()}_${Math.random().toString(36).slice(2, 6)}${isFinal ? '_final' : ''}`,
              role,
              text,
              timestamp: formatNow(),
            },
          ];
          return next.slice(-60);
        });
      } else if (data.voice_event === 'realtime_error') {
        const errMsg = data.data?.error || 'Realtime voice error';
        setLiveStatus((prev) => ({
          ...prev,
          state: 'error',
          lastError: errMsg,
        }));
        showToast(errMsg, 'error');
      } else if (data.voice_event === 'realtime_interrupted') {
        setLiveStatus((prev) =>
          prev.active ? { ...prev, state: 'listening' } : prev
        );
      } else if (
        data.voice_event === 'realtime_fallback_triggered' ||
        data.voice_event === 'session_ended'
      ) {
        setLiveStatus((prev) => ({
          ...prev,
          active: false,
          state: 'idle',
          screenShare: false,
          sessionId: null,
        }));
        setLastLiveAction(null);
      } else if (data.voice_event === 'session_started') {
        setLiveStatus((prev) => ({
          ...prev,
          active: true,
          state: prev.state === 'idle' || prev.state === 'connecting' ? 'listening' : prev.state,
          sessionId: data.data?.session_id ?? prev.sessionId,
          lastError: null,
        }));
      } else if (data.voice_event === 'realtime_connected') {
        setLiveStatus((prev) => ({
          ...prev,
          active: true,
          state: prev.state === 'idle' || prev.state === 'connecting' ? 'listening' : prev.state,
          provider: data.data?.provider || prev.provider,
          lastError: null,
        }));
      }
    });
    unsubs.push(unsubVoice);

    return () => {
      cancelled = true;
      unsubs.forEach((fn) => fn());
    };
  }, [showToast]);

  const updateSetting = useCallback(
    async (key: string, value: string) => {
      try {
        setSettings((prev) => ({ ...prev, [key]: value }));
        await tauriService.saveSetting(key, value);
      } catch (e: any) {
        showToast('Failed to save setting: ' + (e.message || e), 'error');
      }
    },
    [showToast]
  );

  const updateProviderModels = async (providerId: string, models: ProviderModel[]) => {
    try {
      await updateSetting(`providerModels_${providerId}`, JSON.stringify(models));
      setProviders((prev) =>
        prev.map((p) => (p.id === providerId ? { ...p, models } : p))
      );
    } catch (err: any) {
      showToast('Failed to update models: ' + (err.message || err), 'error');
    }
  };

  const addCustomProvider = async (_provider: CustomProvider) => {
    showToast('Joren focuses on Gemini, OpenAI, and OpenRouter.', 'info');
  };

  const updateCustomProvider = async (_provider: CustomProvider) => {};

  const deleteCustomProvider = async (_id: string) => {};

  const stopSpeaking = useCallback(async () => {
    if (ttsAbortControllerRef.current) {
      ttsAbortControllerRef.current.abort();
      ttsAbortControllerRef.current = null;
    }
    try {
      await tauriService.voiceStopPlayback();
      await tauriService.ttsStop();
    } catch (e) {
      console.error('Stop TTS error:', e);
    } finally {
      setIsSpeaking(false);
    }
  }, []);

  const setControlMode = useCallback(
    async (mode: ControlMode) => {
      setControlModeState(mode);
      try {
        const applied = await tauriService.computerSetMode(mode);
        setControlModeState(applied);
        const labels: Record<ControlMode, string> = {
          guide: 'Guide mode · draws overlays, never clicks',
          background: 'Background mode · acts via UI Automation',
          execute: 'Execute mode · full desktop control',
        };
        showToast(labels[applied], 'info');
      } catch (e: any) {
        showToast('Failed to switch mode: ' + (e?.message || e), 'error');
      }
    },
    [showToast]
  );

  const startLive = useCallback(
    async (providerOverride?: string) => {
      const targetProvider = providerOverride || settings.selectedProvider || 'gemini';
      const convId = activeSessionId || 'session_default';
      setLiveStatus((prev) => ({
        ...prev,
        active: true,
        state: 'connecting',
        provider: targetProvider,
        model: settings.selectedModel || null,
        lastError: null,
      }));
      try {
        const sessionId = await tauriService.realtimeVoiceStart(
          convId,
          targetProvider,
          settings.selectedModel,
          liveStatus.screenShare
        );
        setLiveStatus((prev) => ({
          ...prev,
          active: true,
          state: 'listening',
          provider: targetProvider,
          model: settings.selectedModel || null,
          sessionId,
          lastError: null,
        }));
        appendLiveTranscript('system', `Live voice connected via ${targetProvider}`);
        setLastLiveAction('Listening');
      } catch (err: any) {
        const msg = err?.message || String(err);
        setLiveStatus((prev) => ({
          ...prev,
          active: false,
          state: 'error',
          provider: targetProvider,
          lastError: msg,
        }));
        showToast(msg, 'warning');
      }
    },
    [activeSessionId, appendLiveTranscript, liveStatus.screenShare, settings.selectedModel, settings.selectedProvider, showToast]
  );

  const stopLive = useCallback(async () => {
    try {
      await tauriService.realtimeVoiceStop();
      await stopSpeaking();
    } catch {}
    setLiveStatus((prev) => ({
      ...prev,
      active: false,
      state: 'idle',
      screenShare: false,
      sessionId: null,
      lastError: null,
    }));
    setLastLiveAction(null);
  }, [stopSpeaking]);

  const toggleScreenShare = useCallback(async () => {
    const next = !liveStatus.screenShare;
    try {
      const applied = await tauriService.realtimeVoiceSetScreenShare(next);
      setLiveStatus((prev) => ({ ...prev, screenShare: applied }));
      showToast(applied ? 'Screen sharing active' : 'Screen sharing stopped', 'info');
    } catch (err: any) {
      showToast('Screen share unavailable: ' + (err?.message || err), 'warning');
    }
  }, [liveStatus.screenShare, showToast]);

  const ttsSpeakInternal = useCallback(
    async (text: string) => {
      const trimmed = text.trim();
      if (
        !trimmed ||
        trimmed.startsWith('LLM Error:') ||
        trimmed.startsWith('Error:') ||
        trimmed.startsWith('API Error:') ||
        trimmed.startsWith('{"error"') ||
        trimmed.startsWith('{\n  "error"')
      ) {
        setIsSpeaking(false);
        return;
      }

      if (ttsAbortControllerRef.current) {
        ttsAbortControllerRef.current.abort();
      }
      const currentController = new AbortController();
      ttsAbortControllerRef.current = currentController;

      try {
        setIsSpeaking(true);
        await tauriService.ttsSpeak(trimmed, settings.ttsVoice || 'hi-IN-SwaraNeural');
      } catch (e: any) {
        if (ttsAbortControllerRef.current === currentController) {
          console.error('TTS error:', e);
          showToast('TTS error: ' + (e.message || e), 'error');
        }
      } finally {
        if (ttsAbortControllerRef.current === currentController) {
          ttsAbortControllerRef.current = null;
          setIsSpeaking(false);
        }
      }
    },
    [settings.ttsVoice, showToast]
  );

  const sendLiveText = useCallback(
    async (text: string) => {
      const trimmed = text.trim();
      if (!trimmed) return;
      appendLiveTranscript('user', trimmed);

      if (liveStatus.active) {
        try {
          await tauriService.realtimeVoiceSendText(trimmed);
          setLiveStatus((prev) => ({ ...prev, state: 'acting' }));
          return;
        } catch {
          // Fall through to standard chat turn when live text channel is not ready
        }
      }

      try {
        setLiveStatus((prev) => ({ ...prev, state: prev.active ? 'acting' : 'idle' }));
        const history = liveTranscript.slice(-8).map((entry) => ({
          role: entry.role === 'system' ? 'assistant' : entry.role,
          text: entry.text,
        }));
        const res = await tauriService.chatCommand(
          trimmed,
          activeSessionId || 'session_default',
          history,
          settings
        );
        if (res?.response) {
          appendLiveTranscript('assistant', res.response);
          if (settings.autoSpeak !== 'false') {
            ttsSpeakInternal(res.response);
          }
        }
      } catch (err: any) {
        appendLiveTranscript('system', `Error: ${err?.message || err}`);
        showToast('Message failed: ' + (err?.message || err), 'error');
      } finally {
        setLiveStatus((prev) => ({ ...prev, state: prev.active ? 'listening' : 'idle' }));
      }
    },
    [activeSessionId, appendLiveTranscript, liveStatus.active, liveTranscript, settings, showToast, ttsSpeakInternal]
  );

  const toggleOverlayNumbers = useCallback(async () => {
    const next = !overlayState.numbersShown;
    try {
      const status = await tauriService.overlayShowNumbers(next, 48);
      setOverlayState(status);
      showToast(next ? 'Number badges shown (1–48)' : 'Number badges hidden', 'info');
    } catch (err: any) {
      showToast('Overlay unavailable: ' + (err?.message || err), 'warning');
    }
  }, [overlayState.numbersShown, showToast]);

  const clearOverlay = useCallback(async () => {
    const status = await tauriService.overlayClear();
    setOverlayState(status);
    showToast('Overlay cleared', 'info');
  }, [showToast]);

  const createSession = async (title?: string): Promise<string | null> => {
    await stopSpeaking();
    const newId = 'session_' + Date.now();
    const sessionTitle = title || 'Chat ' + (sessions.length + 1);
    try {
      await tauriService.createSession(newId, sessionTitle);
      setSessions((prev) => [{ id: newId, title: sessionTitle }, ...prev]);
      setActiveSessionId(newId);
      return newId;
    } catch (e: any) {
      showToast('Failed to create session: ' + (e.message || e), 'error');
      return null;
    }
  };

  const deleteSession = async (id: string) => {
    await stopSpeaking();
    try {
      await tauriService.deleteSession(id);
      let nextActive: string | null = null;
      setSessions((prev) => {
        const remaining = prev.filter((s) => s.id !== id);
        nextActive = remaining.length > 0 ? remaining[0].id : null;
        return remaining;
      });
      setActiveSessionId((prevActive) => (prevActive === id ? nextActive : prevActive));
      showToast('Session deleted', 'info');
    } catch (e: any) {
      showToast('Failed to delete session: ' + (e.message || e), 'error');
    }
  };

  const renameSession = async (id: string, newTitle: string) => {
    try {
      await tauriService.renameSession(id, newTitle);
      setSessions((prev) =>
        prev.map((s) => (s.id === id ? { ...s, title: newTitle } : s))
      );
      showToast('Session renamed', 'success');
    } catch (e: any) {
      showToast('Failed to rename session: ' + (e.message || e), 'error');
    }
  };

  const togglePlugin = async (id: string) => {
    try {
      const newState = await tauriService.togglePlugin(id);
      setPlugins((prev) =>
        prev.map((p) => (p.id === id ? { ...p, enabled: newState } : p))
      );
      showToast('Plugin ' + id + (newState ? ' enabled' : ' disabled'), 'info');
    } catch (e: any) {
      showToast('Failed to toggle plugin: ' + (e.message || e), 'error');
    }
  };

  const speakText = ttsSpeakInternal;

  // Stop active TTS and Speech Recording when switching sessions or application views
  useEffect(() => {
    recordingTokenRef.current += 1;
    stopSpeaking();
    if (mediaRecorderRef.current && mediaRecorderRef.current.state !== 'inactive') {
      try {
        mediaRecorderRef.current.stop();
      } catch {}
      mediaRecorderRef.current = null;
    }
    if (mediaStreamRef.current) {
      try {
        mediaStreamRef.current.getTracks().forEach((t) => t.stop());
      } catch {}
      mediaStreamRef.current = null;
    }
    setIsRecording(false);
  }, [activeSessionId, activeTab, stopSpeaking]);

  const toggleRecording = useCallback(
    (onTranscript: (text: string) => void) => {
      if (isRecording) {
        recordingTokenRef.current += 1;
        if (mediaRecorderRef.current && mediaRecorderRef.current.state !== 'inactive') {
          try {
            mediaRecorderRef.current.stop();
          } catch {}
        }
        if (mediaStreamRef.current) {
          try {
            mediaStreamRef.current.getTracks().forEach((t) => t.stop());
          } catch {}
          mediaStreamRef.current = null;
        }
        setIsRecording(false);
        return;
      }

      if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
        showToast('Microphone audio recording is not supported in this environment.', 'warning');
        return;
      }

      stopSpeaking();
      const myToken = ++recordingTokenRef.current;

      navigator.mediaDevices
        .getUserMedia({ audio: true })
        .then((stream) => {
          if (recordingTokenRef.current !== myToken) {
            stream.getTracks().forEach((t) => t.stop());
            return;
          }
          mediaStreamRef.current = stream;
          const mediaRecorder = new MediaRecorder(stream);
          const audioChunks: Blob[] = [];

          mediaRecorder.ondataavailable = (e) => {
            if (e.data && e.data.size > 0) {
              audioChunks.push(e.data);
            }
          };

          mediaRecorder.onstart = () => {
            if (recordingTokenRef.current !== myToken) {
              try {
                mediaRecorder.stop();
              } catch {}
              return;
            }
            setIsRecording(true);
            showToast('Listening…', 'info');
          };

          mediaRecorder.onstop = async () => {
            setIsRecording(false);
            mediaRecorderRef.current = null;
            stream.getTracks().forEach((t) => t.stop());
            if (mediaStreamRef.current === stream) {
              mediaStreamRef.current = null;
            }

            if (recordingTokenRef.current !== myToken) return;
            if (audioChunks.length === 0) return;

            try {
              const audioBlob = new Blob(audioChunks, {
                type: mediaRecorder.mimeType || 'audio/webm',
              });
              const arrayBuffer = await audioBlob.arrayBuffer();
              const AudioContextClass =
                window.AudioContext || (window as any).webkitAudioContext;
              if (!AudioContextClass) {
                showToast('AudioContext not supported in this environment.', 'error');
                return;
              }
              const audioCtx = new AudioContextClass();
              const decoded = await audioCtx.decodeAudioData(arrayBuffer);
              const samples = Array.from(decoded.getChannelData(0));
              await audioCtx.close();

              const transcript = await tauriService.transcribeAudio(
                samples,
                decoded.sampleRate,
                'en'
              );
              if (transcript && transcript.trim()) {
                onTranscript(transcript.trim());
              } else {
                showToast('No speech detected.', 'info');
              }
            } catch (err: any) {
              console.error('Audio transcription error:', err);
              const msg = err.message || String(err);
              if (msg.includes('API key') || msg.includes('not configured')) {
                showToast(
                  'Add a Gemini, OpenAI, or OpenRouter API key in Settings.',
                  'warning'
                );
              } else {
                showToast('Voice transcription failed: ' + msg, 'error');
              }
            }
          };

          mediaRecorder.onerror = (e) => {
            console.error('MediaRecorder error:', e);
            stream.getTracks().forEach((t) => t.stop());
            if (mediaStreamRef.current === stream) {
              mediaStreamRef.current = null;
            }
            mediaRecorderRef.current = null;
            setIsRecording(false);
            showToast('Microphone recording error', 'error');
          };

          mediaRecorderRef.current = mediaRecorder;
          mediaRecorder.start();
        })
        .catch((err: any) => {
          if (recordingTokenRef.current !== myToken) return;
          setIsRecording(false);
          if (err.name === 'NotAllowedError' || err.name === 'PermissionDeniedError') {
            showToast('Microphone access denied. Grant permissions in Windows.', 'error');
          } else if (err.name === 'NotFoundError' || err.name === 'DevicesNotFoundError') {
            showToast('No microphone detected.', 'error');
          } else {
            showToast('Failed to start microphone: ' + (err.message || err), 'error');
          }
        });
    },
    [isRecording, showToast, stopSpeaking]
  );

  return (
    <AppContext.Provider
      value={{
        activeTab,
        setActiveTab,
        sessions,
        activeSessionId,
        setActiveSessionId,
        settings,
        updateSetting,
        providers,
        updateProviderModels,
        customProviders,
        addCustomProvider,
        updateCustomProvider,
        deleteCustomProvider,
        plugins,
        togglePlugin,
        refreshPlugins,
        refreshSessions,
        createSession,
        deleteSession,
        renameSession,
        toasts,
        showToast,
        removeToast,
        isSpeaking,
        speakText,
        stopSpeaking,
        isRecording,
        toggleRecording,
        isTelemetryOpen,
        toggleTelemetry,
        isStandbyMode,
        setIsStandbyMode,
        liveStatus,
        liveTranscript,
        appendLiveTranscript,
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
        refreshOverlayStatus,
        toggleOverlayNumbers,
        clearOverlay,
        computerControl,
        lastLiveAction,
      }}
    >
      {children}
    </AppContext.Provider>
  );
};

export const useApp = () => {
  const context = useContext(AppContext);
  if (!context) {
    throw new Error('useApp must be used within an AppProvider');
  }
  return context;
};
