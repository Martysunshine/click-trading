//! The plug-in helper (`click-widget --watch`).
//!
//! Click Widget notices the clicker only while it runs. So that plugging the clicker in always
//! brings it up, even after Quit, a second copy of the same program runs as a helper: no window,
//! no web view, a few megabytes. It starts when the user signs in, waits for the pad's HID
//! interfaces to appear, and opens Click Widget when they do and Click Widget is not running.
//! At sign-in it also opens Click Widget (in the tray) when the pad is already connected.
//!
//! The "Open when the clicker is plugged in" setting adds or removes it: a startup entry plus a
//! helper started right away. Windows does not record every plug-in anywhere a scheduled task
//! could react to, so something of ours has to be listening; there it hears of arrivals from
//! Windows. macOS and Linux could start a program on a plug-in only through a system-wide launch
//! daemon or udev rule installed as administrator, so there the helper is a per-user login item
//! (a launch agent, an XDG autostart entry) that looks for the pad every two seconds.

use std::io::Write;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

/// Run as the plug-in helper instead of the widget.
pub const WATCH_ARG: &str = "--watch";
/// Started by the helper because the clicker was plugged in.
pub const PLUGGED_ARG: &str = "--plugged";
/// Started at sign-in or by Click Trading: stay in the tray.
pub const MINIMIZED_ARG: &str = "--minimized";

/// Name of the helper's startup entry, as Task Manager shows it under Startup apps and Linux
/// desktops list it among autostart apps. (A launch agent on macOS has no display name.)
#[cfg(not(target_os = "macos"))]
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
#[cfg(windows)]
pub fn is_pad_interface(link: &str) -> bool {
    let needle = format!(
        "VID_{:04X}&PID_{:04X}",
        clicker::VENDOR_ID,
        clicker::PRODUCT_ID
    );
    link.to_ascii_uppercase().contains(&needle)
}

/// The helper's startup command: the program, quoted, then `--watch`.
#[cfg(windows)]
pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" {WATCH_ARG}", exe.display())
}

fn log_path() -> PathBuf {
    crate::config::data_dir().join("helper.log")
}

/// One line in `helper.log`, next to the settings (`%APPDATA%\click-trading` on Windows).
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

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::path::Path;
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

    use super::{
        is_pad_interface, log, run_command, trim_log, MINIMIZED_ARG, PLUGGED_ARG, RUN_VALUE,
        WATCH_ARG,
    };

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

/// macOS and Linux: lock files say who is running, a login item starts the helper at sign-in,
/// and the helper looks for the pad every two seconds.
///
/// Click Widget is told apart from Click Trading's connection to it: a connection to the
/// widget's socket means Click Trading, so the "running" signal is a lock instead. Locks die
/// with their process, so a crash never leaves a stale one behind.
#[cfg(not(windows))]
mod imp {
    use std::ffi::OsString;
    use std::fs::{File, OpenOptions};
    use std::os::unix::io::AsRawFd;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    use clicker::device::hidapi::HidApi;

    use super::{log, trim_log, MINIMIZED_ARG, PLUGGED_ARG, WATCH_ARG};

    /// Share-locked by every running Click Widget.
    const WIDGET_LOCK: &str = "widget.lock";
    /// Locked by the helper; a second helper sees it and leaves.
    const HELPER_LOCK: &str = "helper.lock";
    /// Left by Click Widget to make the helper exit (the setting was turned off).
    const HELPER_STOP: &str = "helper.stop";
    /// How often the helper looks for the pad.
    const POLL: Duration = Duration::from_secs(2);
    /// Time for all of the pad's interfaces to arrive before Click Widget is started.
    const SETTLE: Duration = Duration::from_millis(1500);
    /// How often the helper looks for a stop request while it waits.
    const TICK: Duration = Duration::from_millis(250);
    /// How long a helper that was told to stop may take to go.
    const STOP_WAIT: Duration = Duration::from_secs(3);

    fn path(name: &str) -> PathBuf {
        crate::config::data_dir().join(name)
    }

    fn open_lock(p: &Path) -> Option<File> {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(p)
            .ok()
    }

    /// Try to lock without waiting: `libc::LOCK_SH` (shared) or `libc::LOCK_EX`. The lock lasts
    /// as long as the file stays open.
    fn try_lock(f: &File, kind: libc::c_int) -> Result<(), std::io::Error> {
        // SAFETY: `f` is an open file for the whole call.
        if unsafe { libc::flock(f.as_raw_fd(), kind | libc::LOCK_NB) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    fn is_busy(e: &std::io::Error) -> bool {
        e.raw_os_error() == Some(libc::EWOULDBLOCK)
    }

    /// Does some process hold a lock on this file?
    pub(super) fn held(p: &Path) -> bool {
        match open_lock(p) {
            // Got it: nobody holds it (closing the file lets go again).
            Some(f) => try_lock(&f, libc::LOCK_EX).is_err_and(|e| is_busy(&e)),
            None => false,
        }
    }

    /// Lets the helper see that Click Widget is running. Called once, first thing.
    pub fn mark_widget_running() {
        static HELD: OnceLock<File> = OnceLock::new();
        if let Some(f) = hold_shared(&path(WIDGET_LOCK)) {
            let _ = HELD.set(f);
        }
    }

    /// A shared lock on the file, kept while the returned file stays open. A helper looking at
    /// the lock holds it for an instant, so a busy lock is tried again for a moment.
    pub(super) fn hold_shared(p: &Path) -> Option<File> {
        let f = open_lock(p)?;
        let until = Instant::now() + Duration::from_secs(1);
        loop {
            match try_lock(&f, libc::LOCK_SH) {
                Ok(()) => return Some(f),
                Err(e) if is_busy(&e) && Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(_) => return None,
            }
        }
    }

    /// The program to start, and to put in the login item: the AppImage itself when running
    /// from one (the path inside it exists only while that copy runs).
    fn launch_exe() -> Option<PathBuf> {
        pick_exe(std::env::var_os("APPIMAGE"), std::env::current_exe().ok())
    }

    pub(super) fn pick_exe(
        appimage: Option<OsString>,
        current: Option<PathBuf>,
    ) -> Option<PathBuf> {
        if cfg!(target_os = "macos") {
            return current;
        }
        appimage
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file())
            .or(current)
    }

    /// Start `exe arg` on its own: its own process group, so it is not taken down with
    /// whatever started it. Its exit is collected when it ends, so it never lingers as a zombie.
    fn spawn(mut cmd: Command) -> std::io::Result<()> {
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    fn command(exe: &Path, arg: &str) -> Command {
        let mut cmd = Command::new(exe);
        cmd.arg(arg);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        cmd
    }

    /// The .app around a program inside a bundle (`…/Click Widget.app/Contents/MacOS/x`).
    #[cfg(target_os = "macos")]
    pub(super) fn bundle_of(exe: &Path) -> Option<&Path> {
        let macos = exe.parent()?;
        let contents = macos.parent()?;
        let app = contents.parent()?;
        let named = |p: &Path, name: &str| p.file_name().is_some_and(|n| n == name);
        (named(macos, "MacOS")
            && named(contents, "Contents")
            && app.extension().is_some_and(|e| e == "app"))
        .then_some(app)
    }

    /// How to open Click Widget. macOS: through Launch Services (`open`), like a click in the
    /// Finder, so it runs as an app of its own rather than as a child of the helper.
    fn widget_command(exe: &Path, arg: &str) -> Command {
        #[cfg(target_os = "macos")]
        if let Some(app) = bundle_of(exe) {
            let mut cmd = Command::new("/usr/bin/open");
            cmd.arg("-a").arg(app).args(["--args", arg]);
            return cmd;
        }
        command(exe, arg)
    }

    fn open_widget(arg: &str) {
        let Some(exe) = launch_exe() else {
            log("could not find Click Widget");
            return;
        };
        match spawn(widget_command(&exe, arg)) {
            Ok(()) => log(&format!("opened Click Widget ({arg})")),
            Err(e) => log(&format!("could not open Click Widget: {e}")),
        }
    }

    /// A program run from a disk image or a quarantine copy (macOS) or from inside an AppImage
    /// without knowing where the AppImage is: gone after a restart, so no login item for it.
    fn temporary(exe: &Path) -> bool {
        let p = exe.to_string_lossy();
        p.contains("/AppTranslocation/") || p.starts_with("/Volumes/") || p.contains("/.mount_")
    }

    /// Turn the helper on or off for this user: its login item, and a helper running now.
    pub fn apply(on: bool) {
        let (lock, stop) = (path(HELPER_LOCK), path(HELPER_STOP));
        if !on {
            login::remove();
            stop_helper(&lock, &stop);
            return;
        }
        let Some(exe) = launch_exe() else {
            return;
        };
        // A development build never leaves a login item behind.
        if !cfg!(debug_assertions) {
            if temporary(&exe) {
                log(
                    "Click Widget runs from a temporary location, so the helper is not added to \
                     the login items (on a Mac, move Click Widget to Applications first)",
                );
            } else {
                login::install(&exe);
            }
        }
        // A helper that was just told to stop may still be on its way out.
        if stop.exists() && held(&lock) {
            wait_until_free(&lock, STOP_WAIT);
        }
        if !held(&lock) {
            if let Err(e) = spawn(command(&exe, WATCH_ARG)) {
                log(&format!("could not start the helper: {e}"));
            }
        }
    }

    fn stop_helper(lock: &Path, stop: &Path) {
        if !held(lock) {
            return;
        }
        if let Err(e) = std::fs::write(stop, b"") {
            log(&format!("could not tell the helper to stop: {e}"));
            return;
        }
        wait_until_free(lock, STOP_WAIT);
    }

    fn wait_until_free(lock: &Path, limit: Duration) {
        let until = Instant::now() + limit;
        while held(lock) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The pad on the bus, looked up through one HID context kept for the helper's life.
    struct Pads {
        api: Option<HidApi>,
        warned: bool,
    }

    impl Pads {
        fn present(&mut self) -> bool {
            match self.api.as_mut() {
                Some(api) => {
                    if api.refresh_devices().is_err() {
                        return false;
                    }
                }
                None => match HidApi::new() {
                    Ok(api) => self.api = Some(api),
                    Err(e) => {
                        if !std::mem::replace(&mut self.warned, true) {
                            log(&format!("cannot look for the clicker yet: {e}"));
                        }
                        return false;
                    }
                },
            }
            self.api
                .as_ref()
                .is_some_and(|api| !clicker::device::find(api).is_empty())
        }
    }

    /// `click-widget --watch`: wait for the clicker and open Click Widget when it arrives.
    pub fn run_helper() {
        let (lock_path, stop, widget) = (path(HELPER_LOCK), path(HELPER_STOP), path(WIDGET_LOCK));
        let Some(lock) = open_lock(&lock_path) else {
            log("could not create helper.lock; not watching");
            return;
        };
        if try_lock(&lock, libc::LOCK_EX).is_err() {
            return; // another helper is already waiting
        }
        // A stop left for a helper that has just exited is not for us.
        let _ = std::fs::remove_file(&stop);
        trim_log();
        log("helper started: waiting for the clicker (checking every 2 s)");

        let mut pads = Pads {
            api: None,
            warned: false,
        };
        // Signed in with the pad already connected: bring Click Widget up in the tray.
        let mut present = pads.present();
        if present && !held(&widget) {
            open_widget(MINIMIZED_ARG);
        }
        while pause(POLL, &stop) {
            let now = pads.present();
            if now && !present {
                // Let every interface of the pad arrive and the system finish setting it up.
                if !pause(SETTLE, &stop) {
                    break;
                }
                if held(&widget) {
                    log("clicker plugged in; Click Widget is already running");
                } else {
                    open_widget(PLUGGED_ARG);
                }
            }
            present = now;
        }
        log("helper stopped");
        drop(lock);
    }

    /// Wait for `d`, watching for a stop request. `false` once one came (it is used up).
    fn pause(d: Duration, stop: &Path) -> bool {
        let until = Instant::now() + d;
        loop {
            if std::fs::remove_file(stop).is_ok() {
                return false;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(TICK));
        }
    }

    /// Write a file only if its content changed, through a temporary file so it is never seen
    /// half written.
    fn write_if_changed(file: &Path, content: &str) -> std::io::Result<()> {
        if std::fs::read_to_string(file).is_ok_and(|old| old == content) {
            return Ok(());
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("tmp");
        std::fs::write(&tmp, content)?;
        std::fs::rename(&tmp, file)
    }

    /// The login item: a launch agent on macOS.
    #[cfg(target_os = "macos")]
    pub(super) mod login {
        use std::path::{Path, PathBuf};

        use super::super::{log, WATCH_ARG};
        use super::write_if_changed;

        pub const LABEL: &str = "com.clicktrading.widget.helper";

        fn file() -> Option<PathBuf> {
            dirs::home_dir().map(|home| {
                home.join("Library/LaunchAgents")
                    .join(format!("{LABEL}.plist"))
            })
        }

        pub fn install(exe: &Path) {
            let Some(file) = file() else { return };
            if let Err(e) = write_if_changed(&file, &plist(exe)) {
                log(&format!("could not add the helper to the login items: {e}"));
            }
        }

        pub fn remove() {
            if let Some(file) = file() {
                super::remove(&file);
            }
        }

        /// Starts the helper at sign-in, in the graphical session only, and never restarts it
        /// (it ends when the setting is turned off).
        pub fn plist(exe: &Path) -> String {
            let args: String = [exe.to_string_lossy().as_ref(), WATCH_ARG]
                .iter()
                .map(|a| format!("\t\t<string>{}</string>\n", xml_escape(a)))
                .collect();
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
                 \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\">\n\
                 <dict>\n\
                 \t<key>Label</key>\n\
                 \t<string>{LABEL}</string>\n\
                 \t<key>ProgramArguments</key>\n\
                 \t<array>\n\
                 {args}\
                 \t</array>\n\
                 \t<key>RunAtLoad</key>\n\
                 \t<true/>\n\
                 \t<key>LimitLoadToSessionType</key>\n\
                 \t<string>Aqua</string>\n\
                 \t<key>AbandonProcessGroup</key>\n\
                 \t<true/>\n\
                 </dict>\n\
                 </plist>\n"
            )
        }

        pub fn xml_escape(s: &str) -> String {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace('\'', "&apos;")
        }
    }

    /// The login item: an XDG autostart entry on Linux.
    #[cfg(not(target_os = "macos"))]
    pub(super) mod login {
        use std::path::{Path, PathBuf};

        use super::super::{log, RUN_VALUE, WATCH_ARG};
        use super::write_if_changed;

        /// `$XDG_CONFIG_HOME/autostart` (`~/.config/autostart` by default).
        fn file() -> Option<PathBuf> {
            dirs::config_dir().map(|dir| dir.join("autostart/click-widget-helper.desktop"))
        }

        pub fn install(exe: &Path) {
            let Some(file) = file() else { return };
            if let Err(e) = write_if_changed(&file, &desktop_entry(exe)) {
                log(&format!(
                    "could not add the helper to the autostart apps: {e}"
                ));
            }
        }

        pub fn remove() {
            if let Some(file) = file() {
                super::remove(&file);
            }
        }

        pub fn desktop_entry(exe: &Path) -> String {
            format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name={RUN_VALUE}\n\
                 Comment=Opens Click Widget when the clicker is plugged in\n\
                 Exec={} {WATCH_ARG}\n\
                 Terminal=false\n\
                 NoDisplay=true\n\
                 X-GNOME-Autostart-enabled=true\n",
                exec_arg(&exe.to_string_lossy())
            )
        }

        /// One argument of an Exec line, quoted when it has to be. Inside quotes `"`, `` ` ``,
        /// `$` and `\` are escaped with a backslash, and every backslash is doubled again
        /// because the file's string escapes are decoded first (Desktop Entry Specification);
        /// `%` is doubled because it starts a field code.
        pub fn exec_arg(s: &str) -> String {
            const RESERVED: &str = " \t\n\"'\\><~|&;$*?#()`";
            if !s.is_empty() && !s.chars().any(|c| RESERVED.contains(c)) {
                return s.replace('%', "%%");
            }
            let mut out = String::from("\"");
            for c in s.chars() {
                match c {
                    '"' | '`' | '$' => {
                        out.push_str(r"\\");
                        out.push(c);
                    }
                    '\\' => out.push_str(r"\\\\"),
                    '\n' => out.push_str(r"\n"),
                    '\t' => out.push_str(r"\t"),
                    '%' => out.push_str("%%"),
                    c => out.push(c),
                }
            }
            out.push('"');
            out
        }
    }

    fn remove(file: &Path) {
        match std::fs::remove_file(file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log(&format!("could not remove {}: {e}", file.display())),
        }
    }
}

pub use imp::{apply, mark_widget_running, run_helper};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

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

    #[cfg(windows)]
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

    #[cfg(windows)]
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

    /// A scratch folder of its own for a test, never the user's settings folder.
    #[cfg(not(windows))]
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("click-widget-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(not(windows))]
    #[test]
    fn locks_show_who_is_running_and_die_with_their_holder() {
        let dir = scratch("locks");
        let lock = dir.join("widget.lock");
        assert!(!imp::held(&lock), "nobody holds a fresh lock");
        let widget = imp::hold_shared(&lock).expect("a shared lock");
        assert!(imp::held(&lock), "a running widget is seen");
        // A second widget (started again by hand) shares the lock instead of failing.
        let second = imp::hold_shared(&lock).expect("shared locks coexist");
        drop(widget);
        assert!(imp::held(&lock));
        drop(second);
        assert!(!imp::held(&lock), "the lock goes with its holder");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(not(windows))]
    #[test]
    fn an_appimage_is_started_as_itself() {
        let current = std::env::current_exe().unwrap();
        assert_eq!(
            imp::pick_exe(None, Some(current.clone())),
            Some(current.clone())
        );
        // Not a real file, or not absolute: ignored.
        assert_eq!(
            imp::pick_exe(Some("relative.AppImage".into()), Some(current.clone())),
            Some(current.clone())
        );
        assert_eq!(
            imp::pick_exe(
                Some("/no/such/Click.AppImage".into()),
                Some(current.clone())
            ),
            Some(current.clone())
        );
        // A real file: used on Linux (macOS has no AppImages).
        let image = scratch("appimage").join("Click Widget.AppImage");
        std::fs::write(&image, b"").unwrap();
        let expected = if cfg!(target_os = "macos") {
            current.clone()
        } else {
            image.clone()
        };
        assert_eq!(
            imp::pick_exe(Some(image.clone().into()), Some(current)),
            Some(expected)
        );
        let _ = std::fs::remove_dir_all(image.parent().unwrap());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_launch_agent_starts_the_helper_at_sign_in_only() {
        let exe = Path::new("/Applications/Click & <Widget>.app/Contents/MacOS/click-widget");
        let plist = imp::login::plist(exe);
        assert!(plist.contains(
            "<string>/Applications/Click &amp; &lt;Widget&gt;.app/Contents/MacOS/click-widget</string>"
        ));
        assert!(plist.contains("<string>--watch</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(!plist.contains("KeepAlive"));
        assert!(plist.contains("<string>com.clicktrading.widget.helper</string>"));
        assert_eq!(imp::login::xml_escape(r#"a"b'c"#), "a&quot;b&apos;c");
        assert_eq!(
            imp::bundle_of(exe),
            Some(Path::new("/Applications/Click & <Widget>.app"))
        );
        assert_eq!(
            imp::bundle_of(Path::new("/usr/local/bin/click-widget")),
            None
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_autostart_entry_quotes_the_program() {
        use imp::login::{desktop_entry, exec_arg};
        assert_eq!(exec_arg("/usr/bin/click-widget"), "/usr/bin/click-widget");
        assert_eq!(
            exec_arg("/home/me/Apps/Click Widget.AppImage"),
            r#""/home/me/Apps/Click Widget.AppImage""#
        );
        // Quotes, dollars and backticks get one escape for Exec and one for the string rules;
        // a backslash ends up as four.
        assert_eq!(exec_arg(r#"/a "b" $c `d`"#), r#""/a \\"b\\" \\$c \\`d\\`""#);
        assert_eq!(exec_arg(r"/a\b c"), r#""/a\\\\b c""#);
        assert_eq!(exec_arg("/100%"), "/100%%");
        assert_eq!(exec_arg("/a b/100%"), r#""/a b/100%%""#);
        assert_eq!(exec_arg(""), r#""""#);

        let entry = desktop_entry(Path::new("/opt/Click Widget/click-widget"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nExec=\"/opt/Click Widget/click-widget\" --watch\n"));
        assert!(entry.contains("\nName=Click Widget helper\n"));
        assert!(entry.contains("\nType=Application\n"));
        assert!(entry.contains("\nTerminal=false\n"));
    }
}
