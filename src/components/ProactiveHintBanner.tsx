import React, { useEffect, useRef, useState } from 'react';
import { Sparkles, X, ArrowRight, Mic } from 'lucide-react';
import { useApp } from '../context/AppContext';
import {
  onProactiveHint,
  onWakeWord,
  type ProactiveHint,
  type WakeWordEvent,
} from '../services/tauri';
import { browserController } from '../services/browserController';

export const ProactiveHintBanner: React.FC = () => {
  const { activeTab, setActiveTab, showToast } = useApp();
  const [hint, setHint] = useState<ProactiveHint | null>(null);
  const [wakeBanner, setWakeBanner] = useState<WakeWordEvent | null>(null);

  const activeTabRef = useRef(activeTab);
  const setActiveTabRef = useRef(setActiveTab);
  const showToastRef = useRef(showToast);
  activeTabRef.current = activeTab;
  setActiveTabRef.current = setActiveTab;
  showToastRef.current = showToast;

  useEffect(() => {
    let cancelled = false;
    let unsubHint: (() => void) | undefined;
    let unsubWake: (() => void) | undefined;
    let hintTimer: ReturnType<typeof setTimeout> | undefined;
    let wakeTimer: ReturnType<typeof setTimeout> | undefined;

    onProactiveHint((h) => {
      if (cancelled) return;
      setHint(h);
      if (hintTimer) clearTimeout(hintTimer);
      hintTimer = setTimeout(() => {
        setHint((prev) => (prev?.id === h.id ? null : prev));
      }, 15000);
    }).then((u) => {
      if (cancelled) {
        u();
      } else {
        unsubHint = u;
      }
    });

    onWakeWord((evt) => {
      if (cancelled) return;
      setWakeBanner(evt);
      setActiveTabRef.current('chat');
      if (activeTabRef.current === 'browser') {
        browserController.hide();
      }
      showToastRef.current(
        evt.trailingCommand
          ? `Wake Word "Joren": ${evt.trailingCommand}`
          : 'Wake Word "Joren" detected — ready!',
        'info'
      );
      window.dispatchEvent(
        new CustomEvent('joren-wake-word-activated', { detail: evt })
      );
      if (wakeTimer) clearTimeout(wakeTimer);
      wakeTimer = setTimeout(() => {
        setWakeBanner((prev) => (prev?.timestamp === evt.timestamp ? null : prev));
      }, 5000);
    }).then((u) => {
      if (cancelled) {
        u();
      } else {
        unsubWake = u;
      }
    });

    return () => {
      cancelled = true;
      if (hintTimer) clearTimeout(hintTimer);
      if (wakeTimer) clearTimeout(wakeTimer);
      unsubHint?.();
      unsubWake?.();
    };
  }, []);

  const handleAcceptHint = () => {
    if (!hint) return;
    setActiveTab('chat');
    if (activeTab === 'browser') {
      browserController.hide();
    }
    window.dispatchEvent(
      new CustomEvent('joren-prefill-chat', {
        detail: { prompt: hint.suggested_prompt, autoSubmit: false },
      })
    );
    setHint(null);
  };

  return (
    <>
      {wakeBanner && (
        <div className="fixed top-14 left-1/2 -translate-x-1/2 z-[150] flex items-center gap-2.5 px-4 py-2 rounded-full bg-[#14161B]/95 border border-[#F5A524]/40 text-[#F3F4F6] shadow-[0_12px_32px_rgba(0,0,0,0.45)] backdrop-blur-xl">
          <span className="w-2 h-2 rounded-full bg-[#F5A524] animate-pulse" />
          <Mic className="w-3.5 h-3.5 text-[#F5A524]" />
          <span className="text-xs font-medium tracking-tight">
            Listening{wakeBanner.trailingCommand ? `: "${wakeBanner.trailingCommand}"` : '...'}
          </span>
        </div>
      )}

      {hint && (
        <div className="fixed bottom-5 right-6 z-[140] w-[340px] rounded-2xl bg-[#14161B]/96 border border-white/[0.08] shadow-[0_16px_40px_rgba(0,0,0,0.5)] backdrop-blur-xl p-4 text-[#F3F4F6]">
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-center gap-2.5">
              <div className="p-1.5 rounded-lg bg-[#6E7BFF]/12 border border-[#6E7BFF]/25 text-[#6E7BFF]">
                <Sparkles className="w-3.5 h-3.5" />
              </div>
              <div>
                <div className="text-xs font-semibold text-[#F3F4F6]">{hint.title}</div>
                <div className="text-[11px] text-[#9CA3AF]">
                  {hint.category} · {hint.app_name}
                </div>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setHint(null)}
              className="p-1 rounded-lg text-[#6B7280] hover:text-[#F3F4F6] hover:bg-white/[0.06] transition cursor-pointer"
              title="Dismiss suggestion"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
          <p className="text-xs text-[#9CA3AF] mt-2.5 leading-relaxed">{hint.message}</p>
          <div className="mt-3.5 flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={() => setHint(null)}
              className="px-2.5 py-1.5 rounded-lg text-xs text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-white/[0.05] transition cursor-pointer"
            >
              Dismiss
            </button>
            <button
              type="button"
              onClick={handleAcceptHint}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#6E7BFF] hover:bg-[#818CFF] text-white text-xs font-medium transition cursor-pointer"
            >
              <span>Ask Joren</span>
              <ArrowRight className="w-3 h-3" />
            </button>
          </div>
        </div>
      )}
    </>
  );
};
