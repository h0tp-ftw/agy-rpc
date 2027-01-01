use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use crate::activity::build_activity;
use crate::config::{
    get_config_file_path, get_state_dir, get_state_file_path, is_valid_client_id, load_config,
    now_ms, now_sec, read_state_safe, Config, StateSnapshot,
};
use crate::ipc::{default_candidate_pipe_paths, DiscordIpcClient};
use crate::watcher::DirWatcher;

const MIN_UPDATE_INTERVAL: Duration = Duration::from_secs(5);
const INITIAL_RETRY: Duration = Duration::from_secs(2);
const MAX_RETRY: Duration = Duration::from_secs(15);
const CONNECTED_HEARTBEAT_CAP: Duration = Duration::from_secs(10);
const DEBOUNCE_DELAY: Duration = Duration::from_millis(120);

static SHUTDOWN_FLAG: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
fn install_signal_handlers() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleCtrlHandler(
            handler_routine: Option<unsafe extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
    }

    unsafe extern "system" fn ctrl_handler(_ctrl_type: u32) -> i32 {
        SHUTDOWN_FLAG.store(true, Ordering::SeqCst);
        1
    }

    unsafe {
        SetConsoleCtrlHandler(Some(ctrl_handler), 1);
    }
}

#[cfg(unix)]
fn install_signal_handlers() {
    extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    }
    extern "C" fn handle_sig(_sig: i32) {
        SHUTDOWN_FLAG.store(true, Ordering::SeqCst);
    }
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    unsafe {
        signal(SIGINT, handle_sig);
        signal(SIGTERM, handle_sig);
    }
}

#[derive(Debug, Default)]
pub struct SidecarOpts {
    pub dry_run: bool,
    pub once: bool,
    pub client_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

fn stat_file(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

fn log(msg: &str) {
    let mut out = io::stdout();
    let _ = writeln!(out, "[discord-rpc] {}", msg);
    let _ = out.flush();
}

fn log_err(msg: &str) {
    let mut err = io::stderr();
    let _ = writeln!(err, "[discord-rpc] {}", msg);
    let _ = err.flush();
}

pub fn run_sidecar(opts: SidecarOpts) -> Result<(), String> {
    let state_dir = get_state_dir();
    let state_file = get_state_file_path(&state_dir);
    let config_file = get_config_file_path(&state_dir);
    let env_client_id = env::var("DISCORD_CLIENT_ID").ok();
    let session_start_sec = now_sec();

    let config = load_config(&state_dir, env_client_id.as_deref(), &opts.client_id);
    let state = read_state_safe(&state_file);
    let activity = build_activity(state.as_ref(), &config, session_start_sec, now_ms());

    if opts.dry_run {
        log(&format!("stateDir={}", state_dir.display()));
        log(&format!("configFile={}", config_file.display()));
        log(&format!("clientIdConfigured={}", is_valid_client_id(&config.client_id)));
        let _ = writeln!(io::stdout(), "{}", activity.to_json().to_json_pretty());
        return Ok(());
    }

    if opts.once {
        if !is_valid_client_id(&config.client_id) {
            return Err(format!(
                "Missing or invalid Discord Application Client ID. Pass --client-id, set DISCORD_CLIENT_ID, or add \"clientId\" to {}",
                config_file.display()
            ));
        }
        let mut client = DiscordIpcClient::new(&config.client_id);
        let pipe = client.connect(None)?;
        log(&format!("Connected to {}", pipe));
        client.set_activity(&activity)?;
        log(&format!("Published activity: {} | {}", activity.details, activity.state));
        client.close(false);
        return Ok(());
    }

    install_signal_handlers();
    let watcher = DirWatcher::new(&state_dir);
    log(&format!("Started (stateDir={})", state_dir.display()));

    let mut daemon = DaemonState {
        state_dir,
        state_file,
        config_file,
        env_client_id,
        cli_client_id: opts.client_id,
        session_start_sec,
        config,
        state,
        config_stamp: None,
        state_stamp: None,
        client: None,
        active_client_id: String::new(),
        last_pipe_path: None,
        last_sent_sig: String::new(),
        last_send_at: None,
        retry_delay: INITIAL_RETRY,
        next_reconnect_at: None,
        waiting_logged: false,
        missing_id_logged: false,
    };

    // Capture initial file stamps so we only re-read when files change.
    daemon.config_stamp = stat_file(&daemon.config_file);
    daemon.state_stamp = stat_file(&daemon.state_file);

    while !SHUTDOWN_FLAG.load(Ordering::SeqCst) {
        daemon.refresh_if_changed();
        daemon.step();

        if SHUTDOWN_FLAG.load(Ordering::SeqCst) {
            break;
        }

        let wait_duration = daemon.next_wait_duration();
        let fs_changed = watcher.wait(wait_duration);
        if fs_changed && !SHUTDOWN_FLAG.load(Ordering::SeqCst) {
            // Brief debounce to coalesce atomic temp-file + rename bursts.
            std::thread::sleep(DEBOUNCE_DELAY);
        }
    }

    log("Shutting down");
    if let Some(mut client) = daemon.client.take() {
        client.close(true);
    }
    Ok(())
}

struct DaemonState {
    state_dir: PathBuf,
    state_file: PathBuf,
    config_file: PathBuf,
    env_client_id: Option<String>,
    cli_client_id: String,
    session_start_sec: i64,
    config: Config,
    state: Option<StateSnapshot>,
    config_stamp: Option<FileStamp>,
    state_stamp: Option<FileStamp>,
    client: Option<DiscordIpcClient>,
    active_client_id: String,
    last_pipe_path: Option<String>,
    last_sent_sig: String,
    last_send_at: Option<Instant>,
    retry_delay: Duration,
    next_reconnect_at: Option<Instant>,
    waiting_logged: bool,
    missing_id_logged: bool,
}

impl DaemonState {
    fn refresh_if_changed(&mut self) {
        let cfg_stamp = stat_file(&self.config_file);
        if cfg_stamp != self.config_stamp {
            self.config_stamp = cfg_stamp;
            self.config = load_config(
                &self.state_dir,
                self.env_client_id.as_deref(),
                &self.cli_client_id,
            );
        }

        let st_stamp = stat_file(&self.state_file);
        if st_stamp != self.state_stamp {
            self.state_stamp = st_stamp;
            self.state = read_state_safe(&self.state_file);
        }
    }

    fn step(&mut self) {
        if !is_valid_client_id(&self.config.client_id) {
            if !self.missing_id_logged {
                self.missing_id_logged = true;
                log_err(&format!(
                    "Waiting for a valid Discord Application Client ID (15-22 digits). Set DISCORD_CLIENT_ID in the plugin setup dialog or \"clientId\" in {}.",
                    self.config_file.display()
                ));
            }
            if let Some(mut client) = self.client.take() {
                client.close(true);
                self.active_client_id.clear();
                self.last_sent_sig.clear();
            }
            return;
        }
        self.missing_id_logged = false;

        if self.client.is_some() && self.active_client_id != self.config.client_id {
            log("Discord Client ID changed — reconnecting");
            if let Some(mut client) = self.client.take() {
                client.close(true);
            }
            self.active_client_id.clear();
            self.last_sent_sig.clear();
            self.next_reconnect_at = None;
        }

        // Drain incoming PING/CLOSE and check pipe health.
        if let Some(client) = self.client.as_mut() {
            if let Err(e) = client.drain_incoming() {
                log(&format!("Disconnected from Discord IPC ({}); will reconnect", e));
                self.client = None;
                self.active_client_id.clear();
                self.last_sent_sig.clear();
                self.schedule_reconnect();
                return;
            }
        }

        if self.client.is_none() {
            if let Some(due) = self.next_reconnect_at {
                if Instant::now() < due {
                    return;
                }
            }
            self.try_connect();
            if self.client.is_none() {
                return;
            }
        }

        let activity = build_activity(
            self.state.as_ref(),
            &self.config,
            self.session_start_sec,
            now_ms(),
        );
        let sig = activity.to_json().to_json_string();
        if sig == self.last_sent_sig {
            return;
        }

        if let Some(last) = self.last_send_at {
            if last.elapsed() < MIN_UPDATE_INTERVAL {
                return;
            }
        }

        if let Some(client) = self.client.as_mut() {
            match client.set_activity(&activity) {
                Ok(()) => {
                    self.last_sent_sig = sig;
                    self.last_send_at = Some(Instant::now());
                }
                Err(e) => {
                    log_err(&format!("Failed to update activity: {}", e));
                    if !client.is_connected() {
                        self.client = None;
                        self.active_client_id.clear();
                        self.last_sent_sig.clear();
                        self.schedule_reconnect();
                    }
                }
            }
        }
    }

    fn try_connect(&mut self) {
        let mut client = DiscordIpcClient::new(&self.config.client_id);
        let mut candidates = default_candidate_pipe_paths();
        if let Some(last) = &self.last_pipe_path {
            if let Some(pos) = candidates.iter().position(|p| p == last) {
                let first = candidates.remove(pos);
                candidates.insert(0, first);
            }
        }

        match client.connect(Some(&candidates)) {
            Ok(pipe) => {
                log(&format!("Connected to Discord IPC ({})", pipe));
                self.last_pipe_path = Some(pipe);
                self.active_client_id = self.config.client_id.clone();
                self.client = Some(client);
                self.retry_delay = INITIAL_RETRY;
                self.next_reconnect_at = None;
                self.waiting_logged = false;
                self.last_sent_sig.clear();
                self.last_send_at = None; // Allow immediate initial publish.
            }
            Err(e) => {
                if !self.waiting_logged {
                    self.waiting_logged = true;
                    log(&format!("Discord client not ready ({}); retrying in background", e));
                }
                self.schedule_reconnect();
            }
        }
    }

    fn schedule_reconnect(&mut self) {
        let delay = self.retry_delay;
        self.next_reconnect_at = Some(Instant::now() + delay);
        let next_ms = ((delay.as_millis() as f64) * 1.5).round() as u64;
        self.retry_delay = Duration::from_millis(next_ms.min(MAX_RETRY.as_millis() as u64));
    }

    fn next_wait_duration(&self) -> Duration {
        let mut wait = Duration::from_secs(60);

        if let Some(due) = self.next_reconnect_at {
            let rem = due.saturating_duration_since(Instant::now());
            wait = wait.min(rem.max(Duration::from_millis(50)));
        }

        // If an activity update was rate-limited, wake as soon as the 5s window clears.
        if self.client.is_some() {
            let activity = build_activity(
                self.state.as_ref(),
                &self.config,
                self.session_start_sec,
                now_ms(),
            );
            let sig = activity.to_json().to_json_string();
            if sig != self.last_sent_sig {
                if let Some(last) = self.last_send_at {
                    let rem = MIN_UPDATE_INTERVAL.saturating_sub(last.elapsed());
                    wait = wait.min(rem.max(Duration::from_millis(50)));
                }
            }

            // Schedule exact wakeup for idleTimeoutSeconds and 4x workspace-clear transitions.
            if let Some(st) = &self.state {
                if st.updated_at > 0 {
                    let age_ms = (now_ms() - st.updated_at).max(0);
                    let idle_ms = self.config.idle_timeout_seconds * 1000;
                    if st.status == "working" && age_ms < idle_ms {
                        let rem = Duration::from_millis((idle_ms - age_ms) as u64 + 50);
                        wait = wait.min(rem);
                    } else if age_ms < idle_ms.saturating_mul(4) {
                        let rem = Duration::from_millis((idle_ms.saturating_mul(4) - age_ms) as u64 + 50);
                        wait = wait.min(rem);
                    }
                }
            }

            // Periodically check PeekNamedPipe / UDS for OP_PING or Discord close (zero disk I/O).
            wait = wait.min(CONNECTED_HEARTBEAT_CAP);
        }

        wait
    }
}
