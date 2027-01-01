use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::json::{self, JsonValue};

pub const APP_DIR_NAME: &str = "antigravity-discord-rpc";
pub const DEFAULT_CLIENT_ID: &str = "1516436726841606345";
pub const DEFAULT_LARGE_IMAGE: &str = "google-antigravity-icon-full-color";
pub const DEFAULT_BUTTON_LABEL: &str = "Get agy-rpc";
pub const DEFAULT_BUTTON_URL: &str = "https://github.com/h0tp-ftw/agy-rpc";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonConfig {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub client_id: String,
    pub app_label: String,
    pub large_image: String,
    pub large_text: String,
    pub small_image: String,
    pub small_text: String,
    pub show_workspace: bool,
    pub show_model: bool,
    pub show_action: bool,
    pub idle_timeout_seconds: i64,
    pub idle_details: String,
    pub idle_state: String,
    pub active_details_template: String,
    pub active_details_no_workspace: String,
    pub buttons: Vec<ButtonConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            client_id: DEFAULT_CLIENT_ID.into(),
            app_label: "Google Antigravity 2".into(),
            large_image: DEFAULT_LARGE_IMAGE.into(),
            large_text: "Google Antigravity 2".into(),
            small_image: String::new(),
            small_text: String::new(),
            show_workspace: true,
            show_model: true,
            show_action: true,
            idle_timeout_seconds: 300,
            idle_details: "In Antigravity App".into(),
            idle_state: "Idle — ready for the next task".into(),
            active_details_template: "Working in {workspace}".into(),
            active_details_no_workspace: "Agent is working".into(),
            buttons: vec![ButtonConfig {
                label: DEFAULT_BUTTON_LABEL.into(),
                url: DEFAULT_BUTTON_URL.into(),
            }],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateSnapshot {
    pub version: i64,
    pub status: String,
    pub event_name: String,
    pub action: String,
    pub workspace_name: String,
    pub model_name: String,
    pub conversation_id: String,
    pub updated_at: i64,
}

impl StateSnapshot {
    pub fn to_json(&self) -> JsonValue {
        let mut map = BTreeMap::new();
        map.insert("version".into(), JsonValue::Number(self.version as f64));
        map.insert("status".into(), JsonValue::String(self.status.clone()));
        map.insert(
            "eventName".into(),
            JsonValue::String(self.event_name.clone()),
        );
        map.insert("action".into(), JsonValue::String(self.action.clone()));
        map.insert(
            "workspaceName".into(),
            JsonValue::String(self.workspace_name.clone()),
        );
        map.insert(
            "modelName".into(),
            JsonValue::String(self.model_name.clone()),
        );
        map.insert(
            "conversationId".into(),
            JsonValue::String(self.conversation_id.clone()),
        );
        map.insert(
            "updatedAt".into(),
            JsonValue::Number(self.updated_at as f64),
        );
        JsonValue::Object(map)
    }

    pub fn from_json(val: &JsonValue) -> Option<Self> {
        let obj = val.as_object()?;
        Some(Self {
            version: obj.get("version").and_then(JsonValue::as_i64).unwrap_or(1),
            status: obj
                .get("status")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string(),
            event_name: obj
                .get("eventName")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string(),
            action: obj
                .get("action")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string(),
            workspace_name: obj
                .get("workspaceName")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string(),
            model_name: obj
                .get("modelName")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string(),
            conversation_id: obj
                .get("conversationId")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string(),
            updated_at: obj
                .get("updatedAt")
                .and_then(JsonValue::as_i64)
                .unwrap_or(0),
        })
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn now_sec() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn get_state_dir() -> PathBuf {
    if let Ok(override_dir) = env::var("AGY_RPC_STATE_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join(APP_DIR_NAME);
            }
        }
        let home = env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        PathBuf::from(home)
            .join("AppData")
            .join("Roaming")
            .join(APP_DIR_NAME)
    }

    #[cfg(target_os = "macos")]
    {
        let home = env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join(APP_DIR_NAME)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(xdg) = env::var("XDG_STATE_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join(APP_DIR_NAME);
            }
        }
        let home = env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home)
            .join(".local")
            .join("state")
            .join(APP_DIR_NAME)
    }
}

pub fn get_state_file_path(state_dir: &Path) -> PathBuf {
    state_dir.join("state.json")
}

pub fn get_config_file_path(state_dir: &Path) -> PathBuf {
    state_dir.join("config.json")
}

pub fn read_json_safe(path: &Path) -> Option<JsonValue> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw).trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = json::parse(trimmed).ok()?;
    if parsed.as_object().is_some() {
        Some(parsed)
    } else {
        None
    }
}

pub fn read_state_safe(path: &Path) -> Option<StateSnapshot> {
    let val = read_json_safe(path)?;
    StateSnapshot::from_json(&val)
}

pub fn write_json_atomic(path: &Path, val: &JsonValue) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state.json");
    let tmp_name = format!("{}.{}.{}.tmp", file_name, std::process::id(), now_ms());
    let tmp_path = path.with_file_name(tmp_name);
    let mut serialized = val.to_json_string();
    serialized.push('\n');
    fs::write(&tmp_path, serialized)?;
    if fs::rename(&tmp_path, path).is_err() {
        // Fallback for occasional Windows file-lock races during concurrent reads/writes.
        fs::copy(&tmp_path, path)?;
        let _ = fs::remove_file(&tmp_path);
    }
    Ok(())
}

pub fn is_valid_client_id(value: &str) -> bool {
    let t = value.trim();
    let len = t.len();
    (15..=22).contains(&len) && t.bytes().all(|b| b.is_ascii_digit())
}

pub fn clamp_i64(value: Option<f64>, min: i64, max: i64, fallback: i64) -> i64 {
    match value {
        Some(v) if v.is_finite() => (v.round() as i64).clamp(min, max),
        _ => fallback,
    }
}

pub fn load_config(state_dir: &Path, env_client_id: Option<&str>, cli_client_id: &str) -> Config {
    let mut cfg = Config::default();
    let file_json = read_json_safe(&get_config_file_path(state_dir));
    let mut file_client_id = String::new();

    if let Some(obj) = file_json.as_ref().and_then(JsonValue::as_object) {
        if let Some(s) = obj.get("clientId").and_then(JsonValue::as_str) {
            file_client_id = s.trim().to_string();
        }
        if let Some(s) = obj.get("appLabel").and_then(JsonValue::as_str) {
            cfg.app_label = s.to_string();
        }
        if let Some(s) = obj.get("largeImage").and_then(JsonValue::as_str) {
            cfg.large_image = s.to_string();
        }
        if let Some(s) = obj.get("largeText").and_then(JsonValue::as_str) {
            cfg.large_text = s.to_string();
        }
        if let Some(s) = obj.get("smallImage").and_then(JsonValue::as_str) {
            cfg.small_image = s.to_string();
        }
        if let Some(s) = obj.get("smallText").and_then(JsonValue::as_str) {
            cfg.small_text = s.to_string();
        }
        if let Some(b) = obj.get("showWorkspace").and_then(JsonValue::as_bool) {
            cfg.show_workspace = b;
        }
        if let Some(b) = obj.get("showModel").and_then(JsonValue::as_bool) {
            cfg.show_model = b;
        }
        if let Some(b) = obj.get("showAction").and_then(JsonValue::as_bool) {
            cfg.show_action = b;
        }
        if let Some(v) = obj.get("idleTimeoutSeconds") {
            cfg.idle_timeout_seconds = clamp_i64(v.as_f64(), 15, 86_400, cfg.idle_timeout_seconds);
        }
        if let Some(s) = obj.get("idleDetails").and_then(JsonValue::as_str) {
            cfg.idle_details = s.to_string();
        }
        if let Some(s) = obj.get("idleState").and_then(JsonValue::as_str) {
            cfg.idle_state = s.to_string();
        }
        if let Some(s) = obj.get("activeDetailsTemplate").and_then(JsonValue::as_str) {
            cfg.active_details_template = s.to_string();
        }
        if let Some(s) = obj
            .get("activeDetailsNoWorkspace")
            .and_then(JsonValue::as_str)
        {
            cfg.active_details_no_workspace = s.to_string();
        }
        if let Some(arr) = obj.get("buttons").and_then(JsonValue::as_array) {
            cfg.buttons = arr
                .iter()
                .filter_map(|item| {
                    let b = item.as_object()?;
                    let label = b.get("label")?.as_str()?.to_string();
                    let url = b.get("url")?.as_str()?.to_string();
                    Some(ButtonConfig { label, url })
                })
                .collect();
        }
    }

    let arg_id = cli_client_id.trim();
    let env_id = env_client_id.unwrap_or("").trim();

    cfg.client_id = if !arg_id.is_empty() {
        arg_id.to_string()
    } else if !file_client_id.is_empty() {
        file_client_id
    } else if !env_id.is_empty() {
        env_id.to_string()
    } else {
        DEFAULT_CLIENT_ID.to_string()
    };

    cfg
}
