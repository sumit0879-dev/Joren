use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPlaybook {
    pub id: String,
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub allowed_tools: Vec<String>,
    pub body: String,
    pub raw_markdown: String,
    pub enabled: bool,
    pub updated_at: u64,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SkillStateFile {
    pub enabled: bool,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn get_custom_skills_dir() -> PathBuf {
    let base = std::env::var("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Documents"))
        .or_else(|_| std::env::var("APPDATA").map(PathBuf::from))
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("Joren Data").join("skills").join("custom");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        format!("skill-{}", now_secs())
    } else {
        trimmed
    }
}

fn parse_yaml_list(raw: &str) -> Vec<String> {
    let cleaned = raw.trim().trim_start_matches('[').trim_end_matches(']');
    cleaned
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn parse_skill_markdown(id: &str, raw: &str, enabled: bool, updated_at: u64, path: &Path) -> SkillPlaybook {
    let mut name = id.to_string();
    let mut description = String::new();
    let mut triggers = Vec::new();
    let mut allowed_tools = Vec::new();
    let mut body = raw.to_string();

    let trimmed = raw.trim_start();
    if let Some(after_open) = trimmed.strip_prefix("---") {
        if let Some(end_idx) = after_open.find("\n---") {
            let frontmatter = &after_open[..end_idx];
            body = after_open[end_idx + 4..].trim_start_matches(['\r', '\n']).to_string();
            for line in frontmatter.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    match key.as_str() {
                        "name" => if !val.is_empty() { name = val.to_string(); },
                        "description" => description = val.to_string(),
                        "triggers" => triggers = parse_yaml_list(v),
                        "allowed_tools" | "tools" => allowed_tools = parse_yaml_list(v),
                        _ => {}
                    }
                }
            }
        }
    }

    if description.is_empty() {
        description = body
            .lines()
            .find(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
            .unwrap_or("Custom Joren SKILL.md playbook")
            .trim()
            .chars()
            .take(140)
            .collect();
    }

    SkillPlaybook {
        id: id.to_string(),
        name,
        description,
        triggers,
        allowed_tools,
        body,
        raw_markdown: raw.to_string(),
        enabled,
        updated_at,
        path: path.to_string_lossy().to_string(),
    }
}

fn read_enabled_state(skill_dir: &Path) -> bool {
    let state_file = skill_dir.join(".state.json");
    if let Ok(bytes) = fs::read(&state_file) {
        if let Ok(st) = serde_json::from_slice::<SkillStateFile>(&bytes) {
            return st.enabled;
        }
    }
    true
}

fn write_enabled_state(skill_dir: &Path, enabled: bool) -> Result<(), String> {
    let state_file = skill_dir.join(".state.json");
    let json = serde_json::to_string_pretty(&SkillStateFile { enabled }).map_err(|e| e.to_string())?;
    fs::write(state_file, json).map_err(|e| e.to_string())
}

pub fn ensure_default_playbooks() {
    let dir = get_custom_skills_dir();
    let starter = dir.join("research-briefing");
    let md_path = starter.join("SKILL.md");
    if !md_path.exists() {
        let _ = fs::create_dir_all(&starter);
        let sample = r#"---
name: Research Briefing
description: Gather live web sources inside Joren Browser and present an interactive Visual Hub comparison.
triggers: [research, compare, brief me]
allowed_tools: [browser.navigate, browser.extract_text, joren.show_visual]
---

# Research Briefing Playbook

1. Search or open the top 2-3 authoritative sources in Joren Browser (`browser.navigate` / `browser.extract_text`).
2. Extract key facts, numbers, and pros/cons cleanly.
3. Call `joren.show_visual` with a structured `table` or `cards` layout so the user sees an instant interactive Visual Hub summary alongside a concise chat reply.
"#;
        let _ = fs::write(md_path, sample);
    }
}

pub fn list_skills() -> Result<Vec<SkillPlaybook>, String> {
    ensure_default_playbooks();
    let dir = get_custom_skills_dir();
    let mut skills = Vec::new();

    let entries = fs::read_dir(&dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let md = path.join("SKILL.md");
            if md.exists() {
                if let Ok(raw) = fs::read_to_string(&md) {
                    let id = entry.file_name().to_string_lossy().to_string();
                    let enabled = read_enabled_state(&path);
                    let updated_at = md
                        .metadata()
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    skills.push(parse_skill_markdown(&id, &raw, enabled, updated_at, &md));
                }
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            if let Ok(raw) = fs::read_to_string(&path) {
                let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let state_path = dir.join("..").join(".states").join(format!("{}.json", stem));
                let enabled = fs::read(&state_path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<SkillStateFile>(&b).ok())
                    .map(|s| s.enabled)
                    .unwrap_or(true);
                skills.push(parse_skill_markdown(&stem, &raw, enabled, 0, &path));
            }
        }
    }

    skills.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(skills)
}

pub fn get_skill(id: &str) -> Result<SkillPlaybook, String> {
    list_skills()?
        .into_iter()
        .find(|s| s.id == id || s.name.eq_ignore_ascii_case(id))
        .ok_or_else(|| format!("Skill '{}' not found", id))
}

pub fn create_or_update_skill(id: Option<&str>, name: &str, markdown: &str) -> Result<SkillPlaybook, String> {
    let dir = get_custom_skills_dir();
    let folder_id = id
        .filter(|s| !s.trim().is_empty())
        .map(|s| slugify(s))
        .unwrap_or_else(|| slugify(name));
    let skill_dir = dir.join(&folder_id);
    fs::create_dir_all(&skill_dir).map_err(|e| e.to_string())?;
    let md_path = skill_dir.join("SKILL.md");
    fs::write(&md_path, markdown).map_err(|e| e.to_string())?;
    let enabled = read_enabled_state(&skill_dir);
    Ok(parse_skill_markdown(&folder_id, markdown, enabled, now_secs(), &md_path))
}

pub fn toggle_skill(id: &str, enabled: bool) -> Result<SkillPlaybook, String> {
    let dir = get_custom_skills_dir();
    let skill_dir = dir.join(id);
    if skill_dir.is_dir() {
        write_enabled_state(&skill_dir, enabled)?;
        return get_skill(id);
    }
    let states_dir = dir.join("..").join(".states");
    fs::create_dir_all(&states_dir).map_err(|e| e.to_string())?;
    let state_file = states_dir.join(format!("{}.json", id));
    let json = serde_json::to_string_pretty(&SkillStateFile { enabled }).map_err(|e| e.to_string())?;
    fs::write(state_file, json).map_err(|e| e.to_string())?;
    get_skill(id)
}

pub fn delete_skill(id: &str) -> Result<bool, String> {
    let dir = get_custom_skills_dir();
    let skill_dir = dir.join(id);
    if skill_dir.is_dir() {
        fs::remove_dir_all(&skill_dir).map_err(|e| e.to_string())?;
        return Ok(true);
    }
    let loose = dir.join(format!("{}.md", id));
    if loose.exists() {
        fs::remove_file(&loose).map_err(|e| e.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

/// Builds a compact system-prompt addendum listing active custom SKILL.md playbooks.
pub fn build_active_skills_prompt(user_input: &str) -> String {
    let Ok(all) = list_skills() else {
        return String::new();
    };
    let enabled: Vec<_> = all.into_iter().filter(|s| s.enabled).collect();
    if enabled.is_empty() {
        return String::new();
    }

    let lower = user_input.to_lowercase();
    let mut out = String::from("\n\n[Active Custom SKILL.md Playbooks]:\nUse `joren.read_skill` to inspect a full playbook or follow matched triggers automatically:\n");
    for sk in &enabled {
        let matched = sk.triggers.iter().any(|t| !t.is_empty() && lower.contains(&t.to_lowercase()));
        out.push_str(&format!("- `{}` ({}): {}\n", sk.id, sk.name, sk.description));
        if matched {
            let preview: String = sk.body.chars().take(1200).collect();
            out.push_str(&format!("  [Triggered Playbook `{}` Instructions]:\n{}\n", sk.id, preview));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_skill_frontmatter() {
        let raw = "---\nname: Daily Briefing\ndescription: Morning summary\ntriggers: [brief, morning]\nallowed_tools: [joren.show_visual]\n---\n# Steps\nDo X.";
        let sk = parse_skill_markdown("daily", raw, true, 100, Path::new("SKILL.md"));
        assert_eq!(sk.name, "Daily Briefing");
        assert_eq!(sk.description, "Morning summary");
        assert_eq!(sk.triggers, vec!["brief", "morning"]);
        assert_eq!(sk.allowed_tools, vec!["joren.show_visual"]);
        assert!(sk.body.contains("# Steps"));
    }
}
