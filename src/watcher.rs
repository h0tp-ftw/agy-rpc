use std::fs;
use std::path::Path;
use std::time::Duration;

/// Reason `DirWatcher::wait` returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeReason {
    DirChanged,
    IpcWakeup,
    Timeout,
}

/// Thread-safe handle used by `state_ipc` to wake `DirWatcher::wait` immediately.
#[derive(Clone)]
pub struct Waker {
    inner: imp::WakerInner,
}

impl Waker {
    pub fn wake(&self) {
        self.inner.wake();
    }
}

/// Native cross-platform directory watcher with zero external crates.
pub struct DirWatcher {
    inner: imp::WatcherInner,
}

impl DirWatcher {
    pub fn new(dir: &Path) -> Self {
        let _ = fs::create_dir_all(dir);
        Self {
            inner: imp::WatcherInner::new(dir),
        }
    }

    pub fn waker(&self) -> Waker {
        Waker {
            inner: self.inner.waker(),
        }
    }

    /// Raw OS wake handle for async-signal-safe shutdown wakeup (Windows event / Linux eventfd).
    pub fn raw_wake_handle(&self) -> isize {
        self.inner.raw_wake_handle()
    }

    pub fn wait(&mut self, timeout: Duration) -> WakeReason {
        self.inner.wait(timeout)
    }
}

/// Signal-safe wakeup using a raw handle obtained from `DirWatcher::raw_wake_handle()`.
pub fn wake_raw_handle(handle: isize) {
    imp::wake_raw_handle(handle);
}

// ============================================================================
// Windows: FindFirstChangeNotificationW + CreateEventW + WaitForMultipleObjects
// ============================================================================

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use std::sync::Arc;

    type Handle = isize;
    type Bool = i32;
    type Dword = u32;

    const INVALID_HANDLE_VALUE: Handle = -1;
    const FILE_NOTIFY_CHANGE_FILE_NAME: Dword = 0x0000_0001;
    const FILE_NOTIFY_CHANGE_SIZE: Dword = 0x0000_0008;
    const FILE_NOTIFY_CHANGE_LAST_WRITE: Dword = 0x0000_0010;
    const WAIT_OBJECT_0: Dword = 0x0000_0000;
    const WAIT_FAILED: Dword = 0xFFFF_FFFF;

    #[link(name = "kernel32")]
    extern "system" {
        fn FindFirstChangeNotificationW(
            lp_path_name: *const u16,
            b_watch_subtree: Bool,
            dw_notify_filter: Dword,
        ) -> Handle;
        fn FindNextChangeNotification(h_change_handle: Handle) -> Bool;
        fn FindCloseChangeNotification(h_change_handle: Handle) -> Bool;
        fn CreateEventW(
            lp_event_attributes: *mut core::ffi::c_void,
            b_manual_reset: Bool,
            b_initial_state: Bool,
            lp_name: *const u16,
        ) -> Handle;
        fn SetEvent(h_event: Handle) -> Bool;
        fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: Dword) -> Dword;
        fn WaitForMultipleObjects(
            n_count: Dword,
            lp_handles: *const Handle,
            b_wait_all: Bool,
            dw_milliseconds: Dword,
        ) -> Dword;
        fn CloseHandle(h_object: Handle) -> Bool;
    }

    struct EventHandle(Handle);
    impl Drop for EventHandle {
        fn drop(&mut self) {
            if self.0 != 0 && self.0 != INVALID_HANDLE_VALUE {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    #[derive(Clone)]
    pub struct WakerInner {
        event: Option<Arc<EventHandle>>,
    }

    impl WakerInner {
        pub fn wake(&self) {
            if let Some(ev) = &self.event {
                unsafe {
                    SetEvent(ev.0);
                }
            }
        }
    }

    pub struct WatcherInner {
        dir_handle: Option<Handle>,
        event: Option<Arc<EventHandle>>,
    }

    impl WatcherInner {
        pub fn new(dir: &Path) -> Self {
            let wide: Vec<u16> = OsStr::new(dir).encode_wide().chain(Some(0)).collect();
            let dir_h = unsafe {
                FindFirstChangeNotificationW(
                    wide.as_ptr(),
                    0,
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_LAST_WRITE
                        | FILE_NOTIFY_CHANGE_SIZE,
                )
            };
            let dir_handle = if dir_h == 0 || dir_h == INVALID_HANDLE_VALUE {
                None
            } else {
                Some(dir_h)
            };

            let ev = unsafe { CreateEventW(null_mut(), 0, 0, null_mut()) };
            let event = if ev == 0 || ev == INVALID_HANDLE_VALUE {
                None
            } else {
                Some(Arc::new(EventHandle(ev)))
            };

            Self { dir_handle, event }
        }

        pub fn waker(&self) -> WakerInner {
            WakerInner {
                event: self.event.clone(),
            }
        }

        pub fn raw_wake_handle(&self) -> isize {
            self.event.as_ref().map_or(0, |ev| ev.0)
        }

        pub fn wait(&mut self, timeout: Duration) -> WakeReason {
            let ms = timeout.as_millis().min(u32::MAX as u128 - 1) as Dword;
            match (self.event.as_ref(), self.dir_handle) {
                (Some(ev), Some(dir_h)) => {
                    let handles = [ev.0, dir_h];
                    let res = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, ms) };
                    if res == WAIT_OBJECT_0 {
                        WakeReason::IpcWakeup
                    } else if res == WAIT_OBJECT_0 + 1 {
                        let ok = unsafe { FindNextChangeNotification(dir_h) };
                        if ok == 0 {
                            unsafe {
                                FindCloseChangeNotification(dir_h);
                            }
                            self.dir_handle = None;
                        }
                        WakeReason::DirChanged
                    } else if res == WAIT_FAILED {
                        std::thread::sleep(timeout.min(Duration::from_millis(250)));
                        WakeReason::Timeout
                    } else {
                        WakeReason::Timeout
                    }
                }
                (Some(ev), None) => {
                    let res = unsafe { WaitForSingleObject(ev.0, ms) };
                    if res == WAIT_OBJECT_0 {
                        WakeReason::IpcWakeup
                    } else if res == WAIT_FAILED {
                        std::thread::sleep(timeout.min(Duration::from_millis(250)));
                        WakeReason::Timeout
                    } else {
                        WakeReason::Timeout
                    }
                }
                (None, Some(dir_h)) => {
                    let res = unsafe { WaitForSingleObject(dir_h, ms) };
                    if res == WAIT_OBJECT_0 {
                        let ok = unsafe { FindNextChangeNotification(dir_h) };
                        if ok == 0 {
                            unsafe {
                                FindCloseChangeNotification(dir_h);
                            }
                            self.dir_handle = None;
                        }
                        WakeReason::DirChanged
                    } else if res == WAIT_FAILED {
                        std::thread::sleep(timeout.min(Duration::from_millis(250)));
                        WakeReason::Timeout
                    } else {
                        WakeReason::Timeout
                    }
                }
                (None, None) => {
                    std::thread::sleep(timeout.min(Duration::from_secs(2)));
                    WakeReason::Timeout
                }
            }
        }
    }

    pub fn wake_raw_handle(handle: isize) {
        if handle != 0 && handle != INVALID_HANDLE_VALUE {
            unsafe {
                SetEvent(handle);
            }
        }
    }

    impl Drop for WatcherInner {
        fn drop(&mut self) {
            if let Some(h) = self.dir_handle {
                unsafe {
                    FindCloseChangeNotification(h);
                }
            }
        }
    }
}

// ============================================================================
// Linux: inotify_init1 + eventfd + poll
// ============================================================================

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::sync::Arc;

    const IN_NONBLOCK: i32 = 0x800;
    const IN_CLOEXEC: i32 = 0x80000;
    const IN_CLOSE_WRITE: u32 = 0x8;
    const IN_MOVED_TO: u32 = 0x80;
    const IN_CREATE: u32 = 0x100;
    const IN_DELETE: u32 = 0x200;

    const EFD_NONBLOCK: i32 = 0x800;
    const EFD_CLOEXEC: i32 = 0x80000;

    const POLLIN: i16 = 0x1;
    const POLLERR: i16 = 0x8;
    const POLLHUP: i16 = 0x10;
    const POLLNVAL: i16 = 0x20;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }

    extern "C" {
        fn inotify_init1(flags: i32) -> i32;
        fn inotify_add_watch(fd: i32, pathname: *const core::ffi::c_char, mask: u32) -> i32;
        fn eventfd(initval: u32, flags: i32) -> i32;
        fn poll(fds: *mut PollFd, nfds: core::ffi::c_ulong, timeout: i32) -> i32;
        fn read(fd: i32, buf: *mut core::ffi::c_void, count: usize) -> isize;
        fn write(fd: i32, buf: *const core::ffi::c_void, count: usize) -> isize;
        fn close(fd: i32) -> i32;
    }

    struct OwnedFd(i32);
    impl Drop for OwnedFd {
        fn drop(&mut self) {
            if self.0 >= 0 {
                unsafe {
                    close(self.0);
                }
            }
        }
    }

    #[derive(Clone)]
    pub struct WakerInner {
        efd: Option<Arc<OwnedFd>>,
    }

    impl WakerInner {
        pub fn wake(&self) {
            if let Some(efd) = &self.efd {
                let one: u64 = 1;
                unsafe {
                    write(
                        efd.0,
                        (&one as *const u64).cast::<core::ffi::c_void>(),
                        std::mem::size_of::<u64>(),
                    );
                }
            }
        }
    }

    pub struct WatcherInner {
        inotify_fd: Option<OwnedFd>,
        efd: Option<Arc<OwnedFd>>,
    }

    impl WatcherInner {
        pub fn new(dir: &Path) -> Self {
            let inotify_fd = unsafe { inotify_init1(IN_NONBLOCK | IN_CLOEXEC) };
            let inotify_fd = if inotify_fd >= 0 {
                if let Ok(c_path) = CString::new(dir.as_os_str().as_bytes()) {
                    let wd = unsafe {
                        inotify_add_watch(
                            inotify_fd,
                            c_path.as_ptr(),
                            IN_CLOSE_WRITE | IN_MOVED_TO | IN_CREATE | IN_DELETE,
                        )
                    };
                    if wd >= 0 {
                        Some(OwnedFd(inotify_fd))
                    } else {
                        unsafe {
                            close(inotify_fd);
                        }
                        None
                    }
                } else {
                    unsafe {
                        close(inotify_fd);
                    }
                    None
                }
            } else {
                None
            };

            let raw_efd = unsafe { eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC) };
            let efd = if raw_efd >= 0 {
                Some(Arc::new(OwnedFd(raw_efd)))
            } else {
                None
            };

            Self { inotify_fd, efd }
        }

        pub fn waker(&self) -> WakerInner {
            WakerInner {
                efd: self.efd.clone(),
            }
        }

        pub fn raw_wake_handle(&self) -> isize {
            self.efd.as_ref().map_or(-1, |f| f.0 as isize)
        }

        pub fn wait(&mut self, timeout: Duration) -> WakeReason {
            let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
            let mut fds = [
                PollFd {
                    fd: self.efd.as_ref().map_or(-1, |f| f.0),
                    events: POLLIN,
                    revents: 0,
                },
                PollFd {
                    fd: self.inotify_fd.as_ref().map_or(-1, |f| f.0),
                    events: POLLIN,
                    revents: 0,
                },
            ];

            if fds[0].fd < 0 && fds[1].fd < 0 {
                std::thread::sleep(timeout.min(Duration::from_secs(2)));
                return WakeReason::Timeout;
            }

            let ret = unsafe { poll(fds.as_mut_ptr(), 2, ms) };
            if ret <= 0 {
                return WakeReason::Timeout;
            }

            if (fds[0].revents & POLLIN) != 0 {
                let mut val: u64 = 0;
                unsafe {
                    read(
                        fds[0].fd,
                        (&mut val as *mut u64).cast::<core::ffi::c_void>(),
                        std::mem::size_of::<u64>(),
                    );
                }
                return WakeReason::IpcWakeup;
            }

            if (fds[1].revents & POLLIN) != 0 {
                let mut scratch = [0u8; 1024];
                loop {
                    let n = unsafe {
                        read(
                            fds[1].fd,
                            scratch.as_mut_ptr().cast::<core::ffi::c_void>(),
                            scratch.len(),
                        )
                    };
                    if n <= 0 {
                        break;
                    }
                }
                return WakeReason::DirChanged;
            }

            let err_mask = POLLERR | POLLHUP | POLLNVAL;
            if (fds[0].revents & err_mask) != 0 {
                self.efd = None;
            }
            if (fds[1].revents & err_mask) != 0 {
                self.inotify_fd = None;
            }
            std::thread::sleep(timeout.min(Duration::from_millis(100)));
            WakeReason::Timeout
        }
    }

    pub fn wake_raw_handle(handle: isize) {
        if handle >= 0 {
            let one: u64 = 1;
            unsafe {
                write(
                    handle as i32,
                    (&one as *const u64).cast::<core::ffi::c_void>(),
                    std::mem::size_of::<u64>(),
                );
            }
        }
    }
}

// ============================================================================
// macOS: kqueue + EVFILT_VNODE + EVFILT_USER
// ============================================================================

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::ptr::null;
    use std::sync::Arc;

    const O_EVTONLY: i32 = 0x8000;
    const O_CLOEXEC: i32 = 0x0100_0000;
    const F_SETFD: i32 = 2;
    const FD_CLOEXEC: i32 = 1;
    const EVFILT_VNODE: i16 = -4;
    const EVFILT_USER: i16 = -10;
    const EV_ADD: u16 = 0x0001;
    const EV_ENABLE: u16 = 0x0004;
    const EV_CLEAR: u16 = 0x0020;
    const NOTE_DELETE: u32 = 0x0000_0001;
    const NOTE_WRITE: u32 = 0x0000_0002;
    const NOTE_EXTEND: u32 = 0x0000_0004;
    const NOTE_RENAME: u32 = 0x0000_0020;
    const NOTE_TRIGGER: u32 = 0x0100_0000;
    const USER_IDENT: usize = 1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KEvent {
        ident: usize,
        filter: i16,
        flags: u16,
        fflags: u32,
        data: isize,
        udata: *mut core::ffi::c_void,
    }

    #[repr(C)]
    struct TimeSpec {
        tv_sec: isize,
        tv_nsec: isize,
    }

    extern "C" {
        fn kqueue() -> i32;
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        fn open(path: *const core::ffi::c_char, oflag: i32, ...) -> i32;
        fn kevent(
            kq: i32,
            changelist: *const KEvent,
            nchanges: i32,
            eventlist: *mut KEvent,
            nevents: i32,
            timeout: *const TimeSpec,
        ) -> i32;
        fn close(fd: i32) -> i32;
    }

    struct OwnedFd(i32);
    impl Drop for OwnedFd {
        fn drop(&mut self) {
            if self.0 >= 0 {
                unsafe {
                    close(self.0);
                }
            }
        }
    }

    #[derive(Clone)]
    pub struct WakerInner {
        kq: Option<Arc<OwnedFd>>,
    }

    impl WakerInner {
        pub fn wake(&self) {
            if let Some(kq) = &self.kq {
                let trigger = KEvent {
                    ident: USER_IDENT,
                    filter: EVFILT_USER,
                    flags: 0,
                    fflags: NOTE_TRIGGER,
                    data: 0,
                    udata: std::ptr::null_mut(),
                };
                let zero = TimeSpec {
                    tv_sec: 0,
                    tv_nsec: 0,
                };
                unsafe {
                    kevent(kq.0, &trigger, 1, std::ptr::null_mut(), 0, &zero);
                }
            }
        }
    }

    pub struct WatcherInner {
        kq: Option<Arc<OwnedFd>>,
        _dir_fd: Option<OwnedFd>,
    }

    impl WatcherInner {
        pub fn new(dir: &Path) -> Self {
            let raw_kq = unsafe { kqueue() };
            if raw_kq < 0 {
                return Self {
                    kq: None,
                    _dir_fd: None,
                };
            }
            unsafe {
                fcntl(raw_kq, F_SETFD, FD_CLOEXEC);
            }
            let kq = Arc::new(OwnedFd(raw_kq));

            // Register EVFILT_USER for IPC wakeups.
            let user_ev = KEvent {
                ident: USER_IDENT,
                filter: EVFILT_USER,
                flags: EV_ADD | EV_ENABLE | EV_CLEAR,
                fflags: 0,
                data: 0,
                udata: std::ptr::null_mut(),
            };
            let reg_ok = unsafe { kevent(kq.0, &user_ev, 1, std::ptr::null_mut(), 0, null()) };
            if reg_ok < 0 {
                return Self {
                    kq: None,
                    _dir_fd: None,
                };
            }

            let dir_fd = CString::new(dir.as_os_str().as_bytes()).ok().and_then(|c| {
                let fd = unsafe { open(c.as_ptr(), O_EVTONLY | O_CLOEXEC) };
                if fd >= 0 {
                    let vnode_ev = KEvent {
                        ident: fd as usize,
                        filter: EVFILT_VNODE,
                        flags: EV_ADD | EV_ENABLE | EV_CLEAR,
                        fflags: NOTE_WRITE | NOTE_RENAME | NOTE_DELETE | NOTE_EXTEND,
                        data: 0,
                        udata: std::ptr::null_mut(),
                    };
                    let ok = unsafe { kevent(kq.0, &vnode_ev, 1, std::ptr::null_mut(), 0, null()) };
                    if ok >= 0 {
                        Some(OwnedFd(fd))
                    } else {
                        unsafe {
                            close(fd);
                        }
                        None
                    }
                } else {
                    None
                }
            });

            Self {
                kq: Some(kq),
                _dir_fd: dir_fd,
            }
        }

        pub fn waker(&self) -> WakerInner {
            WakerInner {
                kq: self.kq.clone(),
            }
        }

        pub fn raw_wake_handle(&self) -> isize {
            -1
        }

        pub fn wait(&mut self, timeout: Duration) -> WakeReason {
            let Some(kq) = &self.kq else {
                std::thread::sleep(timeout.min(Duration::from_secs(2)));
                return WakeReason::Timeout;
            };

            let ts = TimeSpec {
                tv_sec: timeout.as_secs() as isize,
                tv_nsec: timeout.subsec_nanos() as isize,
            };
            let mut events = [KEvent {
                ident: 0,
                filter: 0,
                flags: 0,
                fflags: 0,
                data: 0,
                udata: std::ptr::null_mut(),
            }; 4];

            let n = unsafe { kevent(kq.0, null(), 0, events.as_mut_ptr(), 4, &ts) };
            if n <= 0 {
                return WakeReason::Timeout;
            }
            let slice = &events[..(n as usize).min(4)];
            if slice.iter().any(|e| e.filter == EVFILT_USER) {
                WakeReason::IpcWakeup
            } else {
                WakeReason::DirChanged
            }
        }
    }

    pub fn wake_raw_handle(_handle: isize) {}
}

// ============================================================================
// Other Unix fallback
// ============================================================================

#[cfg(all(unix, not(target_os = "linux"), not(target_os = "macos")))]
mod imp {
    use super::*;

    #[derive(Clone)]
    pub struct WakerInner;
    impl WakerInner {
        pub fn wake(&self) {}
    }

    pub struct WatcherInner;
    impl WatcherInner {
        pub fn new(_dir: &Path) -> Self {
            Self
        }
        pub fn waker(&self) -> WakerInner {
            WakerInner
        }
        pub fn raw_wake_handle(&self) -> isize {
            -1
        }
        pub fn wait(&mut self, timeout: Duration) -> WakeReason {
            std::thread::sleep(timeout.min(Duration::from_secs(2)));
            WakeReason::Timeout
        }
    }

    pub fn wake_raw_handle(_handle: isize) {}
}
