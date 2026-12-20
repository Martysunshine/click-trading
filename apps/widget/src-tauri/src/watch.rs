//! The plug-in helper (`click-widget.exe --watch`).
//!
//! Click Widget notices the clicker only while it runs. So that plugging the clicker in always
//! brings it up, even after Quit, a second copy of the same program runs as a helper: no window,
//! no web view, a few megabytes. It starts when the user signs in, waits for the pad's HID
//! interfaces to appear, and opens Click Widget when they do and Click Widget is not running.
//! At sign-in it also opens Click Widget (in the tray) when the pad is already connected.
//!
//! The "Open when the clicker is plugged in" setting adds or removes it: a startup entry plus a
//! helper started right away. Windows does not record every plug-in anywhere a scheduled task
//! could react to, so something of ours has to be listening.
//!
//! macOS and Linux have this built in and need no resident helper: launchd can start a launch
//! agent when a matching USB device appears, and a udev rule can start a systemd user unit.
//! Those platforms get that route once the apps are built for them.

use std::path::Path;

/// Run as the plug-in helper instead of the widget.
pub const WATCH_ARG: &str = "--watch";
/// Started by the helper because the clicker was plugged in.
pub const PLUGGED_ARG: &str = "--plugged";
/// Started at sign-in or by Click Trading: stay in the tray.
pub const MINIMIZED_ARG: &str = "--minimized";

/// Name of the helper's startup entry, as Task Manager shows it under Startup apps.
pub const RUN_VALUE: &str = "Click Widget helper";

/// Why this copy of Click Widget was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// Opened by the user (Start menu, double-click): show the panel.
    Manual,
    /// Started at sign-in or by Click Trading: stay in the tray.
    Minimized,
    /// Started by the helper because the clicker was plugged in.
    Plugged,
}

impl Launch {
    pub fn from_args<S: AsRef<str>>(args: &[S]) -> Self {
        let has = |flag: &str| args.iter().any(|a| a.as_ref() == flag);
        if has(PLUGGED_ARG) {
            Launch::Plugged
        } else if has(MINIMIZED_ARG) {
            Launch::Minimized
        } else {
            Launch::Manual
        }
    }
}

/// Does a device-interface path (`\\?\HID#VID_8089&PID_000C&MI_01&Col01#...`) belong to a clicker?
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_pad_interface(link: &str) -> bool {
    let needle = format!(
        "VID_{:04X}&PID_{:04X}",
        clicker::VENDOR_ID,
        clicker::PRODUCT_ID
    );
    link.to_ascii_uppercase().contains(&needle)
}

/// The helper's startup command: the program, quoted, then `--watch`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" {WATCH_ARG}", exe.display())
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::time::{Duration, Instant};

    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Register_Notification, CM_Unregister_Notification, CM_NOTIFY_ACTION,
        CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
        CM_NOTIFY_FILTER_0_0, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CR_SUCCESS, HCMNOTIFICATION,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, ResetEvent, SetEvent,
        WaitForMultipleObjects, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE,
    };

    use super::{is_pad_interface, run_command, MINIMIZED_ARG, PLUGGED_ARG, RUN_VALUE, WATCH_ARG};

    /// Held by Click Widget for as long as it runs.
    const WIDGET_MUTEX: &str = r"Local\ClickWidget.Running";
    /// Held by the helper; a second helper sees it and leaves.
    const HELPER_MUTEX: &str = r"Local\ClickWidget.Helper";
    /// Set by Click Widget to make the helper exit (the setting was turned off).
    const HELPER_STOP: &str = r"Local\ClickWidget.HelperStop";
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const GUID_DEVINTERFACE_HID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
    const SYNCHRONIZE: u32 = 0x0010_0000;
    /// Time for all of the pad's interfaces to arrive before Click Widget is started.
    const SETTLE_MS: u32 = 1500;
    /// How often to look for the pad if Windows will not deliver arrival notices.
    const POLL_MS: u32 = 3000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn log_path() -> PathBuf {
        crate::config::data_dir().join("helper.log")
    }

    /// One line in `%APPDATA%\click-trading\helper.log`.
    fn log(msg: &str) {
        let _ = std::fs::create_dir_all(crate::config::data_dir());
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path())
        {
            let _ = writeln!(
                f,
                "{} {msg}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
            );
        }
    }

    /// Start a fresh log once the old one passes 64 KB.
    fn trim_log() {
        let p = log_path();
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > 64 * 1024) {
            let _ = std::fs::remove_file(&p);
        }
    }

    /// Is a named mutex held by some process in this session?
    fn exists(name: &str) -> bool {
        let name = wide(name);
        // SAFETY: a valid NUL-terminated name; the handle is closed straight away.
        unsafe {
            let h = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
            if h.is_null() {
                return false;
            }
            CloseHandle(h);
        }
        true
    }

    /// Create or open a named mutex. `true` if it was new. The handle is kept until the process
    /// ends (Windows drops it then), unless it already existed and `keep_existing` is false.
    fn hold_mutex(name: &str, keep_existing: bool) -> bool {
        let name = wide(name);
        // SAFETY: a valid NUL-terminated name; GetLastError is read right after the call.
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if h.is_null() {
                return false;
            }
            let fresh = GetLastError() != ERROR_ALREADY_EXISTS;
            if !fresh && !keep_existing {
                CloseHandle(h);
            }
            fresh
        }
    }

    /// Lets the helper see that Click Widget is running. Called once, first thing.
    pub fn mark_widget_running() {
        hold_mutex(WIDGET_MUTEX, true);
    }

    fn read_run_value() -> Option<String> {
        let (key, name) = (wide(RUN_KEY), wide(RUN_VALUE));
        let mut buf = vec![0u16; 2048];
        let mut bytes = (buf.len() * 2) as u32;
        // SAFETY: `buf` and `bytes` describe the same memory.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if rc != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }

    fn write_run_value(value: &str) -> bool {
        let (key, name, data) = (wide(RUN_KEY), wide(RUN_VALUE), wide(value));
        // SAFETY: `data` is a NUL-terminated UTF-16 string of the length given, in bytes.
        let rc = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        rc == 0
    }

    fn delete_run_value() {
        let (key, name) = (wide(RUN_KEY), wide(RUN_VALUE));
        // SAFETY: valid NUL-terminated strings; a missing value is not an error worth reporting.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
    }

    fn open_stop_event(access: u32) -> HANDLE {
        let name = wide(HELPER_STOP);
        // SAFETY: a valid NUL-terminated name.
        unsafe { OpenEventW(access, 0, name.as_ptr()) }
    }

    /// Tell a running helper to exit.
    fn signal_stop() {
        let h = open_stop_event(EVENT_MODIFY_STATE);
        if !h.is_null() {
            // SAFETY: `h` is a valid event handle, closed after use.
            unsafe {
                SetEvent(h);
                CloseHandle(h);
            }
        }
    }

    /// Has a running helper been told to exit but not gone yet?
    fn stop_pending() -> bool {
        let h = open_stop_event(SYNCHRONIZE);
        if h.is_null() {
            return false;
        }
        // SAFETY: `h` is a valid event handle, closed after use.
        unsafe {
            let set = WaitForSingleObject(h, 0) == WAIT_OBJECT_0;
            CloseHandle(h);
            set
        }
    }

    /// Start `exe arg` on its own: no console, not tied to whatever started us.
    fn spawn(exe: &Path, arg: &str) -> std::io::Result<()> {
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        let mut cmd = Command::new(exe);
        cmd.arg(arg)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
        // Outlive the job that started us (a terminal's, say); some jobs forbid that.
        cmd.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB)
            .spawn()
            .or_else(|_| cmd.creation_flags(flags).spawn())
            .map(drop)
    }

    /// Turn the helper on or off for this user: its startup entry, and a helper running now.
    pub fn apply(on: bool) {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        if !on {
            delete_run_value();
            signal_stop();
            return;
        }
        // A development build never leaves a startup entry behind.
        if !cfg!(debug_assertions) {
            let cmd = run_command(&exe);
            if read_run_value().as_deref() != Some(cmd.as_str()) && !write_run_value(&cmd) {
                log("could not add the helper to the startup apps");
            }
        }
        // A helper that was just told to stop may still be on its way out.
        if exists(HELPER_MUTEX) && stop_pending() {
            let until = Instant::now() + Duration::from_secs(2);
            while exists(HELPER_MUTEX) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        if !exists(HELPER_MUTEX) {
            if let Err(e) = spawn(&exe, WATCH_ARG) {
                log(&format!("could not start the helper: {e}"));
            }
        }
    }

    /// The helper's "a pad interface arrived" event, for the notification callback.
    static ARRIVED: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "system" fn on_device(
        _notify: HCMNOTIFICATION,
        _context: *const c_void,
        action: CM_NOTIFY_ACTION,
        data: *const CM_NOTIFY_EVENT_DATA,
        size: u32,
    ) -> u32 {
        if action != CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL || data.is_null() {
            return 0;
        }
        // SAFETY: Windows hands us `size` bytes at `data`. The symbolic link is a NUL-terminated
        // string that starts at `SymbolicLink` and runs past the struct's one-element array.
        let link = unsafe {
            let start = std::ptr::addr_of!((*data).u.DeviceInterface.SymbolicLink).cast::<u16>();
            let room = (size as usize).saturating_sub(start as usize - data as usize) / 2;
            let mut len = 0;
            while len < room && *start.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(start, len))
        };
        if is_pad_interface(&link) {
            let ev = ARRIVED.load(Ordering::Acquire);
            if ev != 0 {
                // SAFETY: the event stays open for as long as the helper runs.
                unsafe { SetEvent(ev as HANDLE) };
            }
        }
        0
    }

    /// Ask Windows to call `on_device` whenever any HID interface arrives.
    fn register() -> Option<HCMNOTIFICATION> {
        let mut filter = CM_NOTIFY_FILTER {
            cbSize: std::mem::size_of::<CM_NOTIFY_FILTER>() as u32,
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            ..Default::default()
        };
        filter.u.DeviceInterface = CM_NOTIFY_FILTER_0_0 {
            ClassGuid: GUID_DEVINTERFACE_HID,
        };
        let mut notify: HCMNOTIFICATION = std::ptr::null_mut();
        // SAFETY: the filter is zeroed apart from the fields set above; the callback is a plain
        // function that lives for the whole program.
        let rc = unsafe {
            CM_Register_Notification(&filter, std::ptr::null(), Some(on_device), &mut notify)
        };
        (rc == CR_SUCCESS).then_some(notify)
    }

    fn pad_present() -> bool {
        clicker::device::hidapi::HidApi::new()
            .map(|api| !clicker::device::find(&api).is_empty())
            .unwrap_or(false)
    }

    fn open_widget(arg: &str) {
        match std::env::current_exe() {
            Ok(exe) => match spawn(&exe, arg) {
                Ok(()) => log(&format!("opened Click Widget ({arg})")),
                Err(e) => log(&format!("could not open Click Widget: {e}")),
            },
            Err(e) => log(&format!("could not find Click Widget: {e}")),
        }
    }

    /// `click-widget.exe --watch`: wait for the clicker and open Click Widget when it arrives.
    pub fn run_helper() {
        if !hold_mutex(HELPER_MUTEX, false) {
            return; // another helper is already waiting
        }
        trim_log();
        let name = wide(HELPER_STOP);
        // SAFETY: plain kernel objects that stay open for as long as the helper runs.
        let (stop, arrived) = unsafe {
            (
                CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()),
                CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()),
            )
        };
        if stop.is_null() || arrived.is_null() {
            log("could not create the helper's events; not watching");
            return;
        }
        // A stop left over from a helper that has just exited is not for us.
        // SAFETY: `stop` is a valid event handle.
        unsafe { ResetEvent(stop) };
        ARRIVED.store(arrived as isize, Ordering::Release);
        let notify = register();
        log(if notify.is_some() {
            "helper started: waiting for the clicker"
        } else {
            "helper started: waiting for the clicker (checking every 3 s)"
        });

        // Signed in with the pad already connected: bring Click Widget up in the tray.
        let mut present = pad_present();
        if present && !exists(WIDGET_MUTEX) {
            open_widget(MINIMIZED_ARG);
        }

        let handles = [stop, arrived];
        let wait = if notify.is_some() { INFINITE } else { POLL_MS };
        loop {
            // SAFETY: both handles stay open for the whole loop.
            let r = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, wait) };
            let plugged = if r == WAIT_OBJECT_0 {
                break;
            } else if r == WAIT_OBJECT_0 + 1 {
                true
            } else if r == WAIT_TIMEOUT {
                let now = pad_present();
                let new = now && !present;
                present = now;
                new
            } else {
                std::thread::sleep(Duration::from_secs(1));
                false
            };
            if !plugged {
                continue;
            }
            // Let every interface of the pad arrive and Windows finish setting it up.
            // SAFETY: both handles stay open for the whole loop.
            unsafe {
                if WaitForSingleObject(stop, SETTLE_MS) == WAIT_OBJECT_0 {
                    break;
                }
                ResetEvent(arrived);
            }
            if exists(WIDGET_MUTEX) {
                log("clicker plugged in; Click Widget is already running");
            } else {
                open_widget(PLUGGED_ARG);
            }
        }
        if let Some(n) = notify {
            // SAFETY: `n` came from CM_Register_Notification.
            unsafe { CM_Unregister_Notification(n) };
        }
        log("helper stopped");
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn mark_widget_running() {}
    pub fn apply(_on: bool) {}
    pub fn run_helper() {}
}

pub use imp::{apply, mark_widget_running, run_helper};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_reason_comes_from_the_arguments() {
        assert_eq!(Launch::from_args(&["click-widget.exe"]), Launch::Manual);
        assert_eq!(
            Launch::from_args(&["click-widget.exe", "--minimized"]),
            Launch::Minimized
        );
        assert_eq!(
            Launch::from_args(&["click-widget.exe", "--plugged"]),
            Launch::Plugged
        );
        assert_eq!(
            Launch::from_args(&["click-widget.exe", "--minimized", "--plugged"]),
            Launch::Plugged
        );
        // Only the exact flag counts.
        assert_eq!(
            Launch::from_args(&["click-widget.exe", "--plugged-in"]),
            Launch::Manual
        );
    }

    #[test]
    fn recognises_the_pads_interfaces_only() {
        assert!(is_pad_interface(
            r"\\?\HID#VID_8089&PID_000C&MI_01&Col01#7&2f29d6e1&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
        ));
        assert!(is_pad_interface(
            r"\\?\hid#vid_8089&pid_000c&mi_00#7&1bf9baa3&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
        ));
        // A mouse receiver, and another SayoDevice model.
        assert!(!is_pad_interface(
            r"\\?\HID#VID_046D&PID_C52B&MI_00#8&aaaa&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
        ));
        assert!(!is_pad_interface(
            r"\\?\HID#VID_8089&PID_000D&MI_00#8&bbbb&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
        ));
    }

    #[test]
    fn startup_command_quotes_the_path() {
        let cmd = run_command(Path::new(
            r"C:\Users\Me\AppData\Local\Click Widget\click-widget.exe",
        ));
        assert_eq!(
            cmd,
            r#""C:\Users\Me\AppData\Local\Click Widget\click-widget.exe" --watch"#
        );
    }
}
