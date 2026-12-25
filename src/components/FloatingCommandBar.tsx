import React, { useState, useRef, useEffect } from 'react';
import { useApp } from '../context/AppContext';
import { ArrowUp, Square, Mic, MicOff, ArrowDown } from 'lucide-react';

interface FloatingCommandBarProps {
  onSendMessage: (text: string) => void;
  onCancelTurn?: () => void;
  isLoading?: boolean;
  showScrollToBottom?: boolean;
  hasNewMessagesBelow?: boolean;
  onScrollToBottom?: () => void;
  prefillText?: string | null;
  onPrefillConsumed?: () => void;
  className?: string;
}

export const FloatingCommandBar: React.FC<FloatingCommandBarProps> = ({
  onSendMessage,
  onCancelTurn,
  isLoading = false,
  showScrollToBottom = false,
  hasNewMessagesBelow = false,
  onScrollToBottom,
  prefillText = null,
  onPrefillConsumed,
  className = '',
}) => {
  const { isRecording, toggleRecording, settings } = useApp();
  const [inputText, setInputText] = useState('');
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (prefillText !== null && prefillText !== undefined) {
      setInputText(prefillText);
      onPrefillConsumed?.();
      textareaRef.current?.focus();
    }
  }, [prefillText, onPrefillConsumed]);

  useEffect(() => {
    if (textareaRef.current) {
      textareaRef.current.style.height = 'auto';
      const scrollH = textareaRef.current.scrollHeight;
      textareaRef.current.style.height = `${Math.min(Math.max(scrollH, 36), 192)}px`;
    }
  }, [inputText]);

  const handleSend = () => {
    if (!inputText.trim() || isLoading) return;
    onSendMessage(inputText.trim());
    setInputText('');
    if (textareaRef.current) {
      textareaRef.current.style.height = 'auto';
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSend();
    }
  };

  return (
    <div
      className={`absolute bottom-4 left-3 right-3 sm:left-6 sm:right-6 max-w-2xl mx-auto z-30 pointer-events-none select-none ${className}`}
    >
      <div className="pointer-events-auto flex flex-col w-full">
        {showScrollToBottom && onScrollToBottom && (
          <div className="flex items-center justify-center mb-2">
            <button
              type="button"
              onClick={onScrollToBottom}
              className="px-3 py-1 rounded-full bg-[#1C1F26] border border-white/[0.12] text-[#F3F4F6] text-[12px] shadow-studio-md hover:bg-[#252933] transition flex items-center gap-1.5 cursor-pointer"
            >
              <ArrowDown className="w-3.5 h-3.5 text-[#8C96FF]" />
              <span>{hasNewMessagesBelow ? 'New messages' : 'Jump to bottom'}</span>
            </button>
          </div>
        )}

        {/* Matte Elevated Studio Composer */}
        <div className="rounded-2xl bg-[#14161B] border border-white/[0.09] p-2 shadow-studio-lg transition-colors focus-within:border-[#6E7BFF]/60">
          <div className="flex items-end gap-2">
            <button
              type="button"
              onClick={() =>
                toggleRecording((transcript) => {
                  const trimmed = transcript.trim();
                  if (trimmed) {
                    setInputText((prev) => (prev.trim() ? `${prev.trim()} ${trimmed}` : trimmed));
                  }
                })
              }
              aria-label={isRecording ? 'Stop recording' : 'Start voice input'}
              title={isRecording ? 'Stop recording' : 'Speak'}
              className={`w-9 h-9 rounded-xl flex items-center justify-center shrink-0 transition cursor-pointer mb-0.5 ${
                isRecording
                  ? 'bg-[#F25F5C] text-white'
                  : 'bg-[#1C1F26] text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#252933]'
              }`}
            >
              {isRecording ? <MicOff className="w-4 h-4" /> : <Mic className="w-4 h-4" />}
            </button>

            <textarea
              ref={textareaRef}
              rows={1}
              value={inputText}
              onChange={(e) => setInputText(e.target.value)}
              onKeyDown={handleKeyDown}
              placeholder="Ask Joren anything…"
              className="flex-1 bg-transparent text-[14px] text-[#F3F4F6] placeholder-[#6B7280] resize-none focus:outline-none py-1.5 px-1 max-h-48 overflow-y-auto custom-scrollbar leading-relaxed"
              style={{ minHeight: '36px', maxHeight: '192px' }}
            />

            {isLoading && onCancelTurn ? (
              <button
                type="button"
                onClick={onCancelTurn}
                aria-label="Stop generation"
                title="Stop generation"
                className="w-9 h-9 rounded-xl bg-[#F25F5C] hover:bg-[#e54f4c] text-white flex items-center justify-center shrink-0 transition cursor-pointer mb-0.5"
              >
                <Square className="w-3.5 h-3.5 fill-current" />
              </button>
            ) : (
              <button
                type="button"
                onClick={handleSend}
                disabled={!inputText.trim() || isLoading}
                aria-label="Send message"
                className="w-9 h-9 rounded-xl bg-[#6E7BFF] hover:bg-[#7D89FF] text-white flex items-center justify-center shrink-0 transition cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed mb-0.5"
              >
                <ArrowUp className="w-4 h-4" />
              </button>
            )}
          </div>

          <div className="flex items-center justify-between px-2 pt-1.5 mt-1 border-t border-white/[0.06] text-[11px] text-[#6B7280]">
            <span className="truncate font-mono">
              {settings.selectedModel || 'gemini-2.5-flash'}
            </span>
            <span className="shrink-0">Enter to send · Shift+Enter for newline</span>
          </div>
        </div>
      </div>
    </div>
  );
};
