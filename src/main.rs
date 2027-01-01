mod activity;
mod config;
mod hook;
mod ipc;
mod json;
mod sidecar;
mod state_ipc;
mod watcher;

use std::env;
use std::process;

use sidecar::SidecarOpts;

fn print_help() {
    println!(
        "agy-rpc {}\n\nUSAGE:\n  agy-rpc sidecar [--dry-run] [--once] [--client-id <ID>]\n  agy-rpc hook\n  agy-rpc --version\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        if let Err(e) = sidecar::run_sidecar(SidecarOpts::default()) {
            eprintln!("[discord-rpc] {}", e);
            process::exit(1);
        }
        return;
    }

    match args[0].as_str() {
        "hook" => hook::run_hook(),
        "--help" | "-h" => print_help(),
        "--version" | "-V" => println!("agy-rpc {}", env!("CARGO_PKG_VERSION")),
        cmd => {
            let rest = if cmd == "sidecar" {
                &args[1..]
            } else {
                &args[..]
            };
            let mut opts = SidecarOpts::default();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--dry-run" => opts.dry_run = true,
                    "--once" => opts.once = true,
                    "--client-id" if i + 1 < rest.len() => {
                        i += 1;
                        opts.client_id = rest[i].clone();
                    }
                    s if s.starts_with("--client-id=") => {
                        opts.client_id = s["--client-id=".len()..].to_string();
                    }
                    _ => {}
                }
                i += 1;
            }
            if let Err(e) = sidecar::run_sidecar(opts) {
                eprintln!("[discord-rpc] {}", e);
                process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Cursor;

    use crate::activity::*;
    use crate::config::*;
    use crate::hook::{process_hook_reader, should_skip_write};
    use crate::ipc::*;
    use crate::json::{self, HookPayload, JsonValue};

    #[test]
    fn test_format_model_name() {
        assert_eq!(format_model_name("auto"), "Auto");
        assert_eq!(
            format_model_name("gemini-3.6-flash-medium"),
            "Gemini 3.6 Flash (Medium)"
        );
        assert_eq!(
            format_model_name("gemini-4-neon-xhigh"),
            "Gemini 4 Neon (XHigh)"
        );
        assert_eq!(format_model_name("claude_sonnet_4"), "Claude Sonnet 4");
        assert_eq!(format_model_name(""), "");
    }

    #[test]
    fn test_extract_workspace_name() {
        assert_eq!(
            extract_workspace_name(&[r"c:\Users\alice\Documents\Code\agy-rpc\".into()]),
            "agy-rpc"
        );
        assert_eq!(
            extract_workspace_name(&["/home/alice/repos/my-project".into()]),
            "my-project"
        );
        assert_eq!(extract_workspace_name(&[]), "");
    }

    #[test]
    fn test_describe_tool_action() {
        assert_eq!(describe_tool_action("edit_file"), "Editing code");
        assert_eq!(describe_tool_action("run_command"), "Running commands");
        assert_eq!(describe_tool_action("browser_click"), "Using browser agent");
        assert_eq!(describe_tool_action("call_mcp_tool"), "Calling MCP tools");
        assert_eq!(
            describe_tool_action("unknown_secret_tool"),
            "Running a tool"
        );
    }

    #[test]
    fn test_sanitize_text() {
        assert_eq!(sanitize_text("a", DISCORD_TEXT_MAX), "");
        assert_eq!(
            sanitize_text("line1\nline2\t\tline3", DISCORD_TEXT_MAX),
            "line1 line2 line3"
        );
        let long_text = "x".repeat(200);
        let clamped = sanitize_text(&long_text, 128);
        assert_eq!(clamped.chars().count(), 128);
        assert!(clamped.ends_with('…'));
    }

    #[test]
    fn test_normalize_asset_key() {
        assert_eq!(normalize_asset_key("Antigravity_Logo"), "antigravity_logo");
        assert_eq!(
            normalize_asset_key("https://example.com/Logo.PNG"),
            "https://example.com/Logo.PNG"
        );
        assert_eq!(
            normalize_asset_key("mp:external/abc/Logo.png"),
            "mp:external/abc/Logo.png"
        );
    }

    #[test]
    fn test_sanitize_buttons() {
        let buttons = sanitize_buttons(&[
            ButtonConfig {
                label: "One".into(),
                url: "https://antigravity.google".into(),
            },
            ButtonConfig {
                label: "Bad".into(),
                url: "javascript:alert(1)".into(),
            },
            ButtonConfig {
                label: "A".repeat(40),
                url: "https://example.com/two".into(),
            },
            ButtonConfig {
                label: "Three".into(),
                url: "https://example.com/three".into(),
            },
        ]);
        assert_eq!(buttons.len(), 2);
        assert_eq!(buttons[0].label, "One");
        assert_eq!(buttons[1].label.chars().count(), 32);
    }

    #[test]
    fn test_build_state_snapshot_privacy() {
        let payload = HookPayload {
            hook_event_name: "PostToolUse".into(),
            conversation_id: "conv-1".into(),
            workspace_paths: vec![r"C:\secret\dir\cool-app".into()],
            model_name: "gemini-4-neon-high".into(),
            tool_name: "run_command".into(),
        };
        let state = build_state_snapshot(&payload, None, 1000);
        let serialized = state.to_json().to_json_string();
        assert_eq!(state.status, "working");
        assert_eq!(state.workspace_name, "cool-app");
        assert_eq!(state.action, "Running commands");
        assert!(!serialized.contains(r"C:\secret\dir"));
    }

    #[test]
    fn test_streaming_hook_parser_skips_huge_args() {
        let huge = "A".repeat(2 * 1024 * 1024);
        let input = format!(
            r#"{{"hookEventName":"PostToolUse","lastUserInput":"secret prompt","workspacePaths":["C:\\code\\agy-rpc"],"modelName":"gemini-4-neon-xhigh","toolCall":{{"args":{{"content":"{}"}},"name":"write_file"}}}}"#,
            huge
        );
        let parsed = json::parse_hook_payload(Cursor::new(input.as_bytes())).unwrap();
        assert_eq!(parsed.hook_event_name, "PostToolUse");
        assert_eq!(parsed.workspace_paths, vec![r"C:\code\agy-rpc"]);
        assert_eq!(parsed.model_name, "gemini-4-neon-xhigh");
        assert_eq!(parsed.tool_name, "write_file");
    }

    #[test]
    fn test_build_activity_idle_transition_and_assets() {
        let now_ms = 1_760_000_000_000i64;
        let cfg = Config::default();
        let state = StateSnapshot {
            version: 1,
            status: "working".into(),
            event_name: "PostToolUse".into(),
            action: "Editing code".into(),
            workspace_name: "agy-rpc".into(),
            model_name: "gemini-4-neon-xhigh".into(),
            conversation_id: "c1".into(),
            updated_at: now_ms - 10_000,
        };
        let active = build_activity(Some(&state), &cfg, (now_ms - 60_000) / 1000, now_ms);
        assert_eq!(active.details, "Working in agy-rpc");
        assert_eq!(active.state, "Editing code · Gemini 4 Neon (XHigh)");
        assert_eq!(active.start_timestamp.to_string().len(), 10);
        assert_eq!(
            active.assets.as_ref().unwrap().large_image.as_deref(),
            Some(DEFAULT_LARGE_IMAGE)
        );

        let mut stale_state = state;
        stale_state.updated_at = now_ms - (cfg.idle_timeout_seconds + 5) * 1000;
        let stale = build_activity(Some(&stale_state), &cfg, (now_ms - 600_000) / 1000, now_ms);
        assert_eq!(stale.details, "In Antigravity App");
        assert_eq!(stale.state, "Workspace: agy-rpc");

        let mut no_img_cfg = cfg;
        no_img_cfg.large_image.clear();
        no_img_cfg.small_image.clear();
        let no_assets = build_activity(None, &no_img_cfg, 1_760_000_000, 1_760_000_000_000);
        assert!(no_assets.assets.is_none());
    }

    #[test]
    fn test_client_id_and_config_precedence() {
        assert!(is_valid_client_id("123456789012345678"));
        assert!(!is_valid_client_id("not-an-id"));
        assert!(!is_valid_client_id("12345"));

        let tmp = std::env::temp_dir().join(format!("agy-rpc-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let cfg_content = "\u{feff}{\"clientId\":\"222222222222222222\",\"showModel\":false,\"idleTimeoutSeconds\":5}";
        fs::write(tmp.join("config.json"), cfg_content).unwrap();

        let from_file = load_config(&tmp, Some("111111111111111111"), "");
        assert_eq!(from_file.client_id, "222222222222222222");
        assert!(!from_file.show_model);
        assert_eq!(from_file.idle_timeout_seconds, 15);

        let from_cli = load_config(&tmp, None, "333333333333333333");
        assert_eq!(from_cli.client_id, "333333333333333333");

        let empty_dir = tmp.join("empty");
        fs::create_dir_all(&empty_dir).unwrap();
        let from_default = load_config(&empty_dir, None, "");
        assert_eq!(from_default.client_id, DEFAULT_CLIENT_ID);
        assert_eq!(from_default.large_image, DEFAULT_LARGE_IMAGE);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_frame_decoder_split_and_coalesced() {
        let mut decoder = FrameDecoder::new();
        let mut combined = encode_frame(OP_FRAME, r#"{"evt":"READY","idx":1}"#);
        combined.extend_from_slice(&encode_frame(OP_PING, r#"{"ping":true}"#));

        let mut frames = Vec::new();
        for res in decoder.push(&combined[..3]) {
            frames.push(res.unwrap());
        }
        for res in decoder.push(&combined[3..10]) {
            frames.push(res.unwrap());
        }
        for res in decoder.push(&combined[10..]) {
            frames.push(res.unwrap());
        }

        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].opcode, OP_FRAME);
        assert_eq!(
            frames[0]
                .data
                .as_ref()
                .unwrap()
                .get("idx")
                .and_then(JsonValue::as_i64),
            Some(1)
        );
        assert_eq!(frames[1].opcode, OP_PING);
    }

    #[test]
    fn test_candidate_pipe_paths() {
        let win = get_candidate_pipe_paths(true, &[]);
        assert_eq!(win[0], r"\\.\pipe\discord-ipc-0");
        assert_eq!(win.len(), 10);

        let linux = get_candidate_pipe_paths(false, &[("XDG_RUNTIME_DIR", "/run/user/1000")]);
        assert!(linux.contains(&"/run/user/1000/discord-ipc-0".to_string()));
        assert!(linux.contains(&"/run/user/1000/app/dev.vencord.Vesktop/discord-ipc-0".to_string()));
    }

    #[test]
    fn test_hook_atomic_update_and_noop_skip() {
        let tmp = std::env::temp_dir().join(format!("agy-rpc-hook-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let state_file = get_state_file_path(&tmp);

        let out1 = process_hook_reader(
            Cursor::new(
                r#"{"hookEventName":"PreInvocation","conversationId":"c1","workspacePaths":["C:\\code\\agy-rpc"],"modelName":"gemini-4-neon-xhigh"}"#,
            ),
            &state_file,
            100_000,
        );
        assert_eq!(out1, "{}\n");
        let st1 = read_state_safe(&state_file).unwrap();
        assert_eq!(st1.status, "working");
        assert_eq!(st1.workspace_name, "agy-rpc");
        assert_eq!(st1.action, "Thinking");

        // Identical state within 30s should skip write.
        let mut dup = st1.clone();
        dup.updated_at = 110_000;
        assert!(should_skip_write(Some(&st1), &dup));

        let out2 = process_hook_reader(
            Cursor::new(r#"{"hookEventName":"Stop","terminationReason":"NO_TOOL_CALL"}"#),
            &state_file,
            120_000,
        );
        assert_eq!(out2, "{\"decision\":\"stop\"}\n");
        let st2 = read_state_safe(&state_file).unwrap();
        assert_eq!(st2.status, "idle");
        assert_eq!(st2.workspace_name, "agy-rpc");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(unix)]
    #[test]
    fn test_ipc_client_roundtrip_unix() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        use std::thread;

        let sock_path = std::env::temp_dir()
            .join(format!("agy-rpc-test-{}.sock", std::process::id()))
            .to_string_lossy()
            .to_string();
        let _ = fs::remove_file(&sock_path);

        let listener = UnixListener::bind(&sock_path).unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut dec = FrameDecoder::new();
            let mut buf = [0u8; 4096];
            let mut saw_pong = false;
            let mut saw_set = false;
            let mut saw_close = false;
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for frame in dec.push(&buf[..n]).into_iter().flatten() {
                    match frame.opcode {
                        OP_HANDSHAKE => {
                            let _ = stream.write_all(&encode_frame(
                                OP_FRAME,
                                r#"{"cmd":"DISPATCH","evt":"READY","data":{"v":1}}"#,
                            ));
                            let _ = stream.write_all(&encode_frame(OP_PING, r#"{"nonce":"p1"}"#));
                        }
                        OP_PONG => saw_pong = true,
                        OP_FRAME => {
                            if let Some(d) = frame.data {
                                if d.get("cmd").and_then(JsonValue::as_str) == Some("SET_ACTIVITY")
                                {
                                    saw_set = true;
                                    let nonce =
                                        d.get("nonce").and_then(JsonValue::as_str).unwrap_or("");
                                    let resp = format!(
                                        r#"{{"cmd":"SET_ACTIVITY","evt":null,"nonce":"{}","data":null}}"#,
                                        nonce
                                    );
                                    let _ = stream.write_all(&encode_frame(OP_FRAME, &resp));
                                }
                            }
                        }
                        OP_CLOSE => {
                            saw_close = true;
                            break;
                        }
                        _ => {}
                    }
                }
                if saw_close {
                    break;
                }
            }
            (saw_pong, saw_set, saw_close)
        });

        let mut client = DiscordIpcClient::new("123456789012345678");
        let connected = client
            .connect(Some(std::slice::from_ref(&sock_path)))
            .unwrap();
        assert_eq!(connected, sock_path);

        let act = Activity {
            details: "Testing RPC".into(),
            state: "Mock socket".into(),
            start_timestamp: 1_760_000_000,
            assets: None,
            buttons: vec![],
        };
        client.set_activity(&act).unwrap();
        client.close(true);

        let (saw_pong, saw_set, saw_close) = server.join().unwrap();
        let _ = fs::remove_file(&sock_path);
        assert!(saw_pong);
        assert!(saw_set);
        assert!(saw_close);
    }

    #[cfg(windows)]
    #[test]
    fn test_ipc_client_roundtrip_windows() {
        use std::ffi::c_void;
        use std::fs::File;
        use std::io::{Read, Write};
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::io::FromRawHandle;
        use std::thread;

        type Handle = isize;
        const INVALID_HANDLE_VALUE: Handle = -1;
        const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
        const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
        const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
        const PIPE_WAIT: u32 = 0x0000_0000;

        #[link(name = "kernel32")]
        extern "system" {
            fn CreateNamedPipeW(
                lp_name: *const u16,
                dw_open_mode: u32,
                dw_pipe_mode: u32,
                n_max_instances: u32,
                n_out_buffer_size: u32,
                n_in_buffer_size: u32,
                n_default_time_out: u32,
                lp_security_attributes: *mut c_void,
            ) -> Handle;
            fn ConnectNamedPipe(h_named_pipe: Handle, lp_overlapped: *mut c_void) -> i32;
        }

        let pipe_path = format!(r"\\.\pipe\agy-rpc-test-{}-{}", std::process::id(), now_ms());
        let wide: Vec<u16> = std::ffi::OsStr::new(&pipe_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let raw_handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                4096,
                4096,
                0,
                std::ptr::null_mut(),
            )
        };
        assert!(raw_handle != 0 && raw_handle != INVALID_HANDLE_VALUE);

        let server = thread::spawn(move || {
            let handle = raw_handle;
            unsafe {
                ConnectNamedPipe(handle, std::ptr::null_mut());
            }
            let mut file = unsafe { File::from_raw_handle(handle as *mut c_void) };
            let mut dec = FrameDecoder::new();
            let mut buf = [0u8; 4096];
            let mut saw_pong = false;
            let mut set_count = 0usize;
            let mut saw_close = false;

            while let Ok(n) = file.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for frame in dec.push(&buf[..n]).into_iter().flatten() {
                    match frame.opcode {
                        OP_HANDSHAKE => {
                            let _ = file.write_all(&encode_frame(
                                OP_FRAME,
                                r#"{"cmd":"DISPATCH","evt":"READY","data":{"v":1}}"#,
                            ));
                            let _ = file.write_all(&encode_frame(OP_PING, r#"{"nonce":"p1"}"#));
                            let _ = file.flush();
                        }
                        OP_PONG => saw_pong = true,
                        OP_FRAME => {
                            if let Some(d) = frame.data {
                                if d.get("cmd").and_then(JsonValue::as_str) == Some("SET_ACTIVITY")
                                {
                                    set_count += 1;
                                    let nonce =
                                        d.get("nonce").and_then(JsonValue::as_str).unwrap_or("");
                                    let resp = format!(
                                        r#"{{"cmd":"SET_ACTIVITY","evt":null,"nonce":"{}","data":null}}"#,
                                        nonce
                                    );
                                    let _ = file.write_all(&encode_frame(OP_FRAME, &resp));
                                    let _ = file.flush();
                                }
                            }
                        }
                        OP_CLOSE => {
                            saw_close = true;
                            break;
                        }
                        _ => {}
                    }
                }
                if saw_close {
                    break;
                }
            }
            (saw_pong, set_count, saw_close)
        });

        let mut client = DiscordIpcClient::new("123456789012345678");
        let connected = client
            .connect(Some(std::slice::from_ref(&pipe_path)))
            .unwrap();
        assert_eq!(connected, pipe_path);

        let act = Activity {
            details: "Testing RPC".into(),
            state: "Mock Windows pipe".into(),
            start_timestamp: 1_760_000_000,
            assets: None,
            buttons: vec![],
        };
        client.set_activity(&act).unwrap();
        client.close(true);

        let (saw_pong, set_count, saw_close) = server.join().unwrap();
        assert!(saw_pong);
        assert_eq!(set_count, 2);
        assert!(saw_close);
    }

    #[test]
    fn test_utf8_multibyte_asset_and_button_safety() {
        let cfg = Config {
            large_image: "🚀日本語".into(),
            small_image: "🔥é".into(),
            buttons: vec![
                crate::config::ButtonConfig {
                    label: "🚀 Launch".into(),
                    url: "🚀not-http".into(),
                },
                crate::config::ButtonConfig {
                    label: "Docs".into(),
                    url: "HTTPS://antigravity.google".into(),
                },
            ],
            ..Default::default()
        };
        let state = StateSnapshot {
            version: 1,
            status: "active".into(),
            action: "Editing code".into(),
            workspace_name: "🦀-プロジェクト-".repeat(20),
            model_name: "Gemini 3.6 Flash".into(),
            conversation_id: "conv-1".into(),
            event_name: "PreInvocation".into(),
            updated_at: 1_760_000_000_000,
        };
        let act = build_activity(Some(&state), &cfg, 1_760_000_000_000, 1_760_000_000_000);
        assert!(act.details.chars().count() <= 128);
        assert!(act.state.chars().count() <= 128);
        let assets = act.assets.expect("assets present");
        assert_eq!(assets.large_image.as_deref(), Some("🚀日本語"));
        assert_eq!(assets.small_image.as_deref(), Some("🔥é"));
        assert_eq!(act.buttons.len(), 1);
        assert_eq!(act.buttons[0].label, "Docs");
    }

    #[test]
    fn test_stream_parser_surrogate_pairs_and_many_workspaces() {
        let raw = r#"{
            "event": "PreInvocation",
            "model": "claude-3-7-sonnet",
            "workspace_roots": [
                "C:\\w\\1","C:\\w\\2","C:\\w\\3","C:\\w\\4",
                "C:\\w\\5","C:\\w\\6","C:\\w\\7","C:\\w\\8",
                "C:\\w\\9","C:\\w\\10","C:\\w\\11","C:\\w\\12",
                "C:\\w\\13","C:\\w\\14","C:\\w\\15","C:\\w\\16",
                "C:\\w\\\uD83D\uDE80rocket"
            ]
        }"#;
        let v = json::parse(raw).expect("valid json");
        let roots = v.get("workspace_roots").and_then(|x| x.as_array()).unwrap();
        assert_eq!(roots.len(), 17);
        assert_eq!(roots[16].as_str(), Some("C:\\w\\🚀rocket"));
    }

    #[test]
    fn test_activity_write_json_matches_to_json() {
        let act = Activity {
            details: "Editing \"main.rs\" \\ 🚀".into(),
            state: "Workspace: agy-rpc".into(),
            start_timestamp: 1_760_000_000,
            assets: Some(crate::activity::ActivityAssets {
                large_image: Some("google-antigravity-icon-full-color".into()),
                large_text: Some("Google Antigravity 2".into()),
                small_image: Some("rust".into()),
                small_text: Some("Rust".into()),
            }),
            buttons: vec![crate::config::ButtonConfig {
                label: crate::config::DEFAULT_BUTTON_LABEL.into(),
                url: crate::config::DEFAULT_BUTTON_URL.into(),
            }],
        };
        let mut buf = String::new();
        act.write_json(&mut buf);
        let parsed = json::parse(&buf).expect("write_json produces valid JSON");
        assert_eq!(parsed, act.to_json());
    }

    #[test]
    fn test_default_config_button_points_to_plugin_repo() {
        let cfg = Config::default();
        assert_eq!(cfg.buttons.len(), 1);
        assert_eq!(cfg.buttons[0].label, "Get agy-rpc");
        assert_eq!(cfg.buttons[0].url, "https://github.com/h0tp-ftw/agy-rpc");
    }

    #[test]
    fn test_frame_decoder_rejects_oversized_frame() {
        let mut dec = FrameDecoder::new();
        let mut header = [0u8; 8];
        header[0..4].copy_from_slice(&1u32.to_le_bytes());
        header[4..8].copy_from_slice(&((MAX_FRAME_BYTES as u32) + 1).to_le_bytes());
        let res = dec.push(&header);
        assert_eq!(res.len(), 1);
        assert!(res[0].is_err());
    }

    #[test]
    fn test_state_ipc_and_hook_zero_disk_io_roundtrip() {
        use crate::state_ipc::StateIpcServer;
        use crate::watcher::{DirWatcher, WakeReason};
        use std::sync::Arc;
        use std::time::Duration;

        let dir = std::env::temp_dir().join(format!(
            "agy-rpc-ipc-zero-disk-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::create_dir_all(&dir);
        let mut watcher = DirWatcher::new(&dir);
        let waker = watcher.waker();
        let mut server = StateIpcServer::start(&dir, None, Arc::new(move || waker.wake()))
            .expect("StateIpcServer should start cleanly");

        let payload = r#"{"hookEventName":"PreInvocation","modelName":"gemini-2.5-pro","workspacePaths":["C:\\Users\\dev\\agy-rpc"]}"#;
        let state_file = dir.join("state.json");
        let out = process_hook_reader(Cursor::new(payload), &state_file, 1_760_000_000_500);
        assert_eq!(out, "{}\n");

        let reason = watcher.wait(Duration::from_secs(2));
        assert_eq!(reason, WakeReason::IpcWakeup);

        let raw_snap = server
            .take_latest()
            .expect("IPC snapshot should be present");
        let parsed = json::parse(&raw_snap).expect("snapshot is valid JSON");
        let snap = StateSnapshot::from_json(&parsed).expect("valid state snapshot");
        assert_eq!(snap.status, "working");
        assert_eq!(snap.model_name, "gemini-2.5-pro");
        assert_eq!(snap.workspace_name, "agy-rpc");
        assert_eq!(snap.updated_at, 1_760_000_000_500);

        // Hot-path hook event must NOT create state.json on disk when IPC succeeded.
        assert!(!state_file.exists());

        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}
