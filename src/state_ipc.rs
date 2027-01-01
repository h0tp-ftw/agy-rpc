use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

/// Maximum serialized IPC frame size (including trailing '\n').
pub const MAX_IPC_PAYLOAD: usize = 4096;

/// Short client connect/write timeout so hooks never stall.
const CLIENT_TIMEOUT_MS: u64 = 50;

/// Server handle for receiving direct hook -> sidecar StateSnapshot payloads.
pub struct StateIpcServer {
    latest: Arc<Mutex<Option<String>>>,
    shutdown: Arc<AtomicBool>,
    #[cfg(windows)]
    endpoint: String,
    #[cfg(unix)]
    endpoint: std::path::PathBuf,
    thread: Option<JoinHandle<()>>,
}

impl StateIpcServer {
    /// Start the IPC listener thread.
    ///
    /// `on_snapshot` is invoked on the listener thread immediately after storing
    /// a newly received snapshot (typically `watcher.waker().wake()`).
    pub fn start(
        state_dir: &Path,
        external_shutdown: Option<Arc<AtomicBool>>,
        on_snapshot: Arc<dyn Fn() + Send + Sync>,
    ) -> io::Result<Self> {
        let latest = Arc::new(Mutex::new(None));
        let shutdown = external_shutdown.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));

        #[cfg(windows)]
        {
            let endpoint = pipe_name_for_state_dir(state_dir);
            let pipe_handle = win::create_inbound_pipe(&endpoint)?;
            let thread_latest = Arc::clone(&latest);
            let thread_shutdown = Arc::clone(&shutdown);
            let thread_cb = Arc::clone(&on_snapshot);

            let thread = thread::Builder::new()
                .name("agy-state-ipc".into())
                .spawn(move || {
                    win::server_loop(pipe_handle, thread_latest, thread_shutdown, thread_cb);
                })?;

            Ok(Self {
                latest,
                shutdown,
                endpoint,
                thread: Some(thread),
            })
        }

        #[cfg(unix)]
        {
            let endpoint = socket_path_for_state_dir(state_dir)?;
            let listener = unix::bind_listener(&endpoint)?;
            let thread_latest = Arc::clone(&latest);
            let thread_shutdown = Arc::clone(&shutdown);
            let thread_cb = Arc::clone(&on_snapshot);

            let thread = thread::Builder::new()
                .name("agy-state-ipc".into())
                .spawn(move || {
                    unix::server_loop(listener, thread_latest, thread_shutdown, thread_cb);
                })?;

            Ok(Self {
                latest,
                shutdown,
                endpoint,
                thread: Some(thread),
            })
        }
    }

    /// Take the most recent snapshot received over IPC, if any.
    pub fn take_latest(&self) -> Option<String> {
        match self.latest.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        }
    }

    /// Stop the listener thread promptly and clean up resources.
    pub fn shutdown(&mut self) {
        self.shutdown.store(true, Ordering::Release);

        #[cfg(windows)]
        {
            win::wake_server(&self.endpoint);
        }

        #[cfg(unix)]
        {
            let _ = std::os::unix::net::UnixStream::connect(&self.endpoint);
        }

        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }

        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&self.endpoint);
        }
    }
}

impl Drop for StateIpcServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Send a single compact JSON `StateSnapshot` (<= 4 KB) to the running sidecar.
///
/// Appends `\n` if not already present. Returns `Err` if the sidecar is not
/// listening, times out, or the payload exceeds `MAX_IPC_PAYLOAD`, signaling
/// the hook to fall back silently to atomic `state.json` write.
pub fn send_snapshot(state_dir: &Path, json_line: &str) -> io::Result<()> {
    let trimmed = json_line.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() || trimmed.len() + 1 > MAX_IPC_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ipc payload empty or exceeds 4 KB",
        ));
    }

    let mut frame = Vec::with_capacity(trimmed.len() + 1);
    frame.extend_from_slice(trimmed.as_bytes());
    frame.push(b'\n');

    #[cfg(windows)]
    {
        let pipe_name = pipe_name_for_state_dir(state_dir);
        win::send_frame(&pipe_name, &frame)
    }

    #[cfg(unix)]
    {
        let sock_path = socket_path_for_state_dir(state_dir)?;
        unix::send_frame(&sock_path, &frame)
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn pipe_name_for_state_dir(state_dir: &Path) -> String {
    let canonical = std::fs::canonicalize(state_dir).unwrap_or_else(|_| state_dir.to_path_buf());
    let raw = canonical.to_string_lossy();
    let norm = raw
        .strip_prefix(r"\\?\")
        .unwrap_or(&raw)
        .to_ascii_lowercase();
    format!(r"\\.\pipe\agy-rpc-state-{:016x}", fnv1a_64(norm.as_bytes()))
}

#[cfg(unix)]
pub fn socket_path_for_state_dir(state_dir: &Path) -> io::Result<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let path = state_dir.join("state.sock");
    #[cfg(target_os = "macos")]
    const MAX_SUN_PATH: usize = 103;
    #[cfg(not(target_os = "macos"))]
    const MAX_SUN_PATH: usize = 107;

    if path.as_os_str().as_bytes().len() > MAX_SUN_PATH {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "state_dir socket path exceeds sun_path limit",
        ));
    }
    Ok(path)
}

fn store_snapshot(latest: &Mutex<Option<String>>, raw: &[u8]) -> bool {
    let slice = match raw.iter().position(|&b| b == b'\n') {
        Some(pos) => &raw[..pos],
        None => raw,
    };
    let slice = slice.strip_suffix(b"\r").unwrap_or(slice);
    if slice.is_empty() {
        return false;
    }
    let Ok(text) = std::str::from_utf8(slice) else {
        return false;
    };
    if text.trim().is_empty() {
        return false;
    }
    match latest.lock() {
        Ok(mut guard) => *guard = Some(text.to_owned()),
        Err(poisoned) => *poisoned.into_inner() = Some(text.to_owned()),
    }
    true
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::time::Duration;

    pub fn bind_listener(path: &Path) -> io::Result<UnixListener> {
        use std::os::unix::fs::PermissionsExt;
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        Ok(listener)
    }

    pub fn server_loop(
        listener: UnixListener,
        latest: Arc<Mutex<Option<String>>>,
        shutdown: Arc<AtomicBool>,
        on_snapshot: Arc<dyn Fn() + Send + Sync>,
    ) {
        let mut buf = [0u8; MAX_IPC_PAYLOAD];
        while !shutdown.load(Ordering::Acquire) {
            let (mut stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(_) => {
                    if shutdown.load(Ordering::Acquire) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
            };

            if shutdown.load(Ordering::Acquire) {
                break;
            }

            let _ = stream.set_read_timeout(Some(Duration::from_millis(CLIENT_TIMEOUT_MS)));
            let mut total = 0usize;
            while total < buf.len() {
                match stream.read(&mut buf[total..]) {
                    Ok(0) => break,
                    Ok(n) => {
                        total += n;
                        if buf[..total].contains(&b'\n') {
                            break;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }

            if total > 0 && store_snapshot(&latest, &buf[..total]) {
                on_snapshot();
            }
        }
    }

    pub fn send_frame(path: &Path, frame: &[u8]) -> io::Result<()> {
        let mut stream = UnixStream::connect(path)?;
        stream.set_write_timeout(Some(Duration::from_millis(CLIENT_TIMEOUT_MS)))?;
        stream.write_all(frame)?;
        Ok(())
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;

    type Handle = isize;
    type Bool = i32;
    type Dword = u32;

    const INVALID_HANDLE_VALUE: Handle = -1;
    const PIPE_ACCESS_INBOUND: Dword = 0x0000_0001;
    const FILE_FLAG_FIRST_PIPE_INSTANCE: Dword = 0x0008_0000;
    const PIPE_TYPE_BYTE: Dword = 0x0000_0000;
    const PIPE_READMODE_BYTE: Dword = 0x0000_0000;
    const PIPE_WAIT: Dword = 0x0000_0000;
    const PIPE_REJECT_REMOTE_CLIENTS: Dword = 0x0000_0008;
    const GENERIC_WRITE: Dword = 0x4000_0000;
    const OPEN_EXISTING: Dword = 3;
    const ERROR_PIPE_BUSY: Dword = 231;
    const ERROR_NO_DATA: Dword = 232;
    const ERROR_PIPE_CONNECTED: Dword = 535;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateNamedPipeW(
            lp_name: *const u16,
            dw_open_mode: Dword,
            dw_pipe_mode: Dword,
            n_max_instances: Dword,
            n_out_buffer_size: Dword,
            n_in_buffer_size: Dword,
            n_default_time_out: Dword,
            lp_security_attributes: *mut core::ffi::c_void,
        ) -> Handle;
        fn ConnectNamedPipe(h_named_pipe: Handle, lp_overlapped: *mut core::ffi::c_void) -> Bool;
        fn DisconnectNamedPipe(h_named_pipe: Handle) -> Bool;
        fn WaitNamedPipeW(lp_named_pipe_name: *const u16, n_time_out: Dword) -> Bool;
        fn PeekNamedPipe(
            h_named_pipe: *mut core::ffi::c_void,
            lp_buffer: *mut core::ffi::c_void,
            n_buffer_size: Dword,
            lp_bytes_read: *mut Dword,
            lp_total_bytes_avail: *mut Dword,
            lp_bytes_left_this_message: *mut Dword,
        ) -> Bool;
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: Dword,
            dw_share_mode: Dword,
            lp_security_attributes: *mut core::ffi::c_void,
            dw_creation_disposition: Dword,
            dw_flags_and_attributes: Dword,
            h_template_file: Handle,
        ) -> Handle;
        fn ReadFile(
            h_file: Handle,
            lp_buffer: *mut u8,
            n_number_of_bytes_to_read: Dword,
            lp_number_of_bytes_read: *mut Dword,
            lp_overlapped: *mut core::ffi::c_void,
        ) -> Bool;
        fn WriteFile(
            h_file: Handle,
            lp_buffer: *const u8,
            n_number_of_bytes_to_write: Dword,
            lp_number_of_bytes_written: *mut Dword,
            lp_overlapped: *mut core::ffi::c_void,
        ) -> Bool;
        fn CloseHandle(h_object: Handle) -> Bool;
        fn GetLastError() -> Dword;
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub struct PipeHandle(Handle);

    impl Drop for PipeHandle {
        fn drop(&mut self) {
            if self.0 != 0 && self.0 != INVALID_HANDLE_VALUE {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    pub fn create_inbound_pipe(name: &str) -> io::Result<PipeHandle> {
        let wide = to_wide_null(name);
        let h = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                MAX_IPC_PAYLOAD as Dword,
                CLIENT_TIMEOUT_MS as Dword,
                null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(PipeHandle(h))
    }

    pub fn server_loop(
        pipe: PipeHandle,
        latest: Arc<Mutex<Option<String>>>,
        shutdown: Arc<AtomicBool>,
        on_snapshot: Arc<dyn Fn() + Send + Sync>,
    ) {
        let mut buf = [0u8; MAX_IPC_PAYLOAD];
        while !shutdown.load(Ordering::Acquire) {
            let ok = unsafe { ConnectNamedPipe(pipe.0, null_mut()) };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                if err != ERROR_PIPE_CONNECTED && err != ERROR_NO_DATA {
                    unsafe {
                        DisconnectNamedPipe(pipe.0);
                    }
                    if shutdown.load(Ordering::Acquire) {
                        break;
                    }
                    continue;
                }
            }

            if shutdown.load(Ordering::Acquire) {
                unsafe {
                    DisconnectNamedPipe(pipe.0);
                }
                break;
            }

            // Bounded non-blocking peek before ReadFile so a stalled client can never
            // block the server thread or deadlock shutdown.
            let read_deadline =
                std::time::Instant::now() + std::time::Duration::from_millis(CLIENT_TIMEOUT_MS);
            let mut total = 0usize;
            while total < buf.len() && !shutdown.load(Ordering::Acquire) {
                let mut avail: Dword = 0;
                let peek_ok = unsafe {
                    PeekNamedPipe(
                        pipe.0 as *mut core::ffi::c_void,
                        null_mut(),
                        0,
                        null_mut(),
                        &mut avail,
                        null_mut(),
                    )
                };
                if peek_ok == 0 {
                    break;
                }
                if avail == 0 {
                    if std::time::Instant::now() >= read_deadline {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    continue;
                }
                let to_read = (avail as usize).min(buf.len() - total) as Dword;
                let mut read: Dword = 0;
                let ok = unsafe {
                    ReadFile(
                        pipe.0,
                        buf.as_mut_ptr().add(total),
                        to_read,
                        &mut read,
                        null_mut(),
                    )
                };
                if ok == 0 || read == 0 {
                    break;
                }
                total += read as usize;
                if buf[..total].contains(&b'\n') {
                    break;
                }
            }

            unsafe {
                DisconnectNamedPipe(pipe.0);
            }

            if total > 0 && store_snapshot(&latest, &buf[..total]) {
                on_snapshot();
            }
        }
    }

    pub fn wake_server(name: &str) {
        let wide = to_wide_null(name);
        let h = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_WRITE,
                0,
                null_mut(),
                OPEN_EXISTING,
                0,
                0,
            )
        };
        if h != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(h);
            }
        }
    }

    pub fn send_frame(name: &str, frame: &[u8]) -> io::Result<()> {
        use std::time::{Duration, Instant};

        let wide = to_wide_null(name);
        let deadline = Instant::now() + Duration::from_millis(CLIENT_TIMEOUT_MS);
        let h = loop {
            let h = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_WRITE,
                    0,
                    null_mut(),
                    OPEN_EXISTING,
                    0,
                    0,
                )
            };
            if h != INVALID_HANDLE_VALUE {
                break h;
            }
            let err = unsafe { GetLastError() };
            if err != ERROR_PIPE_BUSY {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(io::Error::from_raw_os_error(ERROR_PIPE_BUSY as i32));
            }
            let rem_ms = deadline
                .saturating_duration_since(now)
                .as_millis()
                .clamp(1, CLIENT_TIMEOUT_MS as u128) as Dword;
            let waited = unsafe { WaitNamedPipeW(wide.as_ptr(), rem_ms) };
            if waited == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        };

        let _guard = PipeHandle(h);
        let mut written_total = 0usize;
        while written_total < frame.len() {
            let mut written: Dword = 0;
            let ok = unsafe {
                WriteFile(
                    h,
                    frame.as_ptr().add(written_total),
                    (frame.len() - written_total) as Dword,
                    &mut written,
                    null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            if written == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "short write to named pipe",
                ));
            }
            written_total += written as usize;
        }
        Ok(())
    }
}
