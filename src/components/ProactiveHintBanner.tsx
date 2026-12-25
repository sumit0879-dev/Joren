import React, { useEffect, useState } from 'react';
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

  useEffect(() => {
    let unsubHint: (() => void) | undefined;
    let unsubWake: (() => void) | undefined;

    onProactiveHint((h) => {
      setHint(h);
      setTimeout(() => {
        setHint((prev) => (prev?.id === h.id ? null : prev));
      }, 15000);
    }).then((u) => {
      unsubHint = u;
    });

    onWakeWord((evt) => {
      setWakeBanner(evt);
      setActiveTab('chat');
      if (activeTab === 'browser') {
        browserController.hide();
      }
      showToast(
        evt.trailingCommand
          ? `Wake Word "Joren": ${evt.trailingCommand}`
          : 'Wake Word "Joren" detected — ready!',
        'info'
      );
      window.dispatchEvent(
        new CustomEvent('joren-wake-word-activated', { detail: evt })
      );
      setTimeout(() => {
        setWakeBanner((prev) => (prev?.timestamp === evt.timestamp ? null : prev));
      }, 5000);
    }).then((u) => {
      unsubWake = u;
    });

    return () => {
      unsubHint?.();
      unsubWake?.();
    };
  }, [activeTab, setActiveTab, showToast]);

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
        <div className="fixed top-14 left-1/2 -translate-x-1/2 z-[150] flex items-center gap-2.5 px-4 py-2 rounded-full bg-cyan-950/90 border border-cyan-400/50 text-cyan-100 shadow-lg shadow-cyan-500/20 backdrop-blur-xl animate-pulse">
          <Mic className="w-4 h-4 text-cyan-400" />
          <span className="text-xs font-semibold tracking-wide">
            Joren Listening{wakeBanner.trailingCommand ? `: "${wakeBanner.trailingCommand}"` : '...'}
          </span>
        </div>
      )}

      {hint && (
        <div className="fixed bottom-5 right-6 z-[140] w-[340px] rounded-2xl bg-slate-950/95 border border-cyan-500/35 shadow-2xl shadow-black/70 backdrop-blur-xl p-3.5 text-slate-100">
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-center gap-2">
              <div className="p-1.5 rounded-lg bg-cyan-500/15 border border-cyan-500/30 text-cyan-400">
                <Sparkles className="w-3.5 h-3.5" />
              </div>
              <div>
                <div className="text-xs font-bold text-white">{hint.title}</div>
                <div className="text-[10px] font-mono text-cyan-300/80 uppercase">
                  {hint.category} · {hint.app_name}
                </div>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setHint(null)}
              className="p-1 rounded-lg text-slate-400 hover:text-white hover:bg-white/10 transition cursor-pointer"
              title="Dismiss suggestion"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
          <p className="text-xs text-slate-300 mt-2 leading-relaxed">{hint.message}</p>
          <div className="mt-3 flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={() => setHint(null)}
              className="px-2.5 py-1 rounded-lg text-[11px] text-slate-400 hover:text-white hover:bg-white/5 transition cursor-pointer"
            >
              Dismiss
            </button>
            <button
              type="button"
              onClick={handleAcceptHint}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-cyan-500 hover:bg-cyan-400 text-slate-950 text-[11px] font-bold transition cursor-pointer"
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
