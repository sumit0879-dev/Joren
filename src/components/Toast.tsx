import React from 'react';
import { useApp } from '../context/AppContext';
import { CheckCircle2, AlertCircle, AlertTriangle, Info, X } from 'lucide-react';

export const ToastContainer: React.FC = () => {
  const { toasts, removeToast } = useApp();

  if (toasts.length === 0) return null;

  return (
    <div className="fixed top-14 right-6 z-50 flex flex-col gap-2 max-w-sm w-full pointer-events-none">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className="pointer-events-auto flex items-start gap-3 p-3.5 rounded-xl bg-[#14161B]/95 backdrop-blur-xl shadow-[0_12px_32px_rgba(0,0,0,0.45)] border border-white/[0.08] text-sm animate-slide-in"
        >
          {toast.type === 'success' && <CheckCircle2 className="w-4 h-4 text-[#34D399] shrink-0 mt-0.5" />}
          {toast.type === 'error' && <AlertCircle className="w-4 h-4 text-[#F25F5C] shrink-0 mt-0.5" />}
          {toast.type === 'warning' && <AlertTriangle className="w-4 h-4 text-[#F5A524] shrink-0 mt-0.5" />}
          {toast.type === 'info' && <Info className="w-4 h-4 text-[#6E7BFF] shrink-0 mt-0.5" />}

          <div className="flex-1 text-[#F3F4F6] text-xs leading-relaxed break-words">
            {toast.message}
          </div>

          <button
            onClick={() => removeToast(toast.id)}
            aria-label="Dismiss notification"
            className="text-[#6B7280] hover:text-[#F3F4F6] hover:bg-white/[0.06] rounded-md transition p-1 -m-0.5"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      ))}
    </div>
  );
};
