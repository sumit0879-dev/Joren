import React, { useState, useEffect, useRef } from 'react';
import { useApp } from '../context/AppContext';
import {
  isTauri,
  invoke,
  pauseAiComputerControl,
  releaseAiComputerControl,
} from '../services/tauri';
import { browserController } from '../services/browserController';
import {
  PanelRightClose,
  PanelRightOpen,
  ChevronDown,
  Check,
  Square,
} from 'lucide-react';

interface TopHudBarProps {
  isTelemetryOpen: boolean;
  onToggleTelemetry: () => void;
}

const PROVIDER_SHORT: Record<string, string> = {
  gemini: 'Gemini',
  openai: 'OpenAI',
  openrouter: 'OpenRouter',
};

export const TopHudBar: React.FC<TopHudBarProps> = ({
  isTelemetryOpen,
  onToggleTelemetry,
}) => {
  const {
    activeTab,
    settings,
    updateSetting,
    providers,
    showToast,
    isSpeaking,
    isRecording,
    liveStatus,
    computerControl,
    lastLiveAction,
  } = useApp();

  const [latency, setLatency] = useState<number | null>(null);
  const [isModelMenuOpen, setIsModelMenuOpen] = useState(false);
  const modelMenuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setIsModelMenuOpen(false);
  }, [activeTab]);

  // Synchronize clipping region with native browser when model dropdown is open
  useEffect(() => {
    if (isModelMenuOpen && activeTab === 'browser') {
      const updateClip = () => {
        if (modelMenuRef.current) {
          const rect = modelMenuRef.current.getBoundingClientRect();
          browserController.setClippingRegion(
            [
              {
                x: Math.round(rect.left),
                y: Math.round(rect.top),
                width: Math.round(rect.width),
                height: Math.round(rect.height),
              },
            ],
            'topbar'
          );
        }
      };
      updateClip();
      const t = setTimeout(updateClip, 50);
      return () => {
        clearTimeout(t);
        browserController.setClippingRegion([], 'topbar');
      };
    } else {
      browserController.setClippingRegion([], 'topbar');
    }
  }, [isModelMenuOpen, activeTab]);

  useEffect(() => {
    if (!isModelMenuOpen) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setIsModelMenuOpen(false);
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isModelMenuOpen]);

  useEffect(() => {
    const handleClickOutside = (event: MouseEvent | TouchEvent) => {
      if (modelMenuRef.current && !modelMenuRef.current.contains(event.target as Node)) {
        setIsModelMenuOpen(false);
      }
    };
    if (isModelMenuOpen) {
      document.addEventListener('mousedown', handleClickOutside);
      document.addEventListener('touchstart', handleClickOutside);
    }
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('touchstart', handleClickOutside);
    };
  }, [isModelMenuOpen]);

  // Measure real IPC roundtrip latency every 5s
  useEffect(() => {
    const measureLatency = async () => {
      if (!isTauri()) return;
      const t0 = performance.now();
      try {
        await invoke('ping');
        setLatency(Math.max(1, Math.round(performance.now() - t0)));
      } catch {}
    };
    measureLatency();
    const interval = setInterval(measureLatency, 5000);
    return () => clearInterval(interval);
  }, []);

  const studioProviders = providers.filter((p) =>
    ['gemini', 'openai', 'openrouter'].includes(p.id)
  );
  const activeProvider = studioProviders.find((p) => p.id === settings.selectedProvider) || studioProviders[0];
  const activeModelObj = activeProvider?.models.find((m) => m.id === settings.selectedModel);
  const activeModelLabel = activeModelObj?.label || settings.selectedModel || 'Choose model';

  const handleQuickProvider = async (providerId: string) => {
    await updateSetting('aiMode', 'api');
    await updateSetting('selectedProvider', providerId);
    const prov = studioProviders.find((p) => p.id === providerId);
    if (prov && prov.models.length > 0) {
      await updateSetting('selectedModel', prov.models[0].id);
    }
    showToast(`Switched to ${PROVIDER_SHORT[providerId] || providerId}`, 'info');
  };

  const handleSelectModel = async (providerId: string, modelId: string, modelLabel: string) => {
    await updateSetting('aiMode', 'api');
    await updateSetting('selectedProvider', providerId);
    await updateSetting('selectedModel', modelId);
    setIsModelMenuOpen(false);
    showToast(`Model: ${modelLabel}`, 'info');
  };

  const isDesktopActive = computerControl?.control_state === 'AI_CONTROLLED';
  const statusDotClass =
    isDesktopActive
      ? 'bg-[#F25F5C]'
      : liveStatus.state === 'speaking' || isSpeaking
      ? 'bg-[#F5A524]'
      : liveStatus.active || isRecording
      ? 'bg-[#6E7BFF]'
      : 'bg-[#34D399]';

  const statusLabel = isDesktopActive
    ? 'Controlling'
    : liveStatus.state === 'speaking' || isSpeaking
    ? 'Speaking'
    : liveStatus.state === 'listening' || isRecording
    ? 'Listening'
    : liveStatus.state === 'acting'
    ? 'Acting'
    : 'Ready';

  return (
    <header className="h-11 bg-[#0D0E11]/95 backdrop-blur-xl border-b border-white/[0.07] px-3.5 flex items-center justify-between z-40 select-none relative shrink-0">
      {/* Left: Geometric Joren Mark + State Dot */}
      <div className="flex items-center gap-3 min-w-0">
        <div className="flex items-center gap-2">
          <div className="w-6 h-6 rounded-lg bg-[#6E7BFF]/15 border border-[#6E7BFF]/35 flex items-center justify-center shrink-0">
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <circle cx="8" cy="8" r="5.5" stroke="#6E7BFF" strokeWidth="1.75" />
              <circle cx="8" cy="8" r="2.2" fill="#F3F4F6" />
            </svg>
          </div>
          <span className="text-[13px] font-semibold text-[#F3F4F6] tracking-tight">
            Joren
          </span>
        </div>

        <div className="hidden sm:flex items-center gap-1.5 pl-2.5 border-l border-white/[0.07] text-[12px] text-[#9CA3AF]">
          <span className={`w-1.5 h-1.5 rounded-full ${statusDotClass} ${liveStatus.active || isDesktopActive ? 'animate-pulse' : ''}`} />
          <span>{statusLabel}</span>
        </div>
      </div>

      {/* Center: Compact 3-Provider Switcher + Model Dropdown */}
      <div className="hidden md:flex items-center gap-2" ref={modelMenuRef}>
        <div className="flex items-center p-0.5 rounded-lg bg-[#14161B] border border-white/[0.07]">
          {studioProviders.map((prov) => {
            const isActive = settings.selectedProvider === prov.id;
            return (
              <button
                key={prov.id}
                type="button"
                onClick={() => handleQuickProvider(prov.id)}
                className={`px-2.5 py-1 rounded-md text-[12px] font-medium transition cursor-pointer ${
                  isActive
                    ? 'bg-[#1C1F26] text-[#F3F4F6] border border-white/[0.09]'
                    : 'text-[#9CA3AF] hover:text-[#F3F4F6] border border-transparent'
                }`}
              >
                {PROVIDER_SHORT[prov.id] || prov.name}
              </button>
            );
          })}
        </div>

        <div className="relative">
          <button
            type="button"
            onClick={() => setIsModelMenuOpen((prev) => !prev)}
            aria-label="Choose model"
            className="flex items-center gap-1.5 h-7 px-2.5 rounded-lg bg-[#14161B] hover:bg-[#1C1F26] border border-white/[0.07] hover:border-white/[0.14] text-[12px] text-[#F3F4F6] max-w-[190px] transition cursor-pointer"
          >
            <span className="truncate">{activeModelLabel}</span>
            <ChevronDown
              className={`w-3.5 h-3.5 text-[#6B7280] shrink-0 transition-transform ${
                isModelMenuOpen ? 'rotate-180' : ''
              }`}
            />
          </button>

          {isModelMenuOpen && (
            <div className="absolute right-0 mt-1.5 w-72 bg-[#14161B] border border-white/[0.12] rounded-xl shadow-studio-lg z-50 p-1.5 space-y-2 animate-fade-in">
              <div className="max-h-72 overflow-y-auto custom-scrollbar space-y-2 p-1">
                {studioProviders.map((prov) => (
                  <div key={prov.id} className="space-y-0.5">
                    <div className="px-2 py-1 text-[11px] font-medium text-[#6B7280]">
                      {prov.name}
                    </div>
                    {prov.models.length === 0 ? (
                      <div className="px-2 py-1 text-[11px] text-[#6B7280]">
                        No models fetched yet. Open Settings to discover models.
                      </div>
                    ) : (
                      prov.models.map((m) => {
                        const isSelected =
                          settings.selectedProvider === prov.id && settings.selectedModel === m.id;
                        return (
                          <button
                            key={m.id}
                            type="button"
                            onClick={() => handleSelectModel(prov.id, m.id, m.label)}
                            className={`w-full px-2.5 py-1.5 rounded-lg text-left transition flex items-center justify-between cursor-pointer ${
                              isSelected
                                ? 'bg-[#6E7BFF]/15 text-[#F3F4F6] border border-[#6E7BFF]/30'
                                : 'text-[#9CA3AF] hover:bg-[#1C1F26] hover:text-[#F3F4F6] border border-transparent'
                            }`}
                          >
                            <div className="truncate mr-2">
                              <div className="truncate text-[12px] font-medium">{m.label}</div>
                              <div className="truncate text-[10px] font-mono text-[#6B7280]">{m.id}</div>
                            </div>
                            {isSelected && <Check className="w-3.5 h-3.5 text-[#6E7BFF] shrink-0" />}
                          </button>
                        );
                      })
                    )}
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Right: Latency Chip + Emergency Stop + Inspector Toggle */}
      <div className="flex items-center gap-2">
        {isDesktopActive && (
          <button
            type="button"
            onClick={async () => {
              try {
                await pauseAiComputerControl('Stopped from header');
                await releaseAiComputerControl();
                showToast('Desktop control stopped', 'info');
              } catch (err: any) {
                showToast('Failed to stop: ' + (err?.message || err), 'error');
              }
            }}
            className="flex items-center gap-1.5 h-7 px-2.5 rounded-lg bg-[#F25F5C] hover:bg-[#e54f4c] text-white text-[12px] font-medium transition cursor-pointer"
            title={lastLiveAction || 'Stop desktop control'}
          >
            <Square className="w-2.5 h-2.5 fill-current" />
            <span>Stop</span>
          </button>
        )}

        <div
          className="hidden sm:flex items-center gap-1.5 h-7 px-2 rounded-lg bg-[#14161B] border border-white/[0.07] text-[11px] font-mono text-[#9CA3AF]"
          title="Host IPC roundtrip latency"
        >
          <span className="w-1.5 h-1.5 rounded-full bg-[#34D399]" />
          <span>{latency !== null ? `${latency}ms` : '—'}</span>
        </div>

        <button
          type="button"
          onClick={onToggleTelemetry}
          aria-label={isTelemetryOpen ? 'Close Inspector (Ctrl+B)' : 'Open Inspector (Ctrl+B)'}
          title={isTelemetryOpen ? 'Close Inspector (Ctrl+B)' : 'Open Inspector (Ctrl+B)'}
          className={`h-7 px-2 rounded-lg border flex items-center gap-1.5 text-[12px] transition cursor-pointer ${
            isTelemetryOpen
              ? 'bg-[#6E7BFF]/15 border-[#6E7BFF]/35 text-[#F3F4F6]'
              : 'bg-[#14161B] border-white/[0.07] text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26]'
          }`}
        >
          {isTelemetryOpen ? (
            <PanelRightClose className="w-3.5 h-3.5" />
          ) : (
            <PanelRightOpen className="w-3.5 h-3.5" />
          )}
          <span className="hidden lg:inline">Inspector</span>
        </button>
      </div>
    </header>
  );
};
