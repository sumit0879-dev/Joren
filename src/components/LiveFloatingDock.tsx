import React, { useEffect, useRef } from 'react';
import { Monitor, MonitorOff, Eraser, Square, ArrowUpRight } from 'lucide-react';
import { useApp } from '../context/AppContext';
import * as tauriService from '../services/tauri';
import { browserController, type ClippingSource } from '../services/browserController';

export const LiveFloatingDock: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    liveStatus,
    stopLive,
    toggleScreenShare,
    clearOverlay,
    overlayState,
    controlMode,
    computerControl,
    lastLiveAction,
    showToast,
  } = useApp();

  const isDesktopActive = computerControl?.control_state === 'AI_CONTROLLED';
  const shouldShow =
    activeTab !== 'voice' && (liveStatus.active || liveStatus.screenShare || isDesktopActive);
  const dockRef = useRef<HTMLDivElement>(null);

  // Sync airspace clipping cutout when floating over the native Browser CEF HWND
  useEffect(() => {
    const clipSource = 'livedock' as ClippingSource;
    if (!shouldShow || activeTab !== 'browser' || !dockRef.current) {
      browserController.setClippingRegion([], clipSource);
      return;
    }

    const updateClip = () => {
      if (!dockRef.current) return;
      const r = dockRef.current.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        browserController.setClippingRegion(
          [{ x: Math.round(r.left), y: Math.round(r.top), width: Math.round(r.width), height: Math.round(r.height) }],
          clipSource
        );
      }
    };

    updateClip();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(updateClip) : null;
    ro?.observe(dockRef.current);
    window.addEventListener('resize', updateClip);

    return () => {
      ro?.disconnect();
      window.removeEventListener('resize', updateClip);
      browserController.setClippingRegion([], clipSource);
    };
  }, [shouldShow, activeTab, isDesktopActive, liveStatus.state, liveStatus.screenShare, overlayState.visible, overlayState.numbersShown]);

  // Double-Esc global stop shortcut when dock is active
  useEffect(() => {
    if (!shouldShow) return;
    let lastEsc = 0;
    const onKey = async (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      const now = Date.now();
      if (now - lastEsc < 550) {
        lastEsc = 0;
        try {
          if (isDesktopActive) {
            await tauriService.pauseAiComputerControl('Double-Escape emergency stop');
            await tauriService.releaseAiComputerControl();
          }
          await stopLive();
          await clearOverlay();
          showToast('Stopped live session and desktop control', 'info');
        } catch {}
      } else {
        lastEsc = now;
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [shouldShow, isDesktopActive, stopLive, clearOverlay, showToast]);

  if (!shouldShow) return null;

  const modeLabel =
    controlMode === 'guide' ? 'Guide' : controlMode === 'background' ? 'Background' : 'Execute';

  const statusText =
    isDesktopActive
      ? lastLiveAction || 'Controlling desktop'
      : liveStatus.state === 'speaking'
      ? 'Speaking'
      : liveStatus.state === 'acting'
      ? lastLiveAction || 'Working'
      : liveStatus.screenShare
      ? 'Watching screen'
      : 'Listening';

  const dotColor =
    isDesktopActive
      ? 'bg-[#F25F5C]'
      : liveStatus.state === 'speaking'
      ? 'bg-[#F5A524]'
      : 'bg-[#6E7BFF]';

  const handleEmergencyStop = async () => {
    try {
      if (isDesktopActive) {
        await tauriService.pauseAiComputerControl('Stopped from floating dock');
        await tauriService.releaseAiComputerControl();
      }
      await stopLive();
      await clearOverlay();
      showToast('Live session stopped', 'info');
    } catch (e: any) {
      showToast('Could not stop session: ' + (e?.message || e), 'error');
    }
  };

  return (
    <div
      ref={dockRef}
      className="fixed bottom-4 left-1/2 -translate-x-1/2 z-50 max-w-[calc(100vw-2rem)]"
      role="region"
      aria-label="Active live session controls"
    >
      <div className="flex items-center gap-2 px-3 py-2 rounded-full bg-[#14161B]/95 backdrop-blur-xl border border-white/[0.12] shadow-studio-lg text-xs text-[#F3F4F6]">
        {/* Live status dot + mode */}
        <button
          type="button"
          onClick={() => setActiveTab('voice')}
          className="flex items-center gap-2 pr-2 border-r border-white/[0.08] hover:text-white transition cursor-pointer"
          title="Return to Voice Stage"
        >
          <span className={`w-2 h-2 rounded-full shrink-0 animate-pulse ${dotColor}`} />
          <span className="font-medium whitespace-nowrap">{statusText}</span>
          <span className="hidden sm:inline text-[11px] text-[#9CA3AF] px-1.5 py-0.5 rounded-full bg-[#1C1F26] border border-white/[0.06]">
            {modeLabel}
          </span>
          <ArrowUpRight className="w-3.5 h-3.5 text-[#6B7280]" />
        </button>

        {/* Screen Share toggle */}
        <button
          type="button"
          onClick={toggleScreenShare}
          className={`p-1.5 rounded-full transition cursor-pointer ${
            liveStatus.screenShare
              ? 'bg-[#F5A524]/15 text-[#F5A524] border border-[#F5A524]/30'
              : 'text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] border border-transparent'
          }`}
          title={liveStatus.screenShare ? 'Stop screen share' : 'Share screen'}
          aria-label={liveStatus.screenShare ? 'Stop screen share' : 'Share screen'}
        >
          {liveStatus.screenShare ? (
            <MonitorOff className="w-3.5 h-3.5" />
          ) : (
            <Monitor className="w-3.5 h-3.5" />
          )}
        </button>

        {/* Clear Overlay */}
        {(overlayState.visible || overlayState.numbersShown) && (
          <button
            type="button"
            onClick={clearOverlay}
            className="p-1.5 rounded-full text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition cursor-pointer"
            title="Clear overlay"
            aria-label="Clear overlay"
          >
            <Eraser className="w-3.5 h-3.5" />
          </button>
        )}

        {/* Emergency Stop */}
        <button
          type="button"
          onClick={handleEmergencyStop}
          className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-[#F25F5C] hover:bg-[#e54f4c] text-white font-medium transition cursor-pointer"
          title="Stop live session (Esc twice)"
        >
          <Square className="w-2.5 h-2.5 fill-current" />
          <span>Stop</span>
          <span className="hidden sm:inline font-mono text-[10px] opacity-80">Esc×2</span>
        </button>
      </div>
    </div>
  );
};
