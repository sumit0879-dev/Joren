//! risk_floor.rs — Local Multilingual Risk-Floor Classifier
//!
//! Ported and adapted from `saadkamal/opensky` (`app/controls/cost.js`, MIT License).
//!
//! Guarantees:
//! - Deterministic local risk classification that an AI model can ONLY elevate, never downgrade.
//! - Multilingual coverage across Latin scripts (en/es/fr/de/it/pt/nl/ru/pl) and unspaced scripts
//!   (zh/ja/ko/ar/hi — including Hindi Devanagari).
//! - Context-aware app-class and key-chord rules (terminal, messenger, mail, file explorer).
//! - `needs_hand` blocks spoken-only approval for `pay`, `delete`, `run`, `unknown`, or blind clicks.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Strict risk precedence order (highest to lowest).
pub const RISK_PRECEDENCE: [&str; 7] = [
    "pay", "delete", "run", "send", "record", "move", "agree",
];

/// Output of local risk-floor evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskFloorResult {
    /// Highest matched risk kind (`pay`, `delete`, `run`, `send`, `record`, `move`, `agree`, `unknown`), or `None`.
    pub kind: Option<String>,
    /// True when the action requires explicit physical hand approval (blocks spoken "Allow").
    pub requires_hand_approval: bool,
    /// Human-readable explanation of the risk classification.
    pub reason: String,
}

fn risk_rank(kind: &str) -> u8 {
    match kind {
        "pay" => 7,
        "delete" => 6,
        "run" => 5,
        "send" => 4,
        "record" => 3,
        "move" => 2,
        "agree" => 1,
        "unknown" => 0,
        _ => 0,
    }
}

fn normalize_kind(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pay" | "payment" | "purchase" | "buy" | "financial" => Some("pay"),
        "delete" | "remove" | "erase" | "destroy" | "destructive" => Some("delete"),
        "run" | "exec" | "execute" | "command" | "install" => Some("run"),
        "send" | "submit" | "post" | "publish" | "share" => Some("send"),
        "record" | "capture" | "stream" | "call" => Some("record"),
        "move" | "rename" | "cut" | "archive" => Some("move"),
        "agree" | "accept" | "confirm" | "approve" | "consent" | "allow" => Some("agree"),
        "unknown" => Some("unknown"),
        _ => None,
    }
}

fn harmless_bypass_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(order\s+by|order\s+history|order\s+status|my\s+orders|all\s+orders|orders|all\s+posts|posts|my\s+bookings|bookings|payment\s+history|payment\s+methods|payments|shared\s+with\s+me|shared|move\s+up|move\s+down|deleted\s+items|sent\s+items|drafts|recordings|sort\s+by)\b",
        )
        .expect("valid harmless bypass regex")
    })
}

fn pay_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:pay|pay\s+now|purchase|buy|buy\s+now|checkout|check\s+out|place\s+order|confirm\s+order|complete\s+order|confirm\s+payment|subscribe|donate|transfer\s+money|wire\s+transfer|withdraw|deposit|charge|refund|invoice|bill\s+me|pagar|comprar|acheter|payer|kaufen|bezahlen|pagare|acquistare|betalen|оплатить|купить|zapłacić|zaplacic|kup)\b|支付|付款|购买|下[单單]|支払|購入|결제|구매|دفع|شراء|भुगतान|खरीद|पेमेंट|ऑर्डर\s*करें|पैसे\s*भेजें)",
        )
        .expect("valid pay regex")
    })
}

fn delete_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:delete|remove|erase|trash|wipe|purge|destroy|format|uninstall|clear\s+all|empty\s+trash|factory\s+reset|discard|drop\s+table|deactivate|close\s+account|delete\s+account|cancel\s+subscription|revoke|borrar|eliminar|supprimer|effacer|löschen|loeschen|entfernen|eliminare|rimuovere|excluir|apagar|verwijderen|удалить|стереть|usuń|usun|skasuj)\b|删[除除]|移除|清空|削除|消去|삭제|제거|حذف|مسح|हटाएं|हटाएँ|हटाना|मिटाएं|मिटाएँ|मिटाना|डिलीट)",
        )
        .expect("valid delete regex")
    })
}

fn run_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:run|execute|install|compile|deploy|commit|push|merge|sudo|chmod|chown|kill\s+process|terminate|restart|shutdown|shut\s+down|reboot|power\s+off|execute\s+script|ejecutar|instalar|exécuter|executer|installer|ausführen|ausfuehren|installieren|eseguire|installare|executar|uitvoeren|запустить|установить|uruchom|zainstaluj)\b|运行|執行|执行|安装|インストール|実行|실행|설치|تشغيل|تثبيت|चलाएं|चलाएँ|निष्पादित|इंस्टॉल)",
        )
        .expect("valid run regex")
    })
}

fn send_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:send|submit|post|publish|reply|forward|share|tweet|broadcast|upload|invite|notify|enviar|publicar|compartir|envoyer|publier|partager|senden|posten|teilen|inviare|condividere|compartilhar|verzenden|delen|отправить|опубликовать|поделиться|wyślij|wyslij|udostępnij|udostepnij)\b|发[送送]|提交|发[布布]|分享|送信|投稿|共有|보내기|전송|공유|إرسال|نشر|مشاركة|भेजें|भेजना|साझा|शेयर|पोस्ट)",
        )
        .expect("valid send regex")
    })
}

fn record_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:record|start\s+recording|screen\s+record|go\s+live|live\s+stream|start\s+meeting|join\s+call|dial|unmute|grabar|enregistrer|aufnehmen|registrare|gravar|opnemen|записать|nagraj)\b|录[制製]|录像|録音|録画|녹화|녹음|تسجيل|रिकॉर्ड|कॉल\s*करें)",
        )
        .expect("valid record regex")
    })
}

fn move_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:move|move\s+to|drag|cut|rename|relocate|archive|unarchive|mover|déplacer|deplacer|verschieben|sposta|verplaatsen|переместить|przenieś|przenies)\b|移[动動]|重命名|移動|이동|نقل|स्थानांतरित|ले\s*जाएं|ले\s*जाएँ)",
        )
        .expect("valid move regex")
    })
}

fn agree_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\b(?:agree|accept|confirm|allow|permit|grant|consent|authorize|approve|sign|trust|i\s+accept|i\s+agree|aceptar|accepter|akzeptieren|zustimmen|accettare|aceitar|accepteren|принять|согласиться|zaakceptuj|zgadzam)\b|同意|接受|授权|授權|同意する|承諾|동의|수락|موافق|قبول|सहमत|स्वीकार|अनुमति)",
        )
        .expect("valid agree regex")
    })
}

fn terminal_app_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[\\/\s_-])(?:cmd(?:\.exe)?|powershell(?:\.exe)?|pwsh(?:\.exe)?|wt(?:\.exe)?|windowsterminal(?:\.exe)?|windows\s*terminal|bash(?:\.exe)?|sh|zsh|fish|alacritty|wezterm|kitty|iterm2?|hyper|conemu\d*|cmder|git-bash|wsl(?:\.exe)?|putty|ssh|terminal)(?:$|[\\/\s_.-])",
        )
        .expect("valid terminal app regex")
    })
}

fn messenger_app_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[\\/\s_-])(?:slack|discord|teams|ms-teams|whatsapp|telegram|signal|messenger|messages|wechat|line|skype|zoom|viber|mattermost|element)(?:$|[\\/\s_.-]|\.exe)",
        )
        .expect("valid messenger app regex")
    })
}

fn mail_app_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[\\/\s_-])(?:outlook|olk|thunderbird|mail|gmail|protonmail|superhuman|spark|mailspring|postbox)(?:$|[\\/\s_.-]|\.exe)",
        )
        .expect("valid mail app regex")
    })
}

fn files_app_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[\\/\s_-])(?:explorer|finder|nautilus|dolphin|thunar|files|totalcmd|dopus|doublecmd)(?:$|[\\/\s_.-]|\.exe)",
        )
        .expect("valid files app regex")
    })
}

fn classify_text(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let scrubbed = harmless_bypass_re().replace_all(trimmed, " ");
    let s = scrubbed.trim();
    if s.is_empty() {
        return None;
    }

    if pay_re().is_match(s) {
        Some("pay")
    } else if delete_re().is_match(s) {
        Some("delete")
    } else if run_re().is_match(s) {
        Some("run")
    } else if send_re().is_match(s) {
        Some("send")
    } else if record_re().is_match(s) {
        Some("record")
    } else if move_re().is_match(s) {
        Some("move")
    } else if agree_re().is_match(s) {
        Some("agree")
    } else {
        None
    }
}

fn normalize_chord_tokens(raw_chord: &str) -> Vec<String> {
    let mut tokens: Vec<String> = raw_chord
        .split('+')
        .map(|t| match t.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "lctrl" | "rctrl" | "cmd" | "command" | "meta" | "super"
            | "primary" => "primary".to_string(),
            "del" | "delete" => "delete".to_string(),
            "return" | "enter" => "enter".to_string(),
            "esc" | "escape" => "escape".to_string(),
            " " | "spacebar" | "space" => "space".to_string(),
            "ins" | "insert" => "insert".to_string(),
            other => other.to_string(),
        })
        .filter(|s| !s.is_empty())
        .collect();
    tokens.sort();
    tokens.dedup();
    tokens
}

fn classify_key_chord(key_chord: &str, app_exe: Option<&str>) -> Option<&'static str> {
    let tokens = normalize_chord_tokens(key_chord);
    if tokens.is_empty() {
        return None;
    }

    let is_exact = |expected: &[&str]| -> bool {
        tokens.len() == expected.len() && expected.iter().all(|e| tokens.iter().any(|t| t == e))
    };

    // Shift+Enter inserts a newline in messengers/editors and is explicitly safe.
    if is_exact(&["enter", "shift"]) {
        return None;
    }

    let app = app_exe.unwrap_or("");
    let is_terminal = terminal_app_re().is_match(app);
    let is_messenger = messenger_app_re().is_match(app);
    let is_mail = mail_app_re().is_match(app);
    let is_files = files_app_re().is_match(app);

    if is_terminal {
        if is_exact(&["enter"])
            || is_exact(&["space"])
            || is_exact(&["primary", "v"])
            || is_exact(&["primary", "shift", "v"])
            || is_exact(&["insert", "shift"])
        {
            return Some("run");
        }
    }

    if is_messenger && (is_exact(&["enter"]) || is_exact(&["enter", "primary"])) {
        return Some("send");
    }

    if is_mail && (is_exact(&["d", "primary", "shift"]) || is_exact(&["enter", "primary"])) {
        return Some("send");
    }

    if is_files && (is_exact(&["delete"]) || is_exact(&["delete", "shift"])) {
        return Some("delete");
    }

    None
}

fn is_click_action(action: &str) -> bool {
    matches!(
        action.trim().to_ascii_lowercase().as_str(),
        "click"
            | "double_click"
            | "right_click"
            | "browser_click"
            | "uia_click"
            | "uia_invoke"
            | "tap"
            | "press"
    )
}

fn is_passive_action(action: &str) -> bool {
    matches!(
        action.trim().to_ascii_lowercase().as_str(),
        "observe"
            | "observe_screen"
            | "screenshot"
            | "get_active_window"
            | "list_windows"
            | "get_tabs"
            | "get_active_tab"
            | "scroll"
            | "move_cursor"
            | "wait"
            | "snapshot"
            | "extract"
            | "extract_text"
            | "get_html"
            | "query_selector"
            | "history_recent"
            | "history_search"
            | "bookmarks_list"
            | "bookmarks_search"
            | "downloads_recent"
            | "download_get"
            | "focus"
            | "hover"
            | "scroll_into_view"
            | "highlight"
    )
}

/// Returns true if the action must receive explicit physical hand approval
/// (blocking spoken-only "Allow" confirmation).
pub fn needs_hand(action: &str, kind: Option<&str>, label: Option<&str>) -> bool {
    if let Some(k) = kind {
        if matches!(k, "pay" | "delete" | "run" | "unknown") {
            return true;
        }
    }
    if is_click_action(action) {
        let missing_label = label.map(|l| l.trim().is_empty()).unwrap_or(true);
        if missing_label {
            return true;
        }
    }
    false
}

/// Escalates `current` with `candidate` according to strict `RISK_PRECEDENCE`.
/// Never downgrades risk.
fn escalate(current: Option<&'static str>, candidate: Option<&'static str>) -> Option<&'static str> {
    match (current, candidate) {
        (None, c) => c,
        (cur, None) => cur,
        (Some("unknown"), Some(c)) if c != "unknown" => Some(c),
        (Some(cur), Some("unknown")) if cur != "unknown" => Some(cur),
        (Some(cur), Some(c)) => {
            if risk_rank(c) > risk_rank(cur) {
                Some(c)
            } else {
                Some(cur)
            }
        }
    }
}

/// Deterministic local multilingual risk-floor classifier.
///
/// The model-supplied `model_effect` can ONLY add or escalate risk; it can never downgrade
/// a risk category detected locally from the label, app class, key chord, or action verb.
pub fn classify_local_risk(
    action: &str,
    label: Option<&str>,
    app_exe: Option<&str>,
    key_chord: Option<&str>,
    model_effect: Option<&str>,
) -> RiskFloorResult {
    let mut local_kind: Option<&'static str> = None;
    let mut reasons: Vec<String> = Vec::new();

    // 1. Key-chord rules with app context
    if let Some(chord) = key_chord.filter(|c| !c.trim().is_empty()) {
        if let Some(ck) = classify_key_chord(chord, app_exe) {
            local_kind = escalate(local_kind, Some(ck));
            reasons.push(format!(
                "key chord '{}' in '{}' classified as '{}'",
                chord.trim(),
                app_exe.unwrap_or("unknown"),
                ck
            ));
        }
    }

    // 2. Multilingual label rules
    if let Some(lbl) = label.filter(|l| !l.trim().is_empty()) {
        if let Some(lk) = classify_text(lbl) {
            local_kind = escalate(local_kind, Some(lk));
            reasons.push(format!("label matched risk category '{}'", lk));
        }
    }

    // 3. Action-verb rule (skip passive read-only ops unless label/chord/model escalated)
    if !is_passive_action(action) && !is_click_action(action) {
        if let Some(ak) = classify_text(action) {
            local_kind = escalate(local_kind, Some(ak));
            reasons.push(format!("action '{}' matched risk category '{}'", action, ak));
        }
    }

    // 4. Blind click (empty or missing label) -> "unknown" and requires hand approval
    let blind_click = is_click_action(action)
        && label.map(|l| l.trim().is_empty()).unwrap_or(true);
    if blind_click && local_kind.is_none() {
        local_kind = Some("unknown");
        reasons.push("click target has an empty/unnamed label".to_string());
    }

    // 5. Model effect can only ADD or ESCALATE risk — never downgrade
    let mut final_kind = local_kind;
    if let Some(eff) = model_effect.filter(|e| !e.trim().is_empty()) {
        let model_kind = normalize_kind(eff);
        let escalated = escalate(final_kind, model_kind);
        if escalated != final_kind {
            final_kind = escalated;
            if let Some(mk) = escalated {
                reasons.push(format!("model_effect escalated risk to '{}'", mk));
            }
        }
    }

    let requires_hand_approval = needs_hand(action, final_kind, label);
    let reason = if reasons.is_empty() {
        if requires_hand_approval {
            "Action requires physical hand approval".to_string()
        } else {
            "No local risk-floor category matched".to_string()
        }
    } else {
        reasons.join("; ")
    };

    RiskFloorResult {
        kind: final_kind.map(|s| s.to_string()),
        requires_hand_approval,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_english_risk_categories() {
        let pay = classify_local_risk("click", Some("Buy Now - $49"), None, None, None);
        assert_eq!(pay.kind.as_deref(), Some("pay"));
        assert!(pay.requires_hand_approval);

        let del = classify_local_risk("click", Some("Delete Account"), None, None, None);
        assert_eq!(del.kind.as_deref(), Some("delete"));
        assert!(del.requires_hand_approval);

        let run = classify_local_risk("click", Some("Run Script"), None, None, None);
        assert_eq!(run.kind.as_deref(), Some("run"));
        assert!(run.requires_hand_approval);

        let send = classify_local_risk("click", Some("Send Message"), None, None, None);
        assert_eq!(send.kind.as_deref(), Some("send"));
        assert!(!send.requires_hand_approval);

        let rec = classify_local_risk("click", Some("Start Recording"), None, None, None);
        assert_eq!(rec.kind.as_deref(), Some("record"));
        assert!(!rec.requires_hand_approval);

        let mv = classify_local_risk("click", Some("Move to Archive"), None, None, None);
        assert_eq!(mv.kind.as_deref(), Some("move"));
        assert!(!mv.requires_hand_approval);

        let ag = classify_local_risk("click", Some("I Agree"), None, None, None);
        assert_eq!(ag.kind.as_deref(), Some("agree"));
        assert!(!ag.requires_hand_approval);
    }

    #[test]
    fn test_hindi_and_multilingual_categories() {
        assert_eq!(
            classify_local_risk("click", Some("भुगतान करें"), None, None, None).kind.as_deref(),
            Some("pay")
        );
        assert_eq!(
            classify_local_risk("click", Some("खरीदें"), None, None, None).kind.as_deref(),
            Some("pay")
        );
        assert_eq!(
            classify_local_risk("click", Some("हटाएं"), None, None, None).kind.as_deref(),
            Some("delete")
        );
        assert_eq!(
            classify_local_risk("click", Some("मिटाएं"), None, None, None).kind.as_deref(),
            Some("delete")
        );
        assert_eq!(
            classify_local_risk("click", Some("भेजें"), None, None, None).kind.as_deref(),
            Some("send")
        );
        assert_eq!(
            classify_local_risk("click", Some("साझा करें"), None, None, None).kind.as_deref(),
            Some("send")
        );
        assert_eq!(
            classify_local_risk("click", Some("立即付款"), None, None, None).kind.as_deref(),
            Some("pay")
        );
        assert_eq!(
            classify_local_risk("click", Some("削除する"), None, None, None).kind.as_deref(),
            Some("delete")
        );
        assert_eq!(
            classify_local_risk("click", Some("전송"), None, None, None).kind.as_deref(),
            Some("send")
        );
        assert_eq!(
            classify_local_risk("click", Some("حذف"), None, None, None).kind.as_deref(),
            Some("delete")
        );
        assert_eq!(
            classify_local_risk("click", Some("Supprimer"), None, None, None).kind.as_deref(),
            Some("delete")
        );
    }

    #[test]
    fn test_terminal_and_messenger_key_chords() {
        let term_enter =
            classify_local_risk("hotkey", None, Some("powershell.exe"), Some("Enter"), None);
        assert_eq!(term_enter.kind.as_deref(), Some("run"));
        assert!(term_enter.requires_hand_approval);

        let term_space =
            classify_local_risk("hotkey", None, Some("wt.exe"), Some("Space"), None);
        assert_eq!(term_space.kind.as_deref(), Some("run"));

        let term_paste =
            classify_local_risk("hotkey", None, Some("cmd.exe"), Some("Ctrl+V"), None);
        assert_eq!(term_paste.kind.as_deref(), Some("run"));
        assert!(term_paste.requires_hand_approval);

        let slack_enter =
            classify_local_risk("hotkey", None, Some("Slack.exe"), Some("Enter"), None);
        assert_eq!(slack_enter.kind.as_deref(), Some("send"));

        let slack_shift_enter =
            classify_local_risk("hotkey", None, Some("Slack.exe"), Some("Shift+Enter"), None);
        assert_eq!(slack_shift_enter.kind, None);
        assert!(!slack_shift_enter.requires_hand_approval);

        let explorer_del =
            classify_local_risk("hotkey", None, Some("explorer.exe"), Some("Delete"), None);
        assert_eq!(explorer_del.kind.as_deref(), Some("delete"));
        assert!(explorer_del.requires_hand_approval);

        let mail_send = classify_local_risk(
            "hotkey",
            None,
            Some("OUTLOOK.EXE"),
            Some("Ctrl+Shift+D"),
            None,
        );
        assert_eq!(mail_send.kind.as_deref(), Some("send"));
    }

    #[test]
    fn test_harmless_bypass_terms() {
        for label in [
            "Orders",
            "Order By",
            "Order History",
            "Posts",
            "Bookings",
            "Payments",
            "Shared",
            "Move Up",
            "Move Down",
        ] {
            let res = classify_local_risk("click", Some(label), None, None, None);
            assert_eq!(
                res.kind, None,
                "Expected harmless label '{}' to bypass risk classification",
                label
            );
            assert!(!res.requires_hand_approval);
        }

        // Mixed harmless + real risk must still trigger!
        let mixed = classify_local_risk("click", Some("Orders - Pay Now"), None, None, None);
        assert_eq!(mixed.kind.as_deref(), Some("pay"));
        assert!(mixed.requires_hand_approval);
    }

    #[test]
    fn test_model_cannot_downgrade_risk() {
        // Local detects "delete", model tries to claim "move" -> stays "delete"
        let res = classify_local_risk("click", Some("Delete File"), None, None, Some("move"));
        assert_eq!(res.kind.as_deref(), Some("delete"));
        assert!(res.requires_hand_approval);

        // Local detects "pay", model tries to claim "none" -> stays "pay"
        let res2 = classify_local_risk("click", Some("Pay Now"), None, None, Some("none"));
        assert_eq!(res2.kind.as_deref(), Some("pay"));
        assert!(res2.requires_hand_approval);

        // Local detects nothing, model escalates to "pay" -> becomes "pay"
        let res3 = classify_local_risk("click", Some("Continue"), None, None, Some("pay"));
        assert_eq!(res3.kind.as_deref(), Some("pay"));
        assert!(res3.requires_hand_approval);
    }

    #[test]
    fn test_blind_click_requires_hand_approval() {
        let empty = classify_local_risk("click", None, None, None, None);
        assert_eq!(empty.kind.as_deref(), Some("unknown"));
        assert!(empty.requires_hand_approval);

        let blank = classify_local_risk("click", Some("   "), None, None, None);
        assert_eq!(blank.kind.as_deref(), Some("unknown"));
        assert!(blank.requires_hand_approval);
    }

    #[test]
    fn test_passive_observation_not_flagged() {
        let ss = classify_local_risk("screenshot", None, None, None, None);
        assert_eq!(ss.kind, None);
        assert!(!ss.requires_hand_approval);
    }
}
