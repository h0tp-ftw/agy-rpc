use std::collections::BTreeMap;

use crate::config::{ButtonConfig, Config, StateSnapshot};
use crate::json::{HookPayload, JsonValue};

pub const DISCORD_TEXT_MIN: usize = 2;
pub const DISCORD_TEXT_MAX: usize = 128;
pub const DISCORD_BUTTON_LABEL_MAX: usize = 32;
pub const DISCORD_BUTTON_URL_MAX: usize = 512;
pub const DISCORD_MAX_BUTTONS: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityAssets {
    pub large_image: Option<String>,
    pub large_text: Option<String>,
    pub small_image: Option<String>,
    pub small_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub details: String,
    pub state: String,
    pub start_timestamp: i64,
    pub assets: Option<ActivityAssets>,
    pub buttons: Vec<ButtonConfig>,
}

impl Activity {
    pub fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("details".into(), JsonValue::String(self.details.clone()));
        map.insert("state".into(), JsonValue::String(self.state.clone()));

        let mut ts = BTreeMap::new();
        ts.insert("start".into(), JsonValue::Number(self.start_timestamp as f64));
        map.insert("timestamps".into(), JsonValue::Object(ts));

        if let Some(assets) = &self.assets {
            let mut a = BTreeMap::new();
            if let Some(v) = &assets.large_image {
                a.insert("large_image".into(), JsonValue::String(v.clone()));
            }
            if let Some(v) = &assets.large_text {
                a.insert("large_text".into(), JsonValue::String(v.clone()));
            }
            if let Some(v) = &assets.small_image {
                a.insert("small_image".into(), JsonValue::String(v.clone()));
            }
            if let Some(v) = &assets.small_text {
                a.insert("small_text".into(), JsonValue::String(v.clone()));
            }
            if !a.is_empty() {
                map.insert("assets".into(), JsonValue::Object(a));
            }
        }

        if !self.buttons.is_empty() {
            let btns = self
                .buttons
                .iter()
                .map(|b| {
                    let mut m = BTreeMap::new();
                    m.insert("label".into(), JsonValue::String(b.label.clone()));
                    m.insert("url".into(), JsonValue::String(b.url.clone()));
                    JsonValue::Object(m)
                })
                .collect();
            map.insert("buttons".into(), JsonValue::Array(btns));
        }

        JsonValue::Object(map)
    }
}

pub fn sanitize_text(value: &str, max_len: usize) -> String {
    let mut cleaned = String::with_capacity(value.len().min(max_len));
    let mut prev_space = true;
    for ch in value.chars() {
        let is_ws = ch == '\r' || ch == '\n' || ch == '\t' || ch.is_whitespace();
        if is_ws {
            if !prev_space {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(ch);
            prev_space = false;
        }
    }
    let cleaned = cleaned.trim();
    let char_count = cleaned.chars().count();
    if char_count < DISCORD_TEXT_MIN {
        return String::new();
    }
    if char_count <= max_len {
        return cleaned.to_string();
    }
    let keep = max_len.saturating_sub(1).max(1);
    let prefix: String = cleaned.chars().take(keep).collect();
    format!("{}…", prefix.trim_end())
}

pub fn extract_workspace_name(workspace_paths: &[String]) -> String {
    let Some(first) = workspace_paths.first() else {
        return String::new();
    };
    let trimmed = first.trim().trim_end_matches(|c| c == '\\' || c == '/');
    if trimmed.is_empty() {
        return String::new();
    }
    let base = trimmed
        .rsplit(|c| c == '\\' || c == '/')
        .next()
        .unwrap_or("");
    sanitize_text(base, 64)
}

pub fn format_model_name(raw_model: &str) -> String {
    let trimmed = raw_model.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.eq_ignore_ascii_case("auto") {
        return "Auto".into();
    }

    let parts: Vec<String> = trimmed
        .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|token| {
            if is_version_token(token) {
                return token.to_string();
            }
            if token.eq_ignore_ascii_case("xhigh") {
                return "XHigh".into();
            }
            if matches!(
                token.to_ascii_lowercase().as_str(),
                "low" | "medium" | "high" | "flash" | "lite" | "pro" | "ultra" | "mini" | "nano"
            ) {
                let mut chars = token.chars();
                if let Some(first) = chars.next() {
                    return format!("{}{}", first.to_ascii_uppercase(), chars.as_str().to_ascii_lowercase());
                }
            }
            let mut chars = token.chars();
            if let Some(first) = chars.next() {
                format!("{}{}", first.to_uppercase(), chars.as_str())
            } else {
                String::new()
            }
        })
        .collect();

    if parts.is_empty() {
        return String::new();
    }

    let last = parts.last().map(String::as_str).unwrap_or("");
    if parts.len() > 1 && matches!(last, "Low" | "Medium" | "High" | "XHigh") {
        format!("{} ({})", parts[..parts.len() - 1].join(" "), last)
    } else {
        parts.join(" ")
    }
}

fn is_version_token(token: &str) -> bool {
    let mut saw_digit = false;
    let mut prev_dot = false;
    for b in token.bytes() {
        if b.is_ascii_digit() {
            saw_digit = true;
            prev_dot = false;
        } else if b == b'.' && saw_digit && !prev_dot {
            prev_dot = true;
        } else {
            return false;
        }
    }
    saw_digit && !prev_dot
}

pub fn describe_tool_action(tool_name: &str) -> &'static str {
    let normalized = tool_name.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return "";
    }
    match normalized.as_str() {
        "read_file" | "view_file" | "view_file_outline" | "view_code_item" | "read_resource" => {
            "Reading files"
        }
        "write_file"
        | "edit_file"
        | "replace_file_content"
        | "multi_replace_file_content"
        | "delete_file" => "Editing code",
        "run_command" | "manage_task" | "send_command_input" => "Running commands",
        "search_web" | "fetch_url" | "read_url" => "Searching the web",
        "grep_search" | "find_by_name" | "list_dir" => "Exploring codebase",
        "invoke_subagent" | "send_message" | "manage_subagents" | "swarm" | "run_workflow" => {
            "Orchestrating agents"
        }
        "call_mcp_tool" | "list_resources" => "Calling MCP tools",
        "ask_question" | "update_steps" | "update_focus" => "Planning next steps",
        s if s.starts_with("browser_") => "Using browser agent",
        _ => "Running a tool",
    }
}

pub fn normalize_asset_key(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower_prefix = trimmed.len() >= 3
        && (trimmed[..3].eq_ignore_ascii_case("mp:")
            || (trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("http://"))
            || (trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("https://")));
    if lower_prefix {
        trimmed.chars().take(313).collect()
    } else {
        trimmed.to_lowercase().chars().take(313).collect()
    }
}

pub fn sanitize_buttons(buttons: &[ButtonConfig]) -> Vec<ButtonConfig> {
    let mut valid = Vec::with_capacity(DISCORD_MAX_BUTTONS);
    for btn in buttons {
        if valid.len() >= DISCORD_MAX_BUTTONS {
            break;
        }
        let label = sanitize_text(&btn.label, DISCORD_BUTTON_LABEL_MAX);
        let url = btn.url.trim();
        if label.is_empty() || url.is_empty() || url.len() > DISCORD_BUTTON_URL_MAX {
            continue;
        }
        let valid_scheme = (url.len() > 7 && url[..7].eq_ignore_ascii_case("http://"))
            || (url.len() > 8 && url[..8].eq_ignore_ascii_case("https://"));
        if !valid_scheme || url.chars().any(char::is_whitespace) {
            continue;
        }
        valid.push(ButtonConfig {
            label,
            url: url.to_string(),
        });
    }
    valid
}

pub fn build_state_snapshot(
    payload: &HookPayload,
    existing: Option<&StateSnapshot>,
    now_ms: i64,
) -> StateSnapshot {
    let event_name = payload.hook_event_name.trim().to_string();
    let ws = extract_workspace_name(&payload.workspace_paths);
    let workspace_name = if !ws.is_empty() {
        ws
    } else {
        existing.map(|s| s.workspace_name.clone()).unwrap_or_default()
    };

    let model_name = if !payload.model_name.trim().is_empty() {
        payload.model_name.trim().to_string()
    } else {
        existing.map(|s| s.model_name.clone()).unwrap_or_default()
    };

    let conversation_id = if !payload.conversation_id.trim().is_empty() {
        payload.conversation_id.trim().to_string()
    } else {
        existing.map(|s| s.conversation_id.clone()).unwrap_or_default()
    };

    let (status, action) = match event_name.as_str() {
        "SessionStart" => ("idle".to_string(), "Session started".to_string()),
        "Stop" => ("idle".to_string(), String::new()),
        "PostToolUse" => {
            let desc = describe_tool_action(&payload.tool_name);
            let act = if desc.is_empty() { "Running a tool" } else { desc };
            ("working".to_string(), act.to_string())
        }
        "PreInvocation" => ("working".to_string(), "Thinking".to_string()),
        "PostInvocation" => (
            "working".to_string(),
            existing
                .filter(|s| !s.action.is_empty())
                .map(|s| s.action.clone())
                .unwrap_or_else(|| "Thinking".to_string()),
        ),
        _ => (
            "working".to_string(),
            existing
                .filter(|s| !s.action.is_empty())
                .map(|s| s.action.clone())
                .unwrap_or_else(|| "Thinking".to_string()),
        ),
    };

    StateSnapshot {
        version: 1,
        status,
        event_name,
        action,
        workspace_name,
        model_name,
        conversation_id,
        updated_at: now_ms,
    }
}

pub fn build_activity(
    state: Option<&StateSnapshot>,
    config: &Config,
    session_start_sec: i64,
    now_ms: i64,
) -> Activity {
    let idle_timeout_ms = config.idle_timeout_seconds * 1000;
    let age_ms = match state {
        Some(s) if s.updated_at > 0 => (now_ms - s.updated_at).max(0),
        _ => i64::MAX,
    };
    let is_active = state.is_some_and(|s| s.status == "working" && age_ms <= idle_timeout_ms);

    let (details_raw, state_raw) = if is_active {
        let s = state.unwrap();
        let details = if config.show_workspace && !s.workspace_name.is_empty() {
            config.active_details_template.replace("{workspace}", &s.workspace_name)
        } else {
            config.active_details_no_workspace.clone()
        };

        let mut parts = Vec::with_capacity(2);
        if config.show_action && !s.action.is_empty() {
            parts.push(s.action.clone());
        }
        if config.show_model && !s.model_name.is_empty() {
            let pretty = format_model_name(&s.model_name);
            if !pretty.is_empty() {
                parts.push(pretty);
            }
        }
        let state_line = if parts.is_empty() {
            "Active session".to_string()
        } else {
            parts.join(" · ")
        };
        (details, state_line)
    } else {
        let details = config.idle_details.clone();
        let state_line = match state {
            Some(s)
                if config.show_workspace
                    && !s.workspace_name.is_empty()
                    && age_ms <= idle_timeout_ms.saturating_mul(4) =>
            {
                format!("Workspace: {}", s.workspace_name)
            }
            _ => config.idle_state.clone(),
        };
        (details, state_line)
    };

    let details = {
        let s = sanitize_text(&details_raw, DISCORD_TEXT_MAX);
        if s.is_empty() { "In Antigravity App".into() } else { s }
    };
    let state_line = {
        let s = sanitize_text(&state_raw, DISCORD_TEXT_MAX);
        if s.is_empty() { "Active session".into() } else { s }
    };

    let large_image = normalize_asset_key(&config.large_image);
    let small_image = normalize_asset_key(&config.small_image);
    let assets = if !large_image.is_empty() || !small_image.is_empty() {
        let large_text_src = if !config.large_text.is_empty() {
            config.large_text.as_str()
        } else {
            config.app_label.as_str()
        };
        Some(ActivityAssets {
            large_image: (!large_image.is_empty()).then_some(large_image),
            large_text: (!config.large_image.trim().is_empty())
                .then(|| sanitize_text(large_text_src, DISCORD_TEXT_MAX))
                .filter(|s| !s.is_empty()),
            small_image: (!small_image.is_empty()).then_some(small_image),
            small_text: (!config.small_image.trim().is_empty())
                .then(|| sanitize_text(&config.small_text, DISCORD_TEXT_MAX))
                .filter(|s| !s.is_empty()),
        })
    } else {
        None
    };

    let buttons = sanitize_buttons(&config.buttons);

    Activity {
        details,
        state: state_line,
        start_timestamp: session_start_sec,
        assets,
        buttons,
    }
}
