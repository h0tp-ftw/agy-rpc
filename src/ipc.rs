use std::collections::BTreeMap;
#[cfg(not(windows))]
use std::env;
use std::io;
use std::time::{Duration, Instant};

use crate::activity::Activity;
use crate::json::{self, JsonValue};

pub const OP_HANDSHAKE: u32 = 0;
pub const OP_FRAME: u32 = 1;
pub const OP_CLOSE: u32 = 2;
pub const OP_PING: u32 = 3;
pub const OP_PONG: u32 = 4;

pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const PIPE_SLOTS: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct IpcFrame {
    pub opcode: u32,
    pub data: Option<JsonValue>,
    pub raw: String,
}

pub fn encode_frame(opcode: u32, payload: &str) -> Vec<u8> {
    let body = payload.as_bytes();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(body);
    frame
}

pub fn encode_json_frame(opcode: u32, payload: &JsonValue) -> Vec<u8> {
    encode_frame(opcode, &payload.to_json_string())
}

pub struct FrameDecoder {
    buf: Vec<u8>,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn push(&mut self, chunk: &[u8]) -> Vec<Result<IpcFrame, String>> {
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        let mut offset = 0;

        while self.buf.len() - offset >= 8 {
            let opcode = u32::from_le_bytes(self.buf[offset..offset + 4].try_into().unwrap());
            let length =
                u32::from_le_bytes(self.buf[offset + 4..offset + 8].try_into().unwrap()) as usize;

            if length > MAX_FRAME_BYTES {
                self.buf.clear();
                self.buf.shrink_to(0);
                out.push(Err(format!(
                    "Discord IPC frame too large: {} bytes",
                    length
                )));
                return out;
            }

            if self.buf.len() - offset < 8 + length {
                break;
            }

            let body_bytes = &self.buf[offset + 8..offset + 8 + length];
            offset += 8 + length;

            match std::str::from_utf8(body_bytes) {
                Ok(raw) => {
                    let raw_owned = raw.to_string();
                    if raw_owned.is_empty() {
                        out.push(Ok(IpcFrame {
                            opcode,
                            data: None,
                            raw: raw_owned,
                        }));
                    } else {
                        match json::parse(&raw_owned) {
                            Ok(val) => out.push(Ok(IpcFrame {
                                opcode,
                                data: Some(val),
                                raw: raw_owned,
                            })),
                            Err(e) => {
                                out.push(Err(format!("Invalid JSON in Discord IPC frame: {}", e)))
                            }
                        }
                    }
                }
                Err(e) => out.push(Err(format!("Invalid UTF-8 in Discord IPC frame: {}", e))),
            }
        }

        if offset > 0 {
            if offset == self.buf.len() {
                self.buf.clear();
                // Release oversized buffers back to the allocator.
                if self.buf.capacity() > 4096 {
                    self.buf.shrink_to(0);
                }
            } else {
                self.buf.drain(..offset);
            }
        }

        out
    }
}

pub fn get_candidate_pipe_paths(
    platform_is_windows: bool,
    env_vars: &[(&str, &str)],
) -> Vec<String> {
    let mut paths = Vec::new();
    if platform_is_windows {
        for i in 0..PIPE_SLOTS {
            paths.push(format!(r"\\.\pipe\discord-ipc-{}", i));
        }
        return paths;
    }

    let mut bases: Vec<String> = Vec::new();
    for key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some((_, val)) = env_vars.iter().find(|(k, _)| *k == key) {
            let trimmed = val.trim().trim_end_matches('/');
            if !trimmed.is_empty() && !bases.iter().any(|b| b == trimmed) {
                bases.push(trimmed.to_string());
            }
        }
    }
    if !bases.iter().any(|b| b == "/tmp") {
        bases.push("/tmp".into());
    }

    let subdirs = [
        "",
        "app/com.discordapp.Discord",
        "app/dev.vencord.Vesktop",
        "snap.discord",
    ];

    for base in &bases {
        for sub in subdirs {
            let dir = if sub.is_empty() {
                base.clone()
            } else {
                format!("{}/{}", base, sub)
            };
            for i in 0..PIPE_SLOTS {
                paths.push(format!("{}/discord-ipc-{}", dir, i));
            }
        }
    }
    paths
}

pub fn default_candidate_pipe_paths() -> Vec<String> {
    #[cfg(windows)]
    {
        get_candidate_pipe_paths(true, &[])
    }
    #[cfg(not(windows))]
    {
        let keys = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"];
        let owned: Vec<(String, String)> = keys
            .iter()
            .filter_map(|k| env::var(k).ok().map(|v| ((*k).to_string(), v)))
            .collect();
        let refs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        get_candidate_pipe_paths(false, &refs)
    }
}

#[cfg(windows)]
mod platform_pipe {
    use std::ffi::c_void;
    use std::fs::{File, OpenOptions};
    use std::io::{self, Read, Write};
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    extern "system" {
        fn PeekNamedPipe(
            h_named_pipe: *mut c_void,
            lp_buffer: *mut c_void,
            n_buffer_size: u32,
            lp_bytes_read: *mut u32,
            lp_total_bytes_avail: *mut u32,
            lp_bytes_left_this_message: *mut u32,
        ) -> i32;
    }

    pub struct PipeStream {
        file: File,
    }

    impl PipeStream {
        pub fn connect(path: &str) -> io::Result<Self> {
            let file = OpenOptions::new().read(true).write(true).open(path)?;
            Ok(Self { file })
        }

        pub fn bytes_available(&self) -> io::Result<usize> {
            let mut avail: u32 = 0;
            let ok = unsafe {
                PeekNamedPipe(
                    self.file.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut avail,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(avail as usize)
            }
        }

        pub fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
            self.file.write_all(buf)?;
            self.file.flush()
        }

        pub fn read_available(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let avail = self.bytes_available()?;
            if avail == 0 {
                return Ok(0);
            }
            let to_read = avail.min(buf.len());
            self.file.read(&mut buf[..to_read])
        }
    }
}

#[cfg(unix)]
mod platform_pipe {
    use std::io::{self, Read, Write};
    use std::os::unix::net::UnixStream;

    pub struct PipeStream {
        stream: UnixStream,
    }

    impl PipeStream {
        pub fn connect(path: &str) -> io::Result<Self> {
            let stream = UnixStream::connect(path)?;
            stream.set_nonblocking(true)?;
            Ok(Self { stream })
        }

        pub fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
            self.stream.set_nonblocking(false)?;
            let res = self.stream.write_all(buf).and_then(|_| self.stream.flush());
            let _ = self.stream.set_nonblocking(true);
            res
        }

        pub fn read_available(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.stream.read(buf) {
                Ok(0) => Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Discord IPC closed",
                )),
                Ok(n) => Ok(n),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(0),
                Err(e) => Err(e),
            }
        }
    }
}

use platform_pipe::PipeStream;

pub struct DiscordIpcClient {
    client_id: String,
    stream: Option<PipeStream>,
    pipe_path: String,
    decoder: FrameDecoder,
    seq: u64,
    handshake_timeout: Duration,
    request_timeout: Duration,
}

impl DiscordIpcClient {
    pub fn new(client_id: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into().trim().to_string(),
            stream: None,
            pipe_path: String::new(),
            decoder: FrameDecoder::new(),
            seq: 0,
            handshake_timeout: Duration::from_secs(5),
            request_timeout: Duration::from_secs(5),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.stream.is_some()
    }

    pub fn connect(&mut self, preferred_paths: Option<&[String]>) -> Result<String, String> {
        if self.client_id.is_empty() {
            return Err("Missing Discord clientId".into());
        }
        if self.stream.is_some() {
            return Ok(self.pipe_path.clone());
        }

        let candidates = match preferred_paths {
            Some(p) => p.to_vec(),
            None => default_candidate_pipe_paths(),
        };

        let mut last_err: Option<io::Error> = None;
        let mut connected_stream = None;
        let mut active_pipe = String::new();

        for candidate in candidates {
            match PipeStream::connect(&candidate) {
                Ok(s) => {
                    connected_stream = Some(s);
                    active_pipe = candidate;
                    break;
                }
                Err(e) => last_err = Some(e),
            }
        }

        let stream = connected_stream.ok_or_else(|| {
            last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "No Discord IPC pipe found".into())
        })?;

        self.stream = Some(stream);
        self.pipe_path = active_pipe.clone();
        self.decoder = FrameDecoder::new();

        if let Err(e) = self.handshake() {
            self.disconnect();
            return Err(e);
        }

        Ok(active_pipe)
    }

    fn write_frame(&mut self, opcode: u32, payload: &JsonValue) -> Result<(), String> {
        let frame = encode_json_frame(opcode, payload);
        let Some(stream) = self.stream.as_mut() else {
            return Err("Discord IPC socket is not open".into());
        };
        if let Err(e) = stream.write_all(&frame) {
            self.disconnect();
            return Err(e.to_string());
        }
        Ok(())
    }

    fn write_raw_frame(&mut self, opcode: u32, raw: &str) -> Result<(), String> {
        let frame = encode_frame(opcode, raw);
        let Some(stream) = self.stream.as_mut() else {
            return Err("Discord IPC socket is not open".into());
        };
        if let Err(e) = stream.write_all(&frame) {
            self.disconnect();
            return Err(e.to_string());
        }
        Ok(())
    }

    fn handshake(&mut self) -> Result<(), String> {
        let mut payload = BTreeMap::new();
        payload.insert("v".into(), JsonValue::Number(1.0));
        payload.insert(
            "client_id".into(),
            JsonValue::String(self.client_id.clone()),
        );
        self.write_frame(OP_HANDSHAKE, &JsonValue::Object(payload))?;

        let deadline = Instant::now() + self.handshake_timeout;
        let mut buf = [0u8; 4096];
        let mut poll_ms = 2u64;

        loop {
            if Instant::now() >= deadline {
                return Err("Timed out waiting for Discord IPC READY".into());
            }
            let frames = self.poll_frames(&mut buf)?;
            let mut ready = false;
            for frame in frames {
                match frame.opcode {
                    OP_PING => {
                        let _ = self.write_raw_frame(OP_PONG, &frame.raw);
                    }
                    OP_CLOSE => {
                        let msg = frame
                            .data
                            .as_ref()
                            .and_then(|d| d.get("message"))
                            .and_then(JsonValue::as_str)
                            .unwrap_or("Discord closed the IPC connection");
                        self.disconnect();
                        return Err(msg.to_string());
                    }
                    OP_FRAME => {
                        let evt = frame
                            .data
                            .as_ref()
                            .and_then(|d| d.get("evt"))
                            .and_then(JsonValue::as_str);
                        if evt == Some("READY") {
                            ready = true;
                        } else if evt == Some("ERROR") {
                            let msg = frame
                                .data
                                .as_ref()
                                .and_then(|d| d.get("data"))
                                .and_then(|d| d.get("message"))
                                .and_then(JsonValue::as_str)
                                .unwrap_or("Discord IPC error");
                            return Err(msg.to_string());
                        }
                    }
                    _ => {}
                }
            }
            if ready {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(poll_ms));
            poll_ms = (poll_ms * 2).min(20);
        }
    }

    fn poll_frames(&mut self, buf: &mut [u8]) -> Result<Vec<IpcFrame>, String> {
        let Some(stream) = self.stream.as_mut() else {
            return Err("Discord IPC client is not connected".into());
        };
        let n = match stream.read_available(buf) {
            Ok(n) => n,
            Err(e) => {
                self.disconnect();
                return Err(e.to_string());
            }
        };
        if n == 0 {
            return Ok(Vec::new());
        }
        let mut ok_frames = Vec::new();
        for res in self.decoder.push(&buf[..n]) {
            match res {
                Ok(f) => ok_frames.push(f),
                Err(e) => return Err(e),
            }
        }
        Ok(ok_frames)
    }

    /// Non-blocking check for incoming frames (`OP_PING`, `OP_CLOSE`) and broken pipe detection.
    pub fn drain_incoming(&mut self) -> Result<(), String> {
        if self.stream.is_none() {
            return Ok(());
        }
        let mut buf = [0u8; 2048];
        let frames = self.poll_frames(&mut buf)?;
        for frame in frames {
            match frame.opcode {
                OP_PING => {
                    self.write_raw_frame(OP_PONG, &frame.raw)?;
                }
                OP_CLOSE => {
                    let msg = frame
                        .data
                        .as_ref()
                        .and_then(|d| d.get("message"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("Discord closed the IPC connection");
                    self.disconnect();
                    return Err(msg.to_string());
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn wait_for_nonce(&mut self, cmd: &str, nonce: &str) -> Result<JsonValue, String> {
        let deadline = Instant::now() + self.request_timeout;
        let mut buf = [0u8; 4096];
        let mut poll_ms = 1u64;

        loop {
            if Instant::now() >= deadline {
                return Err(format!("Timed out waiting for {} response", cmd));
            }
            let frames = self.poll_frames(&mut buf)?;
            let mut matched: Option<Result<JsonValue, String>> = None;
            for frame in frames {
                match frame.opcode {
                    OP_PING => {
                        let _ = self.write_raw_frame(OP_PONG, &frame.raw);
                    }
                    OP_CLOSE => {
                        let msg = frame
                            .data
                            .as_ref()
                            .and_then(|d| d.get("message"))
                            .and_then(JsonValue::as_str)
                            .unwrap_or("Discord closed the IPC connection");
                        self.disconnect();
                        return Err(msg.to_string());
                    }
                    OP_FRAME => {
                        if let Some(data) = frame.data {
                            let resp_nonce = data.get("nonce").and_then(JsonValue::as_str);
                            if resp_nonce == Some(nonce) {
                                if data.get("evt").and_then(JsonValue::as_str) == Some("ERROR") {
                                    let msg = data
                                        .get("data")
                                        .and_then(|d| d.get("message"))
                                        .and_then(JsonValue::as_str)
                                        .unwrap_or("Discord RPC command failed");
                                    matched = Some(Err(msg.to_string()));
                                } else {
                                    matched = Some(Ok(data));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(res) = matched {
                return res;
            }
            std::thread::sleep(Duration::from_millis(poll_ms));
            poll_ms = (poll_ms * 2).min(10);
        }
    }

    pub fn request(&mut self, cmd: &str, args: JsonValue) -> Result<JsonValue, String> {
        if self.stream.is_none() {
            return Err("Discord IPC client is not connected".into());
        }
        self.seq += 1;
        let nonce = self.seq.to_string();

        let mut req = BTreeMap::new();
        req.insert("cmd".into(), JsonValue::String(cmd.to_string()));
        req.insert("args".into(), args);
        req.insert("nonce".into(), JsonValue::String(nonce.clone()));
        self.write_frame(OP_FRAME, &JsonValue::Object(req))?;
        self.wait_for_nonce(cmd, &nonce)
    }

    pub fn set_activity(&mut self, activity: &Activity) -> Result<(), String> {
        if self.stream.is_none() {
            return Err("Discord IPC client is not connected".into());
        }
        self.seq += 1;
        let nonce = self.seq.to_string();
        let mut raw = String::with_capacity(256);
        raw.push_str("{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":");
        raw.push_str(&std::process::id().to_string());
        raw.push_str(",\"activity\":");
        activity.write_json(&mut raw);
        raw.push_str("},\"nonce\":\"");
        raw.push_str(&nonce);
        raw.push_str("\"}");
        self.write_raw_frame(OP_FRAME, &raw)?;
        self.wait_for_nonce("SET_ACTIVITY", &nonce).map(|_| ())
    }

    pub fn clear_activity(&mut self) -> Result<(), String> {
        let mut args = BTreeMap::new();
        args.insert("pid".into(), JsonValue::Number(std::process::id() as f64));
        self.request("SET_ACTIVITY", JsonValue::Object(args))
            .map(|_| ())
    }

    pub fn close(&mut self, clear: bool) {
        if self.stream.is_some() {
            if clear {
                let prev_timeout = self.request_timeout;
                self.request_timeout = Duration::from_millis(400);
                let _ = self.clear_activity();
                self.request_timeout = prev_timeout;
            }
            let mut payload = BTreeMap::new();
            payload.insert("v".into(), JsonValue::Number(1.0));
            payload.insert(
                "client_id".into(),
                JsonValue::String(self.client_id.clone()),
            );
            let _ = self.write_frame(OP_CLOSE, &JsonValue::Object(payload));
        }
        self.disconnect();
    }

    pub fn disconnect(&mut self) {
        self.stream = None;
        self.decoder = FrameDecoder::new();
    }
}
