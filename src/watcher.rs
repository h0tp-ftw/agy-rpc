use std::fs;
use std::path::Path;
use std::time::Duration;

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::time::Duration;

    type Handle = *mut c_void;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 0x0000_0001;
    const FILE_NOTIFY_CHANGE_LAST_WRITE: u32 = 0x0000_0010;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;

    #[link(name = "kernel32")]
    extern "system" {
        fn FindFirstChangeNotificationW(
            lp_path_name: *const u16,
            b_watch_subtree: i32,
            dw_notify_filter: u32,
        ) -> Handle;
        fn FindNextChangeNotification(h_change_handle: Handle) -> i32;
        fn FindCloseChangeNotification(h_change_handle: Handle) -> i32;
        fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: u32) -> u32;
    }

    pub struct DirWatcher {
        handle: Handle,
    }

    impl DirWatcher {
        pub fn new(dir: &Path) -> Option<Self> {
            let wide: Vec<u16> = dir
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let handle = unsafe {
                FindFirstChangeNotificationW(
                    wide.as_ptr(),
                    0,
                    FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                )
            };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                None
            } else {
                Some(Self { handle })
            }
        }

        /// Blocks the thread in the OS kernel until a file changes in the watched
        /// directory or `timeout` elapses. Returns `true` if a filesystem change woke it.
        pub fn wait(&self, timeout: Duration) -> bool {
            let ms = timeout.as_millis().min(u32::MAX as u128 - 1) as u32;
            let res = unsafe { WaitForSingleObject(self.handle, ms) };
            if res == WAIT_OBJECT_0 {
                // Re-arm notification handle for subsequent events.
                unsafe {
                    FindNextChangeNotification(self.handle);
                }
                true
            } else {
                false
            }
        }
    }

    impl Drop for DirWatcher {
        fn drop(&mut self) {
            if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
                unsafe {
                    FindCloseChangeNotification(self.handle);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;
    use std::time::Duration;

    pub struct DirWatcher;

    impl DirWatcher {
        pub fn new(_dir: &Path) -> Option<Self> {
            Some(Self)
        }

        pub fn wait(&self, timeout: Duration) -> bool {
            std::thread::sleep(timeout.min(Duration::from_secs(2)));
            false
        }
    }
}

pub struct DirWatcher {
    inner: Option<imp::DirWatcher>,
}

impl DirWatcher {
    pub fn new(dir: &Path) -> Self {
        let _ = fs::create_dir_all(dir);
        Self {
            inner: imp::DirWatcher::new(dir),
        }
    }

    pub fn wait(&self, timeout: Duration) -> bool {
        match &self.inner {
            Some(w) => w.wait(timeout),
            None => {
                std::thread::sleep(timeout.min(Duration::from_secs(2)));
                false
            }
        }
    }
}
