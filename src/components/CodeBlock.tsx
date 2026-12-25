import React, { useState, useRef, useEffect } from 'react';
import { Check, Copy, Terminal } from 'lucide-react';

interface CodeBlockProps {
  language?: string;
  value: string;
}

export const CodeBlock: React.FC<CodeBlockProps> = ({ language = 'text', value }) => {
  const [copied, setCopied] = useState(false);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current) {
        clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
      copyTimerRef.current = setTimeout(() => {
        copyTimerRef.current = null;
        setCopied(false);
      }, 2000);
    } catch (e) {
      console.error('Failed to copy code:', e);
    }
  };

  return (
    <div className="relative my-3 rounded-xl overflow-hidden border border-white/[0.08] bg-[#0D0E11] shadow-[0_8px_24px_rgba(0,0,0,0.3)] group">
      {/* Header bar */}
      <div className="flex items-center justify-between px-3.5 py-2 bg-[#14161B] border-b border-white/[0.07] text-xs">
        <div className="flex items-center gap-2">
          <Terminal className="w-3.5 h-3.5 text-[#6E7BFF]" />
          <span className="font-mono text-[11px] font-medium text-[#9CA3AF] bg-[#1C1F26] px-2 py-0.5 rounded-md border border-white/[0.07]">
            {language}
          </span>
        </div>
        <button
          onClick={handleCopy}
          aria-label="Copy code block"
          className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[#1C1F26] hover:bg-[#6E7BFF]/15 text-[#9CA3AF] hover:text-[#F3F4F6] transition text-[11px] font-medium border border-white/[0.07] hover:border-[#6E7BFF]/35"
          title="Copy code"
        >
          {copied ? (
            <>
              <Check className="w-3.5 h-3.5 text-[#34D399]" />
              <span className="text-[#34D399] font-medium">Copied</span>
            </>
          ) : (
            <>
              <Copy className="w-3.5 h-3.5" />
              <span>Copy</span>
            </>
          )}
        </button>
      </div>

      {/* Code content */}
      <div className="p-4 overflow-x-auto custom-scrollbar font-mono text-xs sm:text-[13px] leading-relaxed text-[#E5E7EB] selection:bg-[#6E7BFF]/30 selection:text-white">
        <pre className="m-0 whitespace-pre">
          <code>{value}</code>
        </pre>
      </div>
    </div>
  );
};
