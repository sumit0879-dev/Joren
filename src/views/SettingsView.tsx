import React, { useState, useEffect, useRef } from 'react';
import { useApp } from '../context/AppContext';
import * as tauriService from '../services/tauri';
import type { CustomApp, ControlMode, McpServerStatus, ProviderModel } from '../types';
import {
  Key,
  Mic,
  Volume2,
  Monitor,
  User,
  Eye,
  EyeOff,
  RefreshCw,
  Check,
  Copy,
  Trash2,
  Plus,
  Loader2,
  ExternalLink,
  Shield,
  Hash,
  Eraser,
  Plug,
  Square,
  Play,
  Sparkles,
  Save,
  MousePointerClick,
} from 'lucide-react';

type SettingsTab = 'providers' | 'voice' | 'control' | 'identity';

const PROVIDER_CARDS: Array<{
  id: 'gemini' | 'openai' | 'openrouter';
  name: string;
  keyField: string;
  placeholder: string;
  baseUrl: string;
  docsUrl: string;
  liveBadge: string;
  description: string;
  defaultModel: string;
}> = [
  {
    id: 'gemini',
    name: 'Google Gemini',
    keyField: 'apiKey_gemini',
    placeholder: 'AIzaSy…',
    baseUrl: 'https://generativelanguage.googleapis.com',
    docsUrl: 'https://aistudio.google.com/apikey',
    liveBadge: 'Gemini Live S2S',
    description: 'Native multimodal live audio, screen understanding, and fast reasoning.',
    defaultModel: 'gemini-2.5-flash',
  },
  {
    id: 'openai',
    name: 'OpenAI',
    keyField: 'apiKey_openai',
    placeholder: 'sk-proj-…',
    baseUrl: 'https://api.openai.com/v1',
    docsUrl: 'https://platform.openai.com/api-keys',
    liveBadge: 'Realtime API',
    description: 'Low-latency speech-to-speech Realtime sessions and GPT reasoning models.',
    defaultModel: 'gpt-4o-realtime-preview',
  },
  {
    id: 'openrouter',
    name: 'OpenRouter',
    keyField: 'apiKey_openrouter',
    placeholder: 'sk-or-v1-…',
    baseUrl: 'https://openrouter.ai/api/v1',
    docsUrl: 'https://openrouter.ai/keys',
    liveBadge: 'Multi-Model Live',
    description: 'Unified routing across frontier models with a single API key.',
    defaultModel: 'google/gemini-2.5-flash',
  },
];

const FALLBACK_VOICES = [
  { id: 'hi-IN-SwaraNeural', label: 'Hindi — Swara (Natural)' },
  { id: 'hi-IN-MadhurNeural', label: 'Hindi — Madhur (Natural)' },
  { id: 'en-IN-NeerjaNeural', label: 'English (India) — Neerja' },
  { id: 'en-IN-PrabhatNeural', label: 'English (India) — Prabhat' },
  { id: 'en-US-JennyNeural', label: 'English (US) — Jenny' },
  { id: 'en-US-GuyNeural', label: 'English (US) — Guy' },
];

export const SettingsView: React.FC = () => {
  const {
    settings,
    updateSetting,
    providers,
    updateProviderModels,
    controlMode,
    setControlMode,
    wakeEnrollment,
    refreshWakeEnrollment,
    overlayState,
    refreshOverlayStatus,
    toggleOverlayNumbers,
    clearOverlay,
    showToast,
    speakText,
  } = useApp();

  const [activeSubTab, setActiveSubTab] = useState<SettingsTab>('providers');
  const [showKeys, setShowKeys] = useState<Record<string, boolean>>({});
  const [discoveringId, setDiscoveringId] = useState<string | null>(null);
  const [modelSearch, setModelSearch] = useState<Record<string, string>>({});

  // Audio devices
  const [audioDevices, setAudioDevices] = useState<tauriService.AudioDevicesSummary | null>(null);
  const [selectedInputId, setSelectedInputId] = useState('');
  const [selectedOutputId, setSelectedOutputId] = useState('');
  const [isLoadingDevices, setIsLoadingDevices] = useState(false);

  // Wake word enrollment
  const [isEnrolling, setIsEnrolling] = useState(false);

  // Local MCP server
  const [mcpInfo, setMcpInfo] = useState<McpServerStatus | null>(null);
  const [isMcpBusy, setIsMcpBusy] = useState(false);
  const [showMcpToken, setShowMcpToken] = useState(false);
  const [copiedToken, setCopiedToken] = useState(false);

  // Identity, Notes & Apps
  const [nickname, setNickname] = useState(settings.nickname || '');
  const [occupation, setOccupation] = useState(settings.occupation || '');
  const [moreAboutYou, setMoreAboutYou] = useState(settings.moreAboutYou || '');
  const [customInstructions, setCustomInstructions] = useState(settings.customInstructions || '');
  const [noteContent, setNoteContent] = useState('');
  const [customApps, setCustomApps] = useState<CustomApp[]>([]);
  const [newAppName, setNewAppName] = useState('');
  const [newAppPath, setNewAppPath] = useState('');
  const [newAppKeywords, setNewAppKeywords] = useState('');
  const debounceTimers = useRef<Record<string, ReturnType<typeof setTimeout>>>({});

  useEffect(() => {
    setNickname(settings.nickname || '');
    setOccupation(settings.occupation || '');
    setMoreAboutYou(settings.moreAboutYou || '');
    setCustomInstructions(settings.customInstructions || '');
  }, [settings.nickname, settings.occupation, settings.moreAboutYou, settings.customInstructions]);

  useEffect(() => {
    const loadExtras = async () => {
      try {
        const [apps, notes, mcp] = await Promise.all([
          tauriService.getCustomApps().catch(() => []),
          tauriService.getPersonalNotes().catch(() => []),
          tauriService.mcpStatus().catch(() => null),
        ]);
        setCustomApps(apps);
        if (notes[0]?.content) setNoteContent(notes[0].content);
        if (mcp) setMcpInfo(mcp);
      } catch {}
    };
    loadExtras();

    return () => {
      Object.values(debounceTimers.current).forEach(clearTimeout);
    };
  }, []);

  const fetchDevices = async () => {
    setIsLoadingDevices(true);
    try {
      const summary = await tauriService.voiceListDevices();
      setAudioDevices(summary);
      setSelectedInputId(summary.active_input_id || '');
      setSelectedOutputId(summary.active_output_id || '');
    } catch (e) {
      console.warn('Failed to load audio devices:', e);
    } finally {
      setIsLoadingDevices(false);
    }
  };

  useEffect(() => {
    if (activeSubTab === 'voice') {
      fetchDevices();
      refreshWakeEnrollment();
    } else if (activeSubTab === 'control') {
      refreshOverlayStatus();
      tauriService.mcpStatus().then(setMcpInfo).catch(() => {});
    }
  }, [activeSubTab, refreshWakeEnrollment, refreshOverlayStatus]);

  const handleDebouncedSetting = (key: string, value: string, setter: (v: string) => void) => {
    setter(value);
    if (debounceTimers.current[key]) clearTimeout(debounceTimers.current[key]);
    debounceTimers.current[key] = setTimeout(() => {
      updateSetting(key, value);
      delete debounceTimers.current[key];
    }, 300);
  };

  const handleDiscoverModels = async (card: (typeof PROVIDER_CARDS)[number]) => {
    const key = settings[card.keyField]?.trim() || '';
    if (!key) {
      showToast(`Add your ${card.name} API key first`, 'warning');
      return;
    }
    setDiscoveringId(card.id);
    try {
      const discovered: ProviderModel[] = await tauriService.fetchCustomModels(card.baseUrl, key);
      if (discovered.length === 0) {
        showToast(`No models returned by ${card.name}`, 'warning');
      } else {
        await updateProviderModels(card.id, discovered);
        if (settings.selectedProvider === card.id && !discovered.some((m) => m.id === settings.selectedModel)) {
          await updateSetting('selectedModel', discovered[0].id);
        }
        showToast(`Found ${discovered.length} models for ${card.name}`, 'success');
      }
    } catch (err: any) {
      showToast(`Model discovery failed: ${err?.message || err}`, 'error');
    } finally {
      setDiscoveringId(null);
    }
  };

  const handleEnrollSample = async () => {
    if (isEnrolling) return;
    const nextIdx = Math.min(3, (wakeEnrollment.samplesCount || 0) + 1);
    setIsEnrolling(true);
    try {
      showToast("Listening for 'Joren' (2.5s)...", 'info');
      const res = await tauriService.wakeWordEnrollSample(nextIdx);
      await refreshWakeEnrollment();
      if (res.enrolled) {
        showToast('Wake word "Joren" enrolled (3/3)', 'success');
      } else {
        showToast(`Saved sample ${res.samplesCount}/3`, 'info');
      }
    } catch (err: any) {
      showToast('Enrollment failed: ' + (err?.message || err), 'error');
    } finally {
      setIsEnrolling(false);
    }
  };

  const handleClearWake = async () => {
    try {
      await tauriService.wakeWordClearEnrollment();
      await refreshWakeEnrollment();
      showToast('Wake word enrollment cleared', 'info');
    } catch (err: any) {
      showToast('Failed to clear wake word: ' + (err?.message || err), 'error');
    }
  };

  const handleTestOverlayDraw = async () => {
    try {
      await tauriService.overlayDraw([
        {
          kind: 'box',
          x: 180,
          y: 140,
          w: 280,
          h: 110,
          label: 'Joren Guide Preview',
          color: '#6E7BFF',
          ttlMs: 4000,
        },
        {
          kind: 'arrow',
          x1: 110,
          y1: 90,
          x2: 185,
          y2: 145,
          color: '#F5A524',
          ttlMs: 4000,
        },
      ]);
      await refreshOverlayStatus();
      showToast('Test overlay drawn (auto-clears in 4s)', 'success');
    } catch (err: any) {
      showToast('Overlay draw failed: ' + (err?.message || err), 'error');
    }
  };

  const handleToggleMcp = async () => {
    setIsMcpBusy(true);
    try {
      const next = mcpInfo?.running ? await tauriService.mcpStop() : await tauriService.mcpStart(8766);
      setMcpInfo(next);
      showToast(next.running ? `MCP server listening on ${next.host}:${next.port}` : 'MCP server stopped', 'info');
    } catch (err: any) {
      showToast('MCP error: ' + (err?.message || err), 'error');
    } finally {
      setIsMcpBusy(false);
    }
  };

  const handleCopyToken = async () => {
    if (!mcpInfo?.bearerToken) return;
    try {
      if (!navigator.clipboard?.writeText) {
        showToast('Clipboard API unavailable — copy token manually', 'warning');
        return;
      }
      await navigator.clipboard.writeText(mcpInfo.bearerToken);
      setCopiedToken(true);
      setTimeout(() => setCopiedToken(false), 1800);
      showToast('Bearer token copied', 'success');
    } catch (err: any) {
      showToast(
        'Could not copy token (clipboard permission denied): ' + (err?.message || err),
        'warning'
      );
    }
  };

  const handleAddApp = async () => {
    if (!newAppName.trim() || !newAppPath.trim()) {
      showToast('Enter both app name and path', 'warning');
      return;
    }
    try {
      await tauriService.addCustomApp(
        newAppName.trim(),
        newAppPath.trim(),
        newAppKeywords.trim()
      );
      setNewAppName('');
      setNewAppPath('');
      setNewAppKeywords('');
      const apps = await tauriService.getCustomApps();
      setCustomApps(apps);
      showToast('App added', 'success');
    } catch (err: any) {
      showToast('Failed to add app: ' + (err?.message || err), 'error');
    }
  };

  const handleDeleteApp = async (id: number) => {
    try {
      await tauriService.deleteCustomApp(id);
      setCustomApps((prev) => prev.filter((a) => a.id !== id));
      showToast('App removed', 'info');
    } catch (err: any) {
      showToast('Failed to remove app: ' + (err?.message || err), 'error');
    }
  };

  const tabs: Array<{ id: SettingsTab; label: string; icon: React.ComponentType<{ className?: string }> }> = [
    { id: 'providers', label: 'Providers & Models', icon: Key },
    { id: 'voice', label: 'Voice & Wake Word', icon: Mic },
    { id: 'control', label: 'Desktop Control & Overlay', icon: Monitor },
    { id: 'identity', label: 'Identity & Notes', icon: User },
  ];

  return (
    <div className="flex-1 flex flex-col bg-[#0D0E11] text-[#F3F4F6] overflow-hidden min-h-0">
      {/* Header + Tabs */}
      <div className="px-6 pt-5 border-b border-white/[0.07] shrink-0">
        <div className="max-w-4xl mx-auto">
          <h1 className="text-[20px] font-semibold tracking-tight text-[#F3F4F6]">Settings</h1>
          <p className="text-[13px] text-[#9CA3AF] mt-0.5">
            Configure your three live AI providers, offline wake word, and desktop overlay safety.
          </p>

          <div className="flex items-center gap-1 mt-4 overflow-x-auto custom-scrollbar">
            {tabs.map((tab) => {
              const Icon = tab.icon;
              const active = activeSubTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setActiveSubTab(tab.id)}
                  className={`px-3.5 py-2.5 text-[13px] font-medium flex items-center gap-2 border-b-2 transition whitespace-nowrap cursor-pointer ${
                    active
                      ? 'border-[#6E7BFF] text-[#F3F4F6]'
                      : 'border-transparent text-[#9CA3AF] hover:text-[#F3F4F6]'
                  }`}
                >
                  <Icon className={`w-4 h-4 ${active ? 'text-[#8C96FF]' : 'text-[#6B7280]'}`} />
                  <span>{tab.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </div>

      {/* Scrollable Body */}
      <div className="flex-1 overflow-y-auto custom-scrollbar px-6 py-6">
        <div className="max-w-4xl mx-auto space-y-6 pb-12">
          {/* TAB 1: PROVIDERS & MODELS (ONLY 3 PROVIDERS) */}
          {activeSubTab === 'providers' && (
            <div className="space-y-4">
              {PROVIDER_CARDS.map((card) => {
                const isSelectedProvider = settings.selectedProvider === card.id;
                const keyValue = settings[card.keyField] || '';
                const provObj = providers.find((p) => p.id === card.id);
                const models = provObj?.models || [];
                const filter = (modelSearch[card.id] || '').toLowerCase();
                const visibleModels = filter
                  ? models.filter(
                      (m) => m.id.toLowerCase().includes(filter) || m.label.toLowerCase().includes(filter)
                    )
                  : models;

                return (
                  <div
                    key={card.id}
                    className={`rounded-2xl bg-[#14161B] border p-5 space-y-4 transition ${
                      isSelectedProvider ? 'border-[#6E7BFF]/45' : 'border-white/[0.07]'
                    }`}
                  >
                    <div className="flex flex-wrap items-start justify-between gap-3">
                      <div>
                        <div className="flex items-center gap-2">
                          <h2 className="text-[15px] font-semibold text-[#F3F4F6]">{card.name}</h2>
                          <span className="text-[11px] font-medium px-2 py-0.5 rounded-full bg-[#6E7BFF]/12 border border-[#6E7BFF]/30 text-[#C7CEFF]">
                            {card.liveBadge}
                          </span>
                          {keyValue.trim() && (
                            <span className="text-[11px] text-[#34D399] inline-flex items-center gap-1">
                              <Check className="w-3 h-3" /> Configured
                            </span>
                          )}
                        </div>
                        <p className="text-[13px] text-[#9CA3AF] mt-1">{card.description}</p>
                      </div>

                      <div className="flex items-center gap-2">
                        <a
                          href={card.docsUrl}
                          target="_blank"
                          rel="noreferrer"
                          className="h-8 px-3 rounded-lg bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.08] text-[12px] text-[#9CA3AF] hover:text-[#F3F4F6] inline-flex items-center gap-1.5 transition"
                        >
                          <span>Get key</span>
                          <ExternalLink className="w-3 h-3" />
                        </a>
                        <button
                          type="button"
                          onClick={async () => {
                            await updateSetting('aiMode', 'api');
                            await updateSetting('selectedProvider', card.id);
                            if (models.length > 0 && !models.some((m) => m.id === settings.selectedModel)) {
                              await updateSetting('selectedModel', models[0].id);
                            } else if (models.length === 0) {
                              await updateSetting('selectedModel', card.defaultModel);
                            }
                            showToast(`Active provider set to ${card.name}`, 'info');
                          }}
                          className={`h-8 px-3 rounded-lg text-[12px] font-medium transition cursor-pointer ${
                            isSelectedProvider
                              ? 'bg-[#6E7BFF] text-white'
                              : 'bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.08] text-[#F3F4F6]'
                          }`}
                        >
                          {isSelectedProvider ? 'Active' : 'Use provider'}
                        </button>
                      </div>
                    </div>

                    {/* API Key Input */}
                    <div className="flex flex-col sm:flex-row gap-2">
                      <div className="relative flex-1">
                        <input
                          type={showKeys[card.id] ? 'text' : 'password'}
                          value={keyValue}
                          onChange={(e) => updateSetting(card.keyField, e.target.value)}
                          placeholder={card.placeholder}
                          aria-label={`${card.name} API key`}
                          className="w-full h-10 pl-3.5 pr-10 rounded-xl bg-[#1C1F26] border border-white/[0.08] focus:border-[#6E7BFF] focus:outline-none text-[13px] font-mono text-[#F3F4F6] placeholder-[#6B7280]"
                        />
                        <button
                          type="button"
                          onClick={() => setShowKeys((p) => ({ ...p, [card.id]: !p[card.id] }))}
                          aria-label={showKeys[card.id] ? 'Hide API key' : 'Show API key'}
                          className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[#6B7280] hover:text-[#F3F4F6] cursor-pointer"
                        >
                          {showKeys[card.id] ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
                        </button>
                      </div>

                      <button
                        type="button"
                        onClick={() => handleDiscoverModels(card)}
                        disabled={discoveringId === card.id}
                        className="h-10 px-4 rounded-xl bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.09] text-[13px] font-medium text-[#F3F4F6] inline-flex items-center justify-center gap-2 transition cursor-pointer disabled:opacity-50"
                      >
                        <RefreshCw className={`w-3.5 h-3.5 ${discoveringId === card.id ? 'animate-spin' : ''}`} />
                        <span>Discover models</span>
                      </button>
                    </div>

                    {/* Model Picker */}
                    <div className="space-y-2">
                      <div className="flex items-center justify-between text-[12px] text-[#9CA3AF]">
                        <span>Models ({models.length})</span>
                        {models.length > 6 && (
                          <input
                            type="text"
                            value={modelSearch[card.id] || ''}
                            onChange={(e) => setModelSearch((p) => ({ ...p, [card.id]: e.target.value }))}
                            placeholder="Filter models…"
                            className="h-7 px-2.5 rounded-lg bg-[#1C1F26] border border-white/[0.07] text-[12px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]"
                          />
                        )}
                      </div>

                      {models.length === 0 ? (
                        <div className="p-3 rounded-xl bg-[#1C1F26]/60 border border-white/[0.05] text-[12px] text-[#6B7280] flex items-center justify-between">
                          <span>Default model: <span className="font-mono text-[#9CA3AF]">{card.defaultModel}</span></span>
                          <span>Save your key and click Discover models</span>
                        </div>
                      ) : (
                        <div className="grid sm:grid-cols-2 gap-1.5 max-h-48 overflow-y-auto custom-scrollbar pr-1">
                          {visibleModels.slice(0, 40).map((m) => {
                            const selected =
                              settings.selectedProvider === card.id && settings.selectedModel === m.id;
                            return (
                              <button
                                key={m.id}
                                type="button"
                                onClick={async () => {
                                  await updateSetting('aiMode', 'api');
                                  await updateSetting('selectedProvider', card.id);
                                  await updateSetting('selectedModel', m.id);
                                  showToast(`Selected ${m.label}`, 'info');
                                }}
                                className={`px-3 py-2 rounded-lg text-left border transition cursor-pointer flex items-center justify-between ${
                                  selected
                                    ? 'bg-[#6E7BFF]/15 border-[#6E7BFF]/35 text-[#F3F4F6]'
                                    : 'bg-[#1C1F26]/70 border-white/[0.05] text-[#9CA3AF] hover:text-[#F3F4F6] hover:border-white/[0.12]'
                                }`}
                              >
                                <div className="truncate mr-2">
                                  <div className="text-[12px] font-medium truncate">{m.label}</div>
                                  <div className="text-[10px] font-mono text-[#6B7280] truncate">{m.id}</div>
                                </div>
                                {selected && <Check className="w-3.5 h-3.5 text-[#8C96FF] shrink-0" />}
                              </button>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {/* TAB 2: VOICE & WAKE WORD */}
          {activeSubTab === 'voice' && (
            <div className="space-y-5">
              {/* Offline Wake Word Studio */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-4">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <div className="flex items-center gap-2">
                      <Sparkles className="w-4 h-4 text-[#8C96FF]" />
                      <h2 className="text-[15px] font-semibold">Offline “Joren” wake word</h2>
                      <span className="text-[11px] font-medium px-2 py-0.5 rounded-full bg-[#34D399]/12 border border-[#34D399]/30 text-[#34D399]">
                        0% cloud audio
                      </span>
                    </div>
                    <p className="text-[13px] text-[#9CA3AF] mt-1">
                      Enroll your voice with 3 short taps so Joren listens locally on-device before sending any audio.
                    </p>
                  </div>

                  <button
                    type="button"
                    onClick={async () => {
                      const next = !wakeEnrollment.enabled;
                      try {
                        await tauriService.setWakeWordEnabled(next);
                        await refreshWakeEnrollment();
                        showToast(next ? 'Wake word listening enabled' : 'Wake word paused', 'info');
                      } catch (err: any) {
                        showToast('Failed to update wake word: ' + (err?.message || err), 'error');
                      }
                    }}
                    className={`h-8 px-3.5 rounded-full text-[12px] font-medium border transition cursor-pointer ${
                      wakeEnrollment.enabled
                        ? 'bg-[#34D399]/15 border-[#34D399]/35 text-[#34D399]'
                        : 'bg-[#1C1F26] border-white/[0.09] text-[#9CA3AF]'
                    }`}
                  >
                    {wakeEnrollment.enabled ? 'Enabled' : 'Disabled'}
                  </button>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-4 p-4 rounded-xl bg-[#1C1F26] border border-white/[0.06]">
                  <div className="space-y-2">
                    <div className="text-[13px] font-medium text-[#F3F4F6]">
                      {wakeEnrollment.enrolled
                        ? `Enrolled (${wakeEnrollment.samplesCount}/3) · Offline ready`
                        : `Not enrolled (${wakeEnrollment.samplesCount}/3 samples)`}
                    </div>
                    <div className="flex items-center gap-1.5">
                      {[1, 2, 3].map((step) => (
                        <span
                          key={step}
                          className={`h-2 w-10 rounded-full transition-colors ${
                            wakeEnrollment.samplesCount >= step ? 'bg-[#34D399]' : 'bg-[#0D0E11]'
                          }`}
                        />
                      ))}
                    </div>
                  </div>

                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={handleEnrollSample}
                      disabled={isEnrolling}
                      className="h-9 px-4 rounded-xl bg-[#6E7BFF] hover:bg-[#7D89FF] text-white text-[13px] font-medium inline-flex items-center gap-2 transition cursor-pointer disabled:opacity-60"
                    >
                      {isEnrolling ? <Loader2 className="w-4 h-4 animate-spin" /> : <Mic className="w-4 h-4" />}
                      <span>
                        {wakeEnrollment.enrolled
                          ? 'Re-record sample'
                          : `Record sample ${Math.min(3, wakeEnrollment.samplesCount + 1)}/3`}
                      </span>
                    </button>

                    {wakeEnrollment.samplesCount > 0 && (
                      <button
                        type="button"
                        onClick={handleClearWake}
                        className="h-9 px-3 rounded-xl bg-[#14161B] hover:bg-[#252933] border border-white/[0.08] text-[#9CA3AF] hover:text-[#F25F5C] text-[13px] inline-flex items-center gap-1.5 transition cursor-pointer"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                        <span>Clear</span>
                      </button>
                    )}
                  </div>
                </div>
              </div>

              {/* Audio Devices */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-4">
                <div className="flex items-center justify-between">
                  <h2 className="text-[15px] font-semibold">Audio devices</h2>
                  <button
                    type="button"
                    onClick={fetchDevices}
                    className="h-8 px-3 rounded-lg bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.08] text-[12px] text-[#9CA3AF] hover:text-[#F3F4F6] inline-flex items-center gap-1.5 cursor-pointer"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${isLoadingDevices ? 'animate-spin' : ''}`} />
                    <span>Refresh</span>
                  </button>
                </div>

                <div className="grid sm:grid-cols-2 gap-4">
                  <label className="space-y-1.5 block">
                    <span className="text-[12px] text-[#9CA3AF]">Microphone</span>
                    <select
                      value={selectedInputId}
                      onChange={async (e) => {
                        const val = e.target.value;
                        setSelectedInputId(val);
                        try {
                          await tauriService.voiceSetInputDevice(val || null);
                          showToast('Microphone updated', 'info');
                        } catch (err: any) {
                          showToast('Failed to switch mic: ' + (err?.message || err), 'error');
                        }
                      }}
                      className="w-full h-10 px-3 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] focus:outline-none focus:border-[#6E7BFF]"
                    >
                      <option value="">System default</option>
                      {(audioDevices?.input_devices || []).map((d) => (
                        <option key={d.opaque_id || d.id} value={d.opaque_id || d.id}>
                          {d.name}
                        </option>
                      ))}
                    </select>
                  </label>

                  <label className="space-y-1.5 block">
                    <span className="text-[12px] text-[#9CA3AF]">Speaker</span>
                    <select
                      value={selectedOutputId}
                      onChange={async (e) => {
                        const val = e.target.value;
                        setSelectedOutputId(val);
                        try {
                          await tauriService.voiceSetOutputDevice(val || null);
                          showToast('Speaker updated', 'info');
                        } catch (err: any) {
                          showToast('Failed to switch speaker: ' + (err?.message || err), 'error');
                        }
                      }}
                      className="w-full h-10 px-3 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] focus:outline-none focus:border-[#6E7BFF]"
                    >
                      <option value="">System default</option>
                      {(audioDevices?.output_devices || []).map((d) => (
                        <option key={d.opaque_id || d.id} value={d.opaque_id || d.id}>
                          {d.name}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
              </div>

              {/* Fallback TTS Voice */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-4">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <h2 className="text-[15px] font-semibold">Fallback speech voice</h2>
                    <p className="text-[13px] text-[#9CA3AF]">Used when reading chat messages outside a Live S2S session.</p>
                  </div>
                  <button
                    type="button"
                    onClick={() => updateSetting('autoSpeak', settings.autoSpeak === 'true' ? 'false' : 'true')}
                    className={`h-8 px-3.5 rounded-full text-[12px] font-medium border transition cursor-pointer ${
                      settings.autoSpeak === 'true'
                        ? 'bg-[#6E7BFF]/15 border-[#6E7BFF]/35 text-[#C7CEFF]'
                        : 'bg-[#1C1F26] border-white/[0.08] text-[#9CA3AF]'
                    }`}
                  >
                    Auto-speak: {settings.autoSpeak === 'true' ? 'On' : 'Off'}
                  </button>
                </div>

                <div className="grid sm:grid-cols-2 gap-2">
                  {FALLBACK_VOICES.map((v) => {
                    const active = (settings.ttsVoice || 'hi-IN-SwaraNeural') === v.id;
                    return (
                      <button
                        key={v.id}
                        type="button"
                        onClick={() => updateSetting('ttsVoice', v.id)}
                        className={`px-3.5 py-2.5 rounded-xl border text-left flex items-center justify-between transition cursor-pointer ${
                          active
                            ? 'bg-[#6E7BFF]/15 border-[#6E7BFF]/35 text-[#F3F4F6]'
                            : 'bg-[#1C1F26] border-white/[0.06] text-[#9CA3AF] hover:text-[#F3F4F6]'
                        }`}
                      >
                        <span className="text-[13px] flex items-center gap-2 truncate">
                          <Volume2 className="w-3.5 h-3.5 shrink-0" />
                          <span className="truncate">{v.label}</span>
                        </span>
                        {active && <Check className="w-4 h-4 text-[#8C96FF] shrink-0" />}
                      </button>
                    );
                  })}
                </div>

                <button
                  type="button"
                  onClick={() => speakText('Hello, I am Joren. Your studio voice is ready.')}
                  className="h-9 px-4 rounded-xl bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.08] text-[13px] text-[#F3F4F6] inline-flex items-center gap-2 transition cursor-pointer"
                >
                  <Play className="w-3.5 h-3.5" />
                  <span>Preview voice</span>
                </button>
              </div>
            </div>
          )}

          {/* TAB 3: DESKTOP CONTROL & OVERLAY */}
          {activeSubTab === 'control' && (
            <div className="space-y-5">
              {/* Default Mode */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-4">
                <div>
                  <h2 className="text-[15px] font-semibold">Default control mode</h2>
                  <p className="text-[13px] text-[#9CA3AF] mt-0.5">
                    Press <span className="font-mono text-[#F3F4F6]">Esc</span> twice at any time to immediately halt actions.
                  </p>
                </div>

                <div className="grid sm:grid-cols-3 gap-3">
                  {(
                    [
                      {
                        id: 'guide' as ControlMode,
                        title: 'Guide',
                        desc: 'Draws arrows, boxes, and highlights on screen. Never clicks.',
                        icon: Eye,
                      },
                      {
                        id: 'background' as ControlMode,
                        title: 'Background',
                        desc: 'Interacts via Windows UI Automation so your mouse stays free.',
                        icon: Shield,
                      },
                      {
                        id: 'execute' as ControlMode,
                        title: 'Execute',
                        desc: 'Full mouse and keyboard desktop control when you ask.',
                        icon: MousePointerClick,
                      },
                    ]
                  ).map((item) => {
                    const Icon = item.icon;
                    const active = controlMode === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        onClick={() => setControlMode(item.id)}
                        className={`p-4 rounded-xl border text-left transition cursor-pointer space-y-2 ${
                          active
                            ? item.id === 'execute'
                              ? 'bg-[#F5A524]/12 border-[#F5A524]/40 text-[#F3F4F6]'
                              : 'bg-[#6E7BFF]/12 border-[#6E7BFF]/40 text-[#F3F4F6]'
                            : 'bg-[#1C1F26] border-white/[0.06] text-[#9CA3AF] hover:text-[#F3F4F6] hover:border-white/[0.12]'
                        }`}
                      >
                        <div className="flex items-center justify-between">
                          <Icon
                            className={`w-4 h-4 ${
                              active
                                ? item.id === 'execute'
                                  ? 'text-[#F5A524]'
                                  : 'text-[#8C96FF]'
                                : 'text-[#6B7280]'
                            }`}
                          />
                          {active && <Check className="w-4 h-4 text-[#34D399]" />}
                        </div>
                        <div className="text-[14px] font-semibold text-[#F3F4F6]">{item.title}</div>
                        <p className="text-[12px] leading-relaxed text-[#9CA3AF]">{item.desc}</p>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Screen Overlay Controls */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-4">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <h2 className="text-[15px] font-semibold">Screen annotation overlay</h2>
                    <p className="text-[13px] text-[#9CA3AF] mt-0.5">
                      Transparent click-through layer used for visual guidance and numbered badges.
                    </p>
                  </div>
                  <span className="text-[11px] font-mono px-2.5 py-1 rounded-full bg-[#1C1F26] border border-white/[0.08] text-[#34D399]">
                    WDA_EXCLUDEFROMCAPTURE: {overlayState.excludedFromCapture ? 'Active' : 'Off'}
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={handleTestOverlayDraw}
                    className="h-9 px-4 rounded-xl bg-[#6E7BFF] hover:bg-[#7D89FF] text-white text-[13px] font-medium inline-flex items-center gap-2 transition cursor-pointer"
                  >
                    <Sparkles className="w-3.5 h-3.5" />
                    <span>Test Overlay Draw</span>
                  </button>

                  <button
                    type="button"
                    onClick={toggleOverlayNumbers}
                    className={`h-9 px-4 rounded-xl text-[13px] font-medium border inline-flex items-center gap-2 transition cursor-pointer ${
                      overlayState.numbersShown
                        ? 'bg-[#F5A524]/15 border-[#F5A524]/35 text-[#F5A524]'
                        : 'bg-[#1C1F26] hover:bg-[#252933] border-white/[0.08] text-[#F3F4F6]'
                    }`}
                  >
                    <Hash className="w-3.5 h-3.5" />
                    <span>{overlayState.numbersShown ? 'Hide Number Badges' : 'Show Number Badges'}</span>
                  </button>

                  <button
                    type="button"
                    onClick={clearOverlay}
                    className="h-9 px-4 rounded-xl bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.08] text-[13px] text-[#F3F4F6] inline-flex items-center gap-2 transition cursor-pointer"
                  >
                    <Eraser className="w-3.5 h-3.5 text-[#9CA3AF]" />
                    <span>Clear Overlay</span>
                  </button>
                </div>
              </div>

              {/* Local MCP Server */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-4">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <div className="flex items-center gap-2">
                      <Plug className="w-4 h-4 text-[#8C96FF]" />
                      <h2 className="text-[15px] font-semibold">Local MCP Server</h2>
                      <span
                        className={`text-[11px] font-medium px-2 py-0.5 rounded-full border ${
                          mcpInfo?.running
                            ? 'bg-[#34D399]/12 border-[#34D399]/30 text-[#34D399]'
                            : 'bg-[#1C1F26] border-white/[0.08] text-[#9CA3AF]'
                        }`}
                      >
                        {mcpInfo?.running ? 'Running' : 'Stopped'}
                      </span>
                    </div>
                    <p className="text-[13px] text-[#9CA3AF] mt-1 font-mono">
                      http://127.0.0.1:{mcpInfo?.port || 8766}/mcp
                    </p>
                  </div>

                  <button
                    type="button"
                    onClick={handleToggleMcp}
                    disabled={isMcpBusy}
                    className={`h-9 px-4 rounded-xl text-[13px] font-medium inline-flex items-center gap-2 transition cursor-pointer disabled:opacity-50 ${
                      mcpInfo?.running
                        ? 'bg-[#F25F5C] hover:bg-[#e54f4c] text-white'
                        : 'bg-[#6E7BFF] hover:bg-[#7D89FF] text-white'
                    }`}
                  >
                    {isMcpBusy ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    ) : mcpInfo?.running ? (
                      <Square className="w-3.5 h-3.5 fill-current" />
                    ) : (
                      <Play className="w-3.5 h-3.5" />
                    )}
                    <span>{mcpInfo?.running ? 'Stop server' : 'Start server'}</span>
                  </button>
                </div>

                {mcpInfo?.bearerToken && (
                  <div className="flex items-center gap-2 p-3 rounded-xl bg-[#1C1F26] border border-white/[0.06]">
                    <span className="text-[12px] text-[#9CA3AF] shrink-0">Bearer token</span>
                    <code className="flex-1 text-[12px] font-mono text-[#F3F4F6] truncate">
                      {showMcpToken ? mcpInfo.bearerToken : '••••••••••••••••••••••••'}
                    </code>
                    <button
                      type="button"
                      onClick={() => setShowMcpToken((v) => !v)}
                      aria-label={showMcpToken ? 'Hide token' : 'Show token'}
                      className="p-1.5 rounded-lg text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#14161B] cursor-pointer"
                    >
                      {showMcpToken ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                    </button>
                    <button
                      type="button"
                      onClick={handleCopyToken}
                      aria-label="Copy token"
                      className="p-1.5 rounded-lg text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#14161B] cursor-pointer"
                    >
                      {copiedToken ? <Check className="w-3.5 h-3.5 text-[#34D399]" /> : <Copy className="w-3.5 h-3.5" />}
                    </button>
                  </div>
                )}
              </div>
            </div>
          )}

          {/* TAB 4: IDENTITY & NOTES */}
          {activeSubTab === 'identity' && (
            <div className="space-y-5">
              {/* Profile & Instructions */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-4">
                <h2 className="text-[15px] font-semibold">Your identity</h2>

                <div className="grid sm:grid-cols-2 gap-4">
                  <label className="space-y-1.5 block">
                    <span className="text-[12px] text-[#9CA3AF]">Nickname</span>
                    <input
                      type="text"
                      value={nickname}
                      onChange={(e) => handleDebouncedSetting('nickname', e.target.value, setNickname)}
                      placeholder="What should Joren call you?"
                      className="w-full h-10 px-3 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]"
                    />
                  </label>
                  <label className="space-y-1.5 block">
                    <span className="text-[12px] text-[#9CA3AF]">Role / Occupation</span>
                    <input
                      type="text"
                      value={occupation}
                      onChange={(e) => handleDebouncedSetting('occupation', e.target.value, setOccupation)}
                      placeholder="e.g. Designer, Developer"
                      className="w-full h-10 px-3 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]"
                    />
                  </label>
                </div>

                <label className="space-y-1.5 block">
                  <span className="text-[12px] text-[#9CA3AF]">About you</span>
                  <textarea
                    rows={2}
                    value={moreAboutYou}
                    onChange={(e) => handleDebouncedSetting('moreAboutYou', e.target.value, setMoreAboutYou)}
                    placeholder="Context Joren should keep in mind…"
                    className="w-full p-3 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF] resize-none"
                  />
                </label>

                <label className="space-y-1.5 block">
                  <span className="text-[12px] text-[#9CA3AF]">Custom instructions</span>
                  <textarea
                    rows={3}
                    value={customInstructions}
                    onChange={(e) => handleDebouncedSetting('customInstructions', e.target.value, setCustomInstructions)}
                    className="w-full p-3 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF] resize-none"
                  />
                </label>

                <label className="space-y-1.5 block">
                  <span className="text-[12px] text-[#9CA3AF]">Tavily web search API key (optional)</span>
                  <div className="relative">
                    <input
                      type={showKeys.tavily ? 'text' : 'password'}
                      value={settings.tavilyApiKey || ''}
                      onChange={(e) => updateSetting('tavilyApiKey', e.target.value)}
                      placeholder="tvly-…"
                      className="w-full h-10 pl-3 pr-10 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-[13px] font-mono text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]"
                    />
                    <button
                      type="button"
                      onClick={() => setShowKeys((p) => ({ ...p, tavily: !p.tavily }))}
                      aria-label={showKeys.tavily ? 'Hide Tavily key' : 'Show Tavily key'}
                      className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[#6B7280] hover:text-[#F3F4F6] cursor-pointer"
                    >
                      {showKeys.tavily ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
                    </button>
                  </div>
                </label>
              </div>

              {/* Personal Notes */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-3">
                <div className="flex items-center justify-between">
                  <h2 className="text-[15px] font-semibold">Personal notes</h2>
                  <button
                    type="button"
                    onClick={async () => {
                      await tauriService.savePersonalNote(noteContent);
                      showToast('Notes saved', 'success');
                    }}
                    className="h-8 px-3.5 rounded-lg bg-[#6E7BFF] hover:bg-[#7D89FF] text-white text-[12px] font-medium inline-flex items-center gap-1.5 cursor-pointer"
                  >
                    <Save className="w-3.5 h-3.5" />
                    <span>Save</span>
                  </button>
                </div>
                <textarea
                  rows={4}
                  value={noteContent}
                  onChange={(e) => setNoteContent(e.target.value)}
                  placeholder="Scratchpad notes persisted locally in SQLite…"
                  className="w-full p-3 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF] resize-y"
                />
              </div>

              {/* Custom Apps */}
              <div className="rounded-2xl bg-[#14161B] border border-white/[0.07] p-5 space-y-4">
                <h2 className="text-[15px] font-semibold">Custom apps</h2>

                <div className="grid sm:grid-cols-5 gap-2">
                  <input
                    type="text"
                    value={newAppName}
                    onChange={(e) => setNewAppName(e.target.value)}
                    placeholder="Name"
                    aria-label="App name"
                    className="h-9 px-3 rounded-lg bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]"
                  />
                  <input
                    type="text"
                    value={newAppPath}
                    onChange={(e) => setNewAppPath(e.target.value)}
                    placeholder="Executable path"
                    aria-label="Executable path"
                    className="h-9 px-3 rounded-lg bg-[#1C1F26] border border-white/[0.08] text-[13px] font-mono text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF] sm:col-span-2"
                  />
                  <input
                    type="text"
                    value={newAppKeywords}
                    onChange={(e) => setNewAppKeywords(e.target.value)}
                    placeholder="Keywords (optional)"
                    aria-label="App keywords"
                    className="h-9 px-3 rounded-lg bg-[#1C1F26] border border-white/[0.08] text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]"
                  />
                  <button
                    type="button"
                    onClick={handleAddApp}
                    className="h-9 px-3 rounded-lg bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.09] text-[13px] text-[#F3F4F6] inline-flex items-center justify-center gap-1.5 cursor-pointer"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    <span>Add app</span>
                  </button>
                </div>

                {customApps.length > 0 && (
                  <div className="divide-y divide-white/[0.06] rounded-xl bg-[#1C1F26]/60 border border-white/[0.06] overflow-hidden">
                    {customApps.map((app) => (
                      <div key={app.id} className="px-3.5 py-2.5 flex items-center justify-between gap-3">
                        <div className="min-w-0">
                          <div className="text-[13px] font-medium text-[#F3F4F6] truncate">{app.name}</div>
                          <div className="text-[11px] font-mono text-[#6B7280] truncate">{app.path}</div>
                          {app.keywords && (
                            <div className="text-[11px] text-[#9CA3AF] truncate">{app.keywords}</div>
                          )}
                        </div>
                        <button
                          type="button"
                          onClick={() => handleDeleteApp(app.id)}
                          aria-label={`Remove ${app.name}`}
                          className="p-1.5 rounded-lg text-[#6B7280] hover:text-[#F25F5C] hover:bg-[#14161B] cursor-pointer"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
