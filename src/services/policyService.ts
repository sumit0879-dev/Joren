import { invoke, isTauri } from './tauri';

/**
 * Branded nominal type for cryptographic approval identifiers.
 * Prevents accidental mix-ups with turn or session identifiers (frontend-data-contracts).
 */
export type ApprovalId = string & { readonly __brand: unique symbol };

export function asApprovalId(id: string): ApprovalId {
  return id as ApprovalId;
}

export type RiskLevel = 'SAFE' | 'LOW' | 'MEDIUM' | 'HIGH' | 'CRITICAL';

export type PolicyOutcome = 'ALLOW' | 'CONFIRMATION_REQUIRED' | 'RESTRICTED' | 'BLOCKED';

export type ApprovalStatus = 'pending' | 'approved' | 'denied' | 'expired' | 'cancelled' | 'consumed';

export type SecurityMode = 'autonomous' | 'standard' | 'restricted' | 'strict' | 'developer';

export type ActionSource =
  | 'user_initiated'
  | 'ai_autonomous'
  | 'autonomous_agent'
  | 'background_task'
  | 'browser_agent'
  | 'test_runner';

export type ActionTarget =
  | { type: 'Command'; value: { program: string; args: string[]; working_dir?: string | null } }
  | { type: 'Path'; value: string }
  | { type: 'Url'; value: string }
  | { type: 'BrowserElement'; value: { selector?: string | null; element_id?: string | null; text?: string | null } }
  | { type: 'SystemTarget'; value: string }
  | { type: 'None' };

export interface ActionRequest {
  action_id?: string;
  domain: string;
  operation: string;
  target: ActionTarget;
  arguments: Record<string, unknown>;
}

export interface PolicyConstraints {
  allowed_paths?: string[];
  blocked_paths?: string[];
  allowed_programs?: string[];
  blocked_programs?: string[];
  allowed_domains?: string[];
  blocked_domains?: string[];
  max_execution_time_ms?: number | null;
  max_output_bytes?: number | null;
  read_only?: boolean;
  allow_command_execution: boolean;
  allow_network_access: boolean;
  allow_external_services: boolean;
}

export interface PolicyContext {
  session_id?: string;
  conversation_id?: string;
  turn_id?: string;
  task_id?: string;
  source: ActionSource;
  security_mode: SecurityMode;
  workspace_roots: string[];
  active_approval_id?: ApprovalId;
}

export interface PolicyDecision {
  outcome: PolicyOutcome;
  risk_level: RiskLevel;
  reason: string;
  policy_code?: string;
  rule_id?: string | null;
  requires_user_approval?: boolean;
  approval_id?: ApprovalId;
  constraints?: PolicyConstraints;
  policy_version?: number;
  evaluated_at_ms?: number;
}

export interface ApprovalRequest {
  approval_id: ApprovalId;
  action_request: ActionRequest;
  request_hash: string;
  risk_level: RiskLevel;
  reason: string;
  session_id?: string;
  turn_id?: string;
  task_id?: string;
  policy_version: number;
  created_at_ms: number;
  expires_at_ms: number;
  status: ApprovalStatus;
}

export interface AuditRecord {
  event_id: string;
  timestamp_ms: number;
  session_id?: string;
  turn_id?: string;
  task_id?: string;
  action_domain: string;
  action_operation: string;
  target: ActionTarget;
  sanitized_arguments: Record<string, unknown>;
  risk_level: RiskLevel;
  outcome: PolicyOutcome;
  reason: string;
  approval_id?: ApprovalId;
  policy_version: number;
}

export type OperatorDecision =
  | { type: 'approve'; notes?: string }
  | { type: 'deny'; notes?: string };

/**
 * Evaluates a proposed action through the central host-enforced Policy Engine.
 */
export async function evaluatePolicyAction(
  request: ActionRequest,
  context: PolicyContext
): Promise<PolicyDecision> {
  if (!isTauri()) {
    // Development browser mock: default safe allow unless sensitive
    const isDangerous =
      request.domain === 'system' &&
      (request.operation.includes('rm') || request.operation.includes('delete'));
    return {
      outcome: isDangerous ? 'CONFIRMATION_REQUIRED' : 'ALLOW',
      risk_level: isDangerous ? 'HIGH' : 'LOW',
      reason: isDangerous ? 'Mock confirmation required' : 'Mock allowed in dev browser',
      approval_id: isDangerous ? asApprovalId('mock-approval-1') : undefined,
    };
  }

  return await invoke<PolicyDecision>('policy_evaluate_action', {
    request,
    context,
  });
}

/**
 * Lists all active human confirmation requests waiting for operator approval.
 */
export async function listPendingApprovals(): Promise<ApprovalRequest[]> {
  if (!isTauri()) {
    return [];
  }
  return await invoke<ApprovalRequest[]>('policy_list_pending_approvals');
}

/**
 * Resolves a pending human confirmation request (Approve or Deny).
 */
export async function resolveApproval(
  approvalId: ApprovalId | string,
  decision: OperatorDecision
): Promise<ApprovalRequest> {
  if (!isTauri()) {
    throw new Error('Approval resolution requires active Tauri host runtime.');
  }

  // Map to Rust enum shape ('approve' | 'deny' | 'cancel')
  const rustDecision = decision.type;

  return await invoke<ApprovalRequest>('policy_resolve_approval', {
    approvalId,
    decision: rustDecision,
  });
}

/**
 * Retrieves privacy-sanitized security audit logs for operator review.
 */
export async function getSecurityAuditLog(limit?: number): Promise<AuditRecord[]> {
  if (!isTauri()) {
    return [];
  }
  return await invoke<AuditRecord[]>('policy_get_audit_log', {
    limit: limit ?? 100,
  });
}
