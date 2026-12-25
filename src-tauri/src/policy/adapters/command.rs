use crate::policy::context::{PolicyContext, SecurityMode};
use crate::policy::types::{
    ActionRequest, ActionTarget, PolicyConstraints, PolicyOutcome, RiskLevel,
};
use crate::security::CommandPolicy;
use std::path::{Component, Path, PathBuf};

fn normalize_program_name(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'').to_lowercase();
    let basename = trimmed
        .rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or(&trimmed);
    basename.strip_suffix(".exe").unwrap_or(basename).to_string()
}

fn normalize_or_canonicalize_path(path: &Path) -> PathBuf {
    if let Ok(canon) = path.canonicalize() {
        return canon;
    }
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn path_starts_with(candidate: &Path, root: &Path) -> bool {
    let c = normalize_or_canonicalize_path(candidate);
    let r = normalize_or_canonicalize_path(root);
    if cfg!(windows) {
        let cs = c.to_string_lossy().to_lowercase();
        let rs = r.to_string_lossy().to_lowercase();
        let rs_trimmed = rs.trim_end_matches('\\');
        cs == rs_trimmed || cs.starts_with(&format!("{}\\", rs_trimmed))
    } else {
        c.starts_with(r)
    }
}

fn looks_like_path_arg(arg: &str) -> bool {
    if arg.is_empty() {
        return false;
    }
    if arg.contains('\\') || arg.contains("..") {
        return true;
    }
    // Windows drive path (e.g. C:/foo or C:\foo)
    let bytes = arg.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    if arg.starts_with('/') {
        let second = arg.chars().nth(1);
        if matches!(second, Some('/')) || arg.matches('/').count() >= 2 {
            return true;
        }
        return ["/etc", "/bin", "/usr", "/tmp", "/var", "/home", "/root", "/opt", "/sys", "/proc"]
            .iter()
            .any(|p| arg == *p || arg.starts_with(&format!("{}/", p)));
    }
    Path::new(arg).exists()
}

/// Evaluates command-line and filesystem execution requests.
pub struct CommandAdapter;

impl CommandAdapter {
    pub fn evaluate(
        req: &ActionRequest,
        ctx: &PolicyContext,
        constraints: &PolicyConstraints,
    ) -> (RiskLevel, PolicyOutcome, String) {
        // 1. Check if execution is globally disabled
        if !constraints.allow_command_execution {
            return (
                RiskLevel::High,
                PolicyOutcome::Blocked,
                "Command execution is globally disabled in policy configuration.".to_string(),
            );
        }

        // 2. Extract program, arguments, and optional working_dir from target or arguments JSON
        let (program, args, target_work_dir) = match &req.target {
            ActionTarget::Command {
                program,
                args,
                working_dir,
            } => (program.clone(), args.clone(), working_dir.clone()),
            _ => {
                // Fallback: inspect arguments JSON
                if let Some(cmd_val) = req.arguments.get("command").and_then(|v| v.as_str()) {
                    match CommandPolicy::parse_and_validate(cmd_val) {
                        Ok((prog, parsed_args)) => (prog, parsed_args, None),
                        Err(err) => {
                            return (
                                RiskLevel::Critical,
                                PolicyOutcome::Blocked,
                                format!("Command parsing violation: {}", err),
                            );
                        }
                    }
                } else if let Some(prog_val) = req.arguments.get("program").and_then(|v| v.as_str())
                {
                    let parsed_args = req
                        .arguments
                        .get("args")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    (prog_val.to_string(), parsed_args, None)
                } else {
                    return (
                        RiskLevel::Low,
                        PolicyOutcome::Blocked,
                        "Missing command or program specification.".to_string(),
                    );
                }
            }
        };

        // 3. Normalize executable basename (strip dir path, lowercase, strip .exe)
        let lower_prog = normalize_program_name(&program);

        // Enforce explicit blocked_programs / allowed_programs constraints
        if constraints
            .blocked_programs
            .iter()
            .any(|bp| normalize_program_name(bp) == lower_prog)
        {
            return (
                RiskLevel::Critical,
                PolicyOutcome::Blocked,
                format!("Program '{}' is explicitly blocked by policy constraints.", lower_prog),
            );
        }

        if !constraints.allowed_programs.is_empty()
            && !constraints
                .allowed_programs
                .iter()
                .any(|ap| normalize_program_name(ap) == lower_prog)
        {
            return (
                RiskLevel::High,
                PolicyOutcome::Blocked,
                format!(
                    "Program '{}' is not in the allowed_programs policy list.",
                    lower_prog
                ),
            );
        }

        // Prohibit direct invocation of shell interpreters and script hosts
        let is_shell = matches!(
            lower_prog.as_str(),
            "cmd"
                | "powershell"
                | "pwsh"
                | "bash"
                | "sh"
                | "zsh"
                | "fish"
                | "dash"
                | "ksh"
                | "csh"
                | "tcsh"
                | "python"
                | "python3"
                | "node"
                | "deno"
                | "bun"
                | "ruby"
                | "perl"
                | "php"
                | "wscript"
                | "cscript"
                | "mshta"
                | "rundll32"
                | "regsvr32"
                | "certutil"
                | "bitsadmin"
        );
        if is_shell {
            return (
                RiskLevel::Critical,
                PolicyOutcome::Blocked,
                "Security Policy Violation: Direct invocation of shell interpreters or script hosts is strictly prohibited."
                    .to_string(),
            );
        }

        // 4. Shell operator and metacharacter checks in arguments
        let dangerous_operators = ["&", "|", ";", ">", "<", "`", "$(", "%"];
        for arg in &args {
            for op in dangerous_operators {
                if arg.contains(op) {
                    return (
                        RiskLevel::Critical,
                        PolicyOutcome::Blocked,
                        format!(
                            "Security Policy Violation: Shell operator '{}' detected in arguments. Multi-command chaining is prohibited.",
                            op
                        ),
                    );
                }
            }
        }

        // 5. Destructive commands detection
        let is_destructive = matches!(
            lower_prog.as_str(),
            "rm" | "del"
                | "erase"
                | "rmdir"
                | "rd"
                | "format"
                | "fdisk"
                | "diskpart"
                | "kill"
                | "pkill"
                | "killall"
                | "taskkill"
                | "tskill"
                | "shutdown"
                | "reboot"
                | "restart-computer"
                | "stop-computer"
                | "sudo"
                | "su"
                | "runas"
                | "icacls"
                | "takeown"
                | "reg"
                | "sc"
                | "bcdedit"
                | "vssadmin"
                | "wmic"
        );

        if is_destructive {
            if constraints.read_only {
                return (
                    RiskLevel::High,
                    PolicyOutcome::Blocked,
                    format!(
                        "Destructive command '{}' is blocked in read-only policy mode.",
                        lower_prog
                    ),
                );
            }
            return (
                RiskLevel::High,
                PolicyOutcome::ConfirmationRequired,
                format!(
                    "Potentially destructive system command '{}' requires explicit operator confirmation.",
                    lower_prog
                ),
            );
        }

        // 6. Path containment checks (working_dir from target or arguments + path arguments)
        let resolved_work_dir = target_work_dir.or_else(|| {
            req.arguments
                .get("working_dir")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
        });

        if let Some(ref work_dir) = resolved_work_dir {
            if constraints
                .blocked_paths
                .iter()
                .any(|bp| path_starts_with(work_dir, bp))
            {
                return (
                    RiskLevel::Critical,
                    PolicyOutcome::Blocked,
                    format!(
                        "Working directory '{}' is within a blocked policy path.",
                        work_dir.display()
                    ),
                );
            }

            if !constraints.allowed_paths.is_empty()
                && !constraints
                    .allowed_paths
                    .iter()
                    .any(|ap| path_starts_with(work_dir, ap))
            {
                return (
                    RiskLevel::High,
                    PolicyOutcome::Blocked,
                    format!(
                        "Working directory '{}' is outside allowed_paths policy constraints.",
                        work_dir.display()
                    ),
                );
            }

            if !ctx.workspace_roots.is_empty() {
                let inside_workspace = ctx
                    .workspace_roots
                    .iter()
                    .any(|root| path_starts_with(work_dir, root));
                if !inside_workspace {
                    return (
                        RiskLevel::High,
                        PolicyOutcome::ConfirmationRequired,
                        format!(
                            "Working directory '{}' is outside designated workspace boundaries.",
                            work_dir.display()
                        ),
                    );
                }
            }
        }

        if !constraints.blocked_paths.is_empty() || !constraints.allowed_paths.is_empty() {
            for arg in &args {
                if looks_like_path_arg(arg) {
                    let arg_path = Path::new(arg);
                    if constraints
                        .blocked_paths
                        .iter()
                        .any(|bp| path_starts_with(arg_path, bp))
                    {
                        return (
                            RiskLevel::Critical,
                            PolicyOutcome::Blocked,
                            format!("Argument path '{}' is blocked by policy constraints.", arg),
                        );
                    }
                    if !constraints.allowed_paths.is_empty()
                        && !constraints
                            .allowed_paths
                            .iter()
                            .any(|ap| path_starts_with(arg_path, ap))
                    {
                        return (
                            RiskLevel::High,
                            PolicyOutcome::Blocked,
                            format!(
                                "Argument path '{}' is outside allowed_paths policy constraints.",
                                arg
                            ),
                        );
                    }
                }
            }
        }

        // 7. Security Mode, Read-Only & Risk Evaluation
        match CommandPolicy::evaluate_risk(&lower_prog, &args) {
            Ok((risk_str, req_approval)) => {
                let risk = match risk_str {
                    "safe" => RiskLevel::Safe,
                    "low" => RiskLevel::Low,
                    "medium" => RiskLevel::Medium,
                    "high" => RiskLevel::High,
                    _ => RiskLevel::Medium,
                };

                if constraints.read_only && (req_approval || risk > RiskLevel::Low) {
                    return (
                        risk,
                        PolicyOutcome::Blocked,
                        format!(
                            "Command '{}' is blocked under read-only policy constraints.",
                            lower_prog
                        ),
                    );
                }

                if req_approval {
                    (
                        risk,
                        PolicyOutcome::ConfirmationRequired,
                        format!(
                            "Command '{}' requires operator confirmation by policy rule.",
                            lower_prog
                        ),
                    )
                } else {
                    match ctx.security_mode {
                        SecurityMode::Restricted | SecurityMode::Strict => (
                            risk,
                            PolicyOutcome::ConfirmationRequired,
                            "Strict/Restricted security mode requires confirmation for all external commands.".to_string(),
                        ),
                        SecurityMode::Standard => {
                            if risk <= RiskLevel::Low {
                                (
                                    risk,
                                    PolicyOutcome::Allow,
                                    format!("Low-risk diagnostic command '{}' allowed in standard mode.", lower_prog),
                                )
                            } else {
                                (
                                    risk,
                                    PolicyOutcome::ConfirmationRequired,
                                    format!("Elevated command '{}' requires confirmation.", lower_prog),
                                )
                            }
                        }
                        SecurityMode::Autonomous | SecurityMode::Developer => {
                            if risk <= RiskLevel::Medium {
                                (
                                    risk,
                                    PolicyOutcome::Allow,
                                    format!("Command '{}' allowed under operational profile.", lower_prog),
                                )
                            } else {
                                (
                                    risk,
                                    PolicyOutcome::ConfirmationRequired,
                                    format!("High-risk command '{}' requires confirmation.", lower_prog),
                                )
                            }
                        }
                    }
                }
            }
            Err(err) => {
                if constraints.read_only {
                    return (
                        RiskLevel::High,
                        PolicyOutcome::Blocked,
                        format!(
                            "Unclassified command '{}' is blocked in read-only policy mode: {}",
                            lower_prog, err
                        ),
                    );
                }
                // Command is outside catalog or has invalid arguments
                (
                    RiskLevel::High,
                    PolicyOutcome::ConfirmationRequired,
                    format!("Unclassified command or non-standard argument pattern: {}. Operator confirmation required.", err),
                )
            }
        }
    }
}
