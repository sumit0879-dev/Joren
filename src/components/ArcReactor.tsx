import React, { useEffect, useState, useRef } from 'react';
import { Mic, Volume2, AlertCircle, Sparkles, Square } from 'lucide-react';
import { eventRouter } from '../events';
import { useApp } from '../context/AppContext';

export type VoiceOrbStatus =
  | 'idle'
  | 'standby'
  | 'listening'
  | 'processing'
  | 'acting'
  | 'speaking'
  | 'online'
  | 'error';

interface ArcReactorProps {
  status?: VoiceOrbStatus;
  isListening?: boolean;
  onTriggerMic?: () => void;
  size?: number;
  compact?: boolean;
  variant?: 'lg' | 'sm';
  className?: string;
}

const SEGMENT_COUNT = 24;

const mapBandsTo24 = (bands: number[]): number[] => {
  const out: number[] = [];
  for (let i = 0; i < SEGMENT_COUNT; i++) {
    // Mirror 8 bands smoothly around the full circle
    const t = i / SEGMENT_COUNT;
    const mirror = t <= 0.5 ? t * 2 : (1 - t) * 2;
    const bandPos = mirror * (bands.length - 1);
    const lo = Math.floor(bandPos);
    const hi = Math.min(bands.length - 1, lo + 1);
    const frac = bandPos - lo;
    const interpolated = (bands[lo] ?? 0) * (1 - frac) + (bands[hi] ?? 0) * frac;
    const pct = Math.max(0.08, Math.min(1, interpolated / 10000));
    out.push(pct);
  }
  return out;
};

export const ArcReactor: React.FC<ArcReactorProps> = ({
  status = 'idle',
  isListening = false,
  onTriggerMic,
  size = 240,
  compact = false,
  variant,
  className = '',
}) => {
  const { isSpeaking = false } = useApp();
  const isCompact = compact || variant === 'sm';

  const [segments, setSegments] = useState<number[]>(() => Array(SEGMENT_COUNT).fill(0.12));
  const [activeRms, setActiveRms] = useState<number>(0);
  const [voiceDirection, setVoiceDirection] = useState<'input' | 'output' | 'idle'>('idle');
  const [isSpeechActive, setIsSpeechActive] = useState<boolean>(false);
  const [isHovered, setIsHovered] = useState<boolean>(false);
  const [reducedMotion, setReducedMotion] = useState<boolean>(false);
  const lastPacketTimeRef = useRef<number>(Date.now());

  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return;
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    setReducedMotion(mq.matches);
    const handler = (e: MediaQueryListEvent) => setReducedMotion(e.matches);
    mq.addEventListener?.('change', handler);
    return () => mq.removeEventListener?.('change', handler);
  }, []);

  // Gentle breathing wave fallback when speaking without DSP packets
  useEffect(() => {
    if (reducedMotion || (!isSpeaking && status !== 'speaking')) return;
    if (activeRms > 50) return;

    const timer = setInterval(() => {
      const t = Date.now() / 220;
      setSegments(
        Array.from({ length: SEGMENT_COUNT }, (_, i) => {
          const wave = Math.sin(t + (i * Math.PI * 2) / 6) * 0.25 + 0.42;
          return Math.max(0.12, Math.min(0.85, wave));
        })
      );
    }, 65);
    return () => clearInterval(timer);
  }, [isSpeaking, status, activeRms, reducedMotion]);

  // Subscribe to real signal-driven VisualizerEnergy events
  useEffect(() => {
    const unsubscribe = eventRouter.onCategory('voice', (envelope) => {
      const data = envelope.payload?.data;
      if (!data) return;

      if (data.voice_event === 'visualizer_energy') {
        const { rms, bands, is_speech, direction } = data.data;
        lastPacketTimeRef.current = Date.now();
        setActiveRms(rms);
        setIsSpeechActive(is_speech);
        setVoiceDirection(direction === 'output' ? 'output' : 'input');

        if (Array.isArray(bands) && bands.length >= 8) {
          setSegments(mapBandsTo24(bands));
        } else {
          const level = Math.max(0.12, Math.min(1, rms / 10000));
          setSegments(
            Array.from({ length: SEGMENT_COUNT }, (_, i) =>
              Math.max(0.1, Math.min(1, level * (0.75 + 0.25 * Math.sin(i * 0.9))))
            )
          );
        }
      } else if (data.voice_event === 'duplex_state_changed') {
        const duplex = (data.data as any)?.state ?? data.data;
        if (duplex?.output === 'assistant_speaking') {
          setVoiceDirection('output');
          setIsSpeechActive(true);
        } else if (duplex?.input === 'user_speaking') {
          setVoiceDirection('input');
          setIsSpeechActive(true);
        } else {
          setVoiceDirection('idle');
          setIsSpeechActive(false);
        }
      }
    });

    const decayInterval = setInterval(() => {
      const elapsed = Date.now() - lastPacketTimeRef.current;
      if (elapsed > 110) {
        setActiveRms((prev) => Math.max(0, Math.round(prev * 0.82)));
        setSegments((prev) => prev.map((v) => Math.max(0.1, v * 0.88)));
        if (elapsed > 360) {
          setIsSpeechActive(false);
          setVoiceDirection('idle');
        }
      }
    }, 60);

    return () => {
      unsubscribe();
      clearInterval(decayInterval);
    };
  }, []);

  const normalizedStatus: 'idle' | 'listening' | 'speaking' | 'acting' | 'error' = (() => {
    if (status === 'error') return 'error';
    if (isListening) return 'listening';
    if (isSpeaking) return 'speaking';
    if (isSpeechActive && voiceDirection === 'output') return 'speaking';
    if (isSpeechActive && voiceDirection === 'input') return 'listening';
    if (status === 'speaking') return 'speaking';
    if (status === 'listening') return 'listening';
    if (status === 'acting' || status === 'processing') return 'acting';
    return 'idle';
  })();

  const palette = {
    idle: {
      aura: 'rgba(110, 123, 255, 0.16)',
      auraOuter: 'rgba(110, 123, 255, 0.06)',
      sphere: 'radial-gradient(circle at 35% 30%, #8E98FF 0%, #525ED9 48%, #262A54 100%)',
      ringStroke: 'rgba(110, 123, 255, 0.34)',
      border: 'rgba(255, 255, 255, 0.14)',
      label: 'Tap to start live voice',
      iconColor: '#F3F4F6',
    },
    listening: {
      aura: 'rgba(110, 123, 255, 0.32)',
      auraOuter: 'rgba(110, 123, 255, 0.11)',
      sphere: 'radial-gradient(circle at 35% 30%, #A6AEFF 0%, #6E7BFF 46%, #2F3882 100%)',
      ringStroke: 'rgba(110, 123, 255, 0.78)',
      border: 'rgba(180, 188, 255, 0.38)',
      label: 'Joren is listening. Tap to stop',
      iconColor: '#FFFFFF',
    },
    speaking: {
      aura: 'rgba(245, 165, 36, 0.28)',
      auraOuter: 'rgba(245, 165, 36, 0.09)',
      sphere: 'radial-gradient(circle at 35% 30%, #FCD385 0%, #F5A524 48%, #6B4110 100%)',
      ringStroke: 'rgba(245, 165, 36, 0.80)',
      border: 'rgba(253, 211, 133, 0.4)',
      label: 'Joren is speaking. Tap to interrupt',
      iconColor: '#111318',
    },
    acting: {
      aura: 'rgba(148, 120, 255, 0.28)',
      auraOuter: 'rgba(245, 165, 36, 0.10)',
      sphere: 'radial-gradient(circle at 35% 30%, #C4B5FD 0%, #7C6EFF 46%, #6B4110 100%)',
      ringStroke: 'rgba(167, 139, 250, 0.78)',
      border: 'rgba(221, 214, 254, 0.35)',
      label: 'Joren is acting on screen. Tap to stop',
      iconColor: '#FFFFFF',
    },
    error: {
      aura: 'rgba(242, 95, 92, 0.26)',
      auraOuter: 'rgba(242, 95, 92, 0.08)',
      sphere: 'radial-gradient(circle at 35% 30%, #F99896 0%, #F25F5C 50%, #5F2020 100%)',
      ringStroke: 'rgba(242, 95, 92, 0.72)',
      border: 'rgba(249, 152, 150, 0.38)',
      label: 'Voice session error. Tap to retry',
      iconColor: '#FFFFFF',
    },
  }[normalizedStatus];

  const energyBoost = reducedMotion ? 0 : Math.min(0.14, (activeRms / 10000) * 0.24);
  const orbScale = 1 + energyBoost + (isHovered ? 0.03 : 0);

  if (isCompact) {
    const compactSize = size && size < 80 ? size : 40;
    return (
      <button
        type="button"
        onClick={onTriggerMic}
        aria-label={palette.label}
        title={palette.label}
        className={`relative flex items-center justify-center rounded-full cursor-pointer transition-transform duration-150 focus-visible:ring-2 focus-visible:ring-[#6E7BFF] ${className}`}
        style={{ width: compactSize, height: compactSize }}
      >
        <span
          className={`absolute inset-0 rounded-full ${
            !reducedMotion && normalizedStatus !== 'idle' ? 'animate-breathe' : ''
          }`}
          style={{
            background: `radial-gradient(circle, ${palette.aura} 0%, transparent 72%)`,
            transform: `scale(${1.18 + energyBoost})`,
          }}
        />
        <span
          className="relative flex items-center justify-center rounded-full transition-transform duration-100"
          style={{
            width: compactSize - 8,
            height: compactSize - 8,
            background: palette.sphere,
            border: `1px solid ${palette.border}`,
            transform: `scale(${1 + energyBoost * 0.6})`,
            boxShadow: `0 6px 20px ${palette.aura}`,
          }}
        >
          {normalizedStatus === 'error' ? (
            <AlertCircle className="w-3.5 h-3.5" style={{ color: palette.iconColor }} />
          ) : normalizedStatus === 'speaking' ? (
            <Volume2 className="w-3.5 h-3.5" style={{ color: palette.iconColor }} />
          ) : normalizedStatus === 'listening' ? (
            <Square className="w-3 h-3 fill-current" style={{ color: palette.iconColor }} />
          ) : (
            <Mic className="w-3.5 h-3.5" style={{ color: palette.iconColor }} />
          )}
        </span>
      </button>
    );
  }

  const orbCoreSize = Math.round(size * 0.48);
  const svgRadius = size * 0.34;
  const center = size / 2;

  return (
    <div
      className={`relative flex items-center justify-center select-none ${className}`}
      style={{ width: size, height: size }}
    >
      {/* Ambient layered aura */}
      <div
        className={`absolute inset-0 rounded-full pointer-events-none transition-all duration-500 ${
          !reducedMotion ? 'animate-breathe' : ''
        }`}
        style={{
          background: `radial-gradient(circle, ${palette.aura} 0%, ${palette.auraOuter} 45%, transparent 72%)`,
          transform: `scale(${1.02 + energyBoost * 0.9})`,
        }}
      />

      {/* Soft concentric studio ring */}
      <div
        className="absolute rounded-full pointer-events-none transition-colors duration-500"
        style={{
          width: size * 0.78,
          height: size * 0.78,
          border: '1px solid rgba(255, 255, 255, 0.06)',
        }}
      />

      {/* 24-segment circular real-time acoustic wave */}
      <svg
        className="absolute inset-0 w-full h-full pointer-events-none"
        viewBox={`0 0 ${size} ${size}`}
        aria-hidden="true"
      >
        {segments.map((amp, idx) => {
          const angle = (idx / SEGMENT_COUNT) * Math.PI * 2 - Math.PI / 2;
          const baseLen = normalizedStatus === 'idle' ? size * 0.025 : size * 0.032;
          const activeLen =
            normalizedStatus === 'idle'
              ? size * 0.018 * amp
              : size * 0.095 * amp;
          const r1 = svgRadius;
          const r2 = svgRadius + baseLen + activeLen;
          const x1 = center + Math.cos(angle) * r1;
          const y1 = center + Math.sin(angle) * r1;
          const x2 = center + Math.cos(angle) * r2;
          const y2 = center + Math.sin(angle) * r2;

          return (
            <line
              key={idx}
              x1={x1}
              y1={y1}
              x2={x2}
              y2={y2}
              stroke={palette.ringStroke}
              strokeWidth={Math.max(2.5, size * 0.014)}
              strokeLinecap="round"
              style={{
                transition: reducedMotion ? 'none' : 'all 75ms ease-out',
                opacity: normalizedStatus === 'idle' ? 0.35 + amp * 0.25 : 0.45 + amp * 0.55,
              }}
            />
          );
        })}
      </svg>

      {/* Satin-glass interactive central voice orb */}
      <button
        type="button"
        onClick={onTriggerMic}
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
        aria-label={palette.label}
        title={palette.label}
        className="relative z-10 rounded-full flex items-center justify-center cursor-pointer transition-transform duration-150 active:scale-95 focus:outline-none focus-visible:ring-2 focus-visible:ring-[#6E7BFF] focus-visible:ring-offset-4 focus-visible:ring-offset-[#0D0E11]"
        style={{
          width: orbCoreSize,
          height: orbCoreSize,
          background: palette.sphere,
          border: `1px solid ${palette.border}`,
          boxShadow: `0 18px 44px rgba(0, 0, 0, 0.48), 0 0 40px ${palette.aura}, inset 0 2px 14px rgba(255, 255, 255, 0.24)`,
          transform: `scale(${orbScale})`,
        }}
      >
        {/* Subtle top satin glass highlight */}
        <span
          className="absolute inset-x-4 top-2 h-1/3 rounded-full pointer-events-none"
          style={{
            background:
              'linear-gradient(180deg, rgba(255, 255, 255, 0.28) 0%, rgba(255, 255, 255, 0) 100%)',
          }}
        />

        <span className="relative z-10 flex items-center justify-center">
          {normalizedStatus === 'error' ? (
            <AlertCircle
              style={{ width: orbCoreSize * 0.28, height: orbCoreSize * 0.28, color: palette.iconColor }}
            />
          ) : normalizedStatus === 'speaking' ? (
            <Volume2
              style={{ width: orbCoreSize * 0.28, height: orbCoreSize * 0.28, color: palette.iconColor }}
            />
          ) : normalizedStatus === 'acting' ? (
            <Sparkles
              style={{ width: orbCoreSize * 0.26, height: orbCoreSize * 0.26, color: palette.iconColor }}
            />
          ) : normalizedStatus === 'listening' ? (
            <Mic
              style={{ width: orbCoreSize * 0.28, height: orbCoreSize * 0.28, color: palette.iconColor }}
            />
          ) : (
            <Mic
              className="opacity-95"
              style={{ width: orbCoreSize * 0.27, height: orbCoreSize * 0.27, color: palette.iconColor }}
            />
          )}
        </span>
      </button>
    </div>
  );
};
