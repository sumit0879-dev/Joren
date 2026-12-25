import React, { useState, useEffect, useCallback, useRef } from 'react';
import {
  ShieldAlert,
  CheckCircle,
  XCircle,
  Clock,
  ChevronRight,
  Terminal,
  CreditCard,
  Trash2,
  Send,
  FileCheck2,
  PlayCircle,
} from 'lucide-react';
import {
  listPendingApprovals,
  resolveApproval,
  type ApprovalRequest,
  type RiskLevel,
} from '../services/policyService';
import { eventRouter } from '../events';
import { useApp } from '../context/AppContext';

type RiskCategory = 'pay' | 'delete' | 'run' | 'send' | 'agree';

const RISK_CATEGORY_META: Record<
  RiskCategory,
  { label: string; icon: React.ComponentType<{ className?: string }>; style: string }
> = {
  pay: {
    label: 'Payment',
    icon: CreditCard,
    style: 'bg-[#F25F5C]/12 text-[#F25F5C] border-[#F25F5C]/30',
  },
  delete: {
    label: 'Delete',
    icon: Trash2,
    style: 'bg-[#F25F5C]/12 text-[#F25F5C] border-[#F25F5C]/30',
  },
  run: {
    label: 'Run command',
    icon: PlayCircle,
    style: 'bg-[#F5A524]/12 text-[#F5A524] border-[#F5A524]/30',
  },
  send: {
    label: 'Send externally',
    icon: Send,
    style: 'bg-[#F5A524]/12 text-[#F5A524] border-[#F5A524]/30',
  },
  agree: {
    label: 'Agree / accept',
    icon: FileCheck2,
    style: 'bg-[#F5A524]/12 text-[#F5A524] border-[#F5A524]/30',
  },
};

function detectRiskCategories(reason?: string, domain?: string, operation?: string): RiskCategory[] {
  const haystack = `${reason || ''} ${domain || ''} ${operation || ''}`.toLowerCase();
  const categories: RiskCategory[] = [];
  if (/\b(pay|payment|purchase|charge|checkout|billing|buy|transfer|invoice|refund)\b/.test(haystack)) {
    categories.push('pay');
  }
  if (/\b(delete|remove|drop|wipe|erase|truncate|uninstall|destroy|format|rm\b)\b/.test(haystack)) {
    categories.push('delete');
  }
  if (/\b(run|exec|execute|shell|command|terminal|script|process|spawn|powershell|bash|cmd)\b/.test(haystack)) {
    categories.push('run');
  }
  if (/\b(send|email|mail|post|publish|submit|message|whatsapp|tweet|share|upload)\b/.test(haystack)) {
    categories.push('send');
  }
  if (/\b(agree|accept|consent|terms|policy|sign|authorize|confirm)\b/.test(haystack)) {
    categories.push('agree');
  }
  return categories;
}

export const ApprovalModal: React.FC = () => {
  const { showToast } = useApp();
  const [pendingApprovals, setPendingApprovals] = useState<ApprovalRequest[]>([]);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [resolving, setResolving] = useState(false);
  const [timeLeftSec, setTimeLeftSec] = useState<number | null>(null);
  const expiredFetchedIdRef = useRef<string | null>(null);

  const fetchApprovals = useCallback(async () => {
    try {
      const approvals = await listPendingApprovals();
      setPendingApprovals(approvals);
      setCurrentIndex((prev) => (approvals.length === 0 || prev >= approvals.length ? 0 : prev));
    } catch (err) {
      console.error('Failed to list pending approvals:', err);
    }
  }, []);

  useEffect(() => {
    fetchApprovals();

    const unsub = eventRouter.onCategory('security_policy', (event) => {
      if (event.payload.category === 'security_policy') {
        const data = event.payload.data;
        if (data.security_event === 'approval_requested' || data.security_event === 'approval_resolved') {
          fetchApprovals();
        }
      }
    });

    const interval = setInterval(fetchApprovals, 3000);

    return () => {
      unsub();
      clearInterval(interval);
    };
  }, [fetchApprovals]);

  const activeApproval = pendingApprovals[currentIndex] || null;

  useEffect(() => {
    if (!activeApproval || !activeApproval.expires_at_ms) {
      setTimeLeftSec(null);
      return;
    }

    const updateTimer = () => {
      const remainingMs = activeApproval.expires_at_ms - Date.now();
      const sec = Math.max(0, Math.floor(remainingMs / 1000));
      setTimeLeftSec(sec);
      if (sec === 0 && expiredFetchedIdRef.current !== activeApproval.approval_id) {
        expiredFetchedIdRef.current = activeApproval.approval_id;
        fetchApprovals();
      }
    };

    updateTimer();
    const timer = setInterval(updateTimer, 1000);
    return () => clearInterval(timer);
  }, [activeApproval?.approval_id, activeApproval?.expires_at_ms, fetchApprovals]);

  const handleResolve = async (decisionType: 'approve' | 'deny') => {
    if (!activeApproval || resolving) return;
    setResolving(true);
    try {
      await resolveApproval(activeApproval.approval_id, { type: decisionType });
      showToast(
        decisionType === 'approve'
          ? `Action approved: ${activeApproval.action_request.domain}.${activeApproval.action_request.operation}`
          : `Action denied: ${activeApproval.action_request.domain}.${activeApproval.action_request.operation}`,
        decisionType === 'approve' ? 'success' : 'info'
      );
      await fetchApprovals();
    } catch (err: any) {
      showToast(`Failed to resolve approval: ${err?.message || String(err)}`, 'error');
    } finally {
      setResolving(false);
    }
  };

  if (!activeApproval) {
    return null;
  }

  const getRiskBadge = (level: RiskLevel) => {
    switch (level) {
      case 'CRITICAL':
        return (
          <span className="px-2.5 py-0.5 rounded-full text-[11px] font-medium bg-[#F25F5C]/15 text-[#F25F5C] border border-[#F25F5C]/30">
            Critical risk
          </span>
        );
      case 'HIGH':
        return (
          <span className="px-2.5 py-0.5 rounded-full text-[11px] font-medium bg-[#F25F5C]/12 text-[#F25F5C] border border-[#F25F5C]/25">
            High risk
          </span>
        );
      case 'MEDIUM':
        return (
          <span className="px-2.5 py-0.5 rounded-full text-[11px] font-medium bg-[#F5A524]/15 text-[#F5A524] border border-[#F5A524]/30">
            Medium risk
          </span>
        );
      case 'LOW':
      case 'SAFE':
      default:
        return (
          <span className="px-2.5 py-0.5 rounded-full text-[11px] font-medium bg-[#6E7BFF]/15 text-[#6E7BFF] border border-[#6E7BFF]/30">
            Low risk
          </span>
        );
    }
  };

  const isSevere = activeApproval.risk_level === 'CRITICAL' || activeApproval.risk_level === 'HIGH';
  const riskCategories = detectRiskCategories(
    activeApproval.reason,
    activeApproval.action_request.domain,
    activeApproval.action_request.operation
  );
  const formattedArgs = JSON.stringify(activeApproval.action_request.arguments, null, 2);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-[#0D0E11]/80 backdrop-blur-md animate-fade-in">
      <div className="relative w-full max-w-lg bg-[#14161B] border border-white/[0.1] rounded-2xl shadow-[0_24px_64px_rgba(0,0,0,0.65)] p-6 flex flex-col gap-5 text-[#F3F4F6] font-sans">
        {/* Header */}
        <div className="flex items-start justify-between gap-4 border-b border-white/[0.07] pb-4">
          <div className="flex items-start gap-3">
            <div
              className={`w-10 h-10 rounded-xl border flex items-center justify-center shrink-0 ${
                isSevere
                  ? 'bg-[#F25F5C]/12 border-[#F25F5C]/30 text-[#F25F5C]'
                  : 'bg-[#F5A524]/12 border-[#F5A524]/30 text-[#F5A524]'
              }`}
            >
              <ShieldAlert className="w-5 h-5" />
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-sm font-semibold text-[#F3F4F6]">
                  Approval required
                </h3>
                {getRiskBadge(activeApproval.risk_level)}
              </div>
              <p className="text-xs text-[#9CA3AF] mt-1 leading-relaxed">
                Joren paused this action until you review and decide.
              </p>
            </div>
          </div>

          {pendingApprovals.length > 1 && (
            <div className="flex items-center gap-1 text-xs text-[#9CA3AF] bg-[#1C1F26] border border-white/[0.07] px-2 py-1 rounded-lg shrink-0">
              <span>{currentIndex + 1} / {pendingApprovals.length}</span>
              <button
                onClick={() => setCurrentIndex((prev) => (prev + 1) % pendingApprovals.length)}
                className="hover:text-[#F3F4F6] transition"
                title="Next approval request"
              >
                <ChevronRight className="w-3.5 h-3.5" />
              </button>
            </div>
          )}
        </div>

        {/* Details */}
        <div className="flex flex-col gap-3 text-xs">
          <div className="flex items-center justify-between gap-3 bg-[#0D0E11] px-3.5 py-2.5 rounded-xl border border-white/[0.07]">
            <div className="flex items-center gap-2 min-w-0">
              <Terminal className="w-3.5 h-3.5 text-[#6E7BFF] shrink-0" />
              <span className="text-[#9CA3AF] shrink-0">Action</span>
              <span className="font-mono font-medium text-[#F3F4F6] truncate">
                {activeApproval.action_request.domain}.{activeApproval.action_request.operation}
              </span>
            </div>
            {timeLeftSec !== null && (
              <div className="flex items-center gap-1 text-[11px] text-[#9CA3AF] shrink-0">
                <Clock className="w-3.5 h-3.5 text-[#F5A524]" />
                <span>{timeLeftSec}s left</span>
              </div>
            )}
          </div>

          {/* Risk Category & Reason */}
          <div className="bg-[#1C1F26] p-3.5 rounded-xl border border-white/[0.07] flex flex-col gap-2.5">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <span className="text-[#9CA3AF] font-medium">Reason</span>
              {riskCategories.length > 0 && (
                <div className="flex flex-wrap items-center gap-1.5">
                  {riskCategories.map((cat) => {
                    const meta = RISK_CATEGORY_META[cat];
                    const Icon = meta.icon;
                    return (
                      <span
                        key={cat}
                        className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-medium border ${meta.style}`}
                      >
                        <Icon className="w-3 h-3" />
                        <span>{meta.label}</span>
                      </span>
                    );
                  })}
                </div>
              )}
            </div>
            <p className="text-[#F3F4F6] leading-relaxed text-xs">
              {activeApproval.reason || 'This action requires confirmation before running.'}
            </p>
          </div>

          {formattedArgs && formattedArgs !== '{}' && (
            <div className="flex flex-col gap-1.5">
              <span className="text-[11px] text-[#9CA3AF] font-medium">Arguments</span>
              <pre className="max-h-40 overflow-y-auto custom-scrollbar p-3 rounded-xl bg-[#0D0E11] border border-white/[0.07] text-xs font-mono text-[#D1D5DB] whitespace-pre-wrap break-all">
                {formattedArgs}
              </pre>
            </div>
          )}
        </div>

        {/* Actions */}
        <div className="flex items-center justify-end gap-2.5 pt-3 border-t border-white/[0.07]">
          <button
            onClick={() => handleResolve('deny')}
            disabled={resolving}
            className="flex items-center gap-2 px-4 py-2 rounded-xl bg-[#1C1F26] hover:bg-[#F25F5C]/15 text-[#F3F4F6] hover:text-[#F25F5C] border border-white/[0.08] hover:border-[#F25F5C]/30 text-xs font-medium transition disabled:opacity-50"
          >
            <XCircle className="w-4 h-4" />
            <span>Deny</span>
          </button>
          <button
            onClick={() => handleResolve('approve')}
            disabled={resolving}
            className="flex items-center gap-2 px-5 py-2 rounded-xl bg-[#6E7BFF] hover:bg-[#818CFF] text-white text-xs font-medium transition disabled:opacity-50"
          >
            <CheckCircle className="w-4 h-4" />
            <span>Approve</span>
          </button>
        </div>
      </div>
    </div>
  );
};
