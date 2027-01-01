use std::io::{self, Write};
use std::path::Path;

use crate::activity::build_state_snapshot;
use crate::config::{
    get_state_dir, get_state_file_path, now_ms, read_state_safe, write_json_atomic, StateSnapshot,
};
use crate::json::parse_hook_payload;
use crate::state_ipc;

/// Skip redundant disk writes if state fields are identical and the last write
/// was less than 30 seconds ago (well below the 300s default idle timeout).
const NOOP_WRITE_WINDOW_MS: i64 = 30_000;

pub fn should_skip_write(existing: Option<&StateSnapshot>, next: &StateSnapshot) -> bool {
    let Some(prev) = existing else {
        return false;
    };
    prev.status == next.status
        && prev.action == next.action
        && prev.workspace_name == next.workspace_name
        && prev.model_name == next.model_name
        && prev.conversation_id == next.conversation_id
        && (next.updated_at - prev.updated_at).abs() < NOOP_WRITE_WINDOW_MS
}

pub fn process_hook_reader<R: io::Read>(reader: R, state_file: &Path, now: i64) -> String {
    let mut event_name = String::new();
    if let Ok(payload) = parse_hook_payload(reader) {
        event_name = payload.hook_event_name.trim().to_string();
        let state_dir = state_file.parent().unwrap_or_else(|| Path::new("."));

        // Hot-path optimization: on PreInvocation/PostToolUse, try direct IPC
        // to the running sidecar without reading or writing state.json on disk.
        let is_hot_event = event_name == "PreInvocation" || event_name == "PostToolUse";
        if is_hot_event {
            let snapshot = build_state_snapshot(&payload, None, now);
            let line = snapshot.to_json().to_json_string();
            if state_ipc::send_snapshot(state_dir, &line).is_ok() {
                return "{}\n".into();
            }
        }

        // Fallback (sidecar not running) or lifecycle boundary (SessionStart / Stop):
        // persist atomically to state.json and also notify sidecar over IPC if live.
        let existing = read_state_safe(state_file);
        let snapshot = build_state_snapshot(&payload, existing.as_ref(), now);
        let json_val = snapshot.to_json();
        let _ = state_ipc::send_snapshot(state_dir, &json_val.to_json_string());
        if !should_skip_write(existing.as_ref(), &snapshot) {
            let _ = write_json_atomic(state_file, &json_val);
        }
    }
    if event_name == "Stop" {
        "{\"decision\":\"stop\"}\n".into()
    } else {
        "{}\n".into()
    }
}

pub fn run_hook() {
    let state_file = get_state_file_path(&get_state_dir());
    let stdin = io::stdin();
    let out = process_hook_reader(stdin.lock(), &state_file, now_ms());
    let _ = io::stdout().write_all(out.as_bytes());
    let _ = io::stdout().flush();
}
