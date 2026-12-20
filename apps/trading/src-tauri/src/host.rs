//! Starting other programs on macOS and Linux: the file manager and Click Widget.

use std::path::Path;
use std::process::{Command, Stdio};

/// Show `path` in the file manager (Finder on macOS, the desktop's default through `xdg-open` on
/// Linux).
pub fn open_folder(path: &Path) -> Result<(), String> {
    // Absolute, so it never starts with '-' and cannot be taken for an option.
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    let (opener, mut cmd) = ("open", Command::new("open"));
    #[cfg(not(target_os = "macos"))]
    let (opener, mut cmd) = ("xdg-open", command("xdg-open"));
    spawn_reaped(cmd.arg(path)).map_err(|e| format!("Could not open the folder with {opener}: {e}"))
}

/// Start `cmd` without waiting for it. Its exit status is collected in the background, so a
/// program that ends before Click Trading does not linger as a zombie process.
pub fn spawn_reaped(cmd: &mut Command) -> std::io::Result<()> {
    let mut child = cmd.stdin(Stdio::null()).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Whether Click Trading runs as an AppImage.
#[cfg(target_os = "linux")]
pub fn in_appimage() -> bool {
    std::env::var_os("APPIMAGE").is_some() || std::env::var_os("APPDIR").is_some()
}

/// A command for a program outside Click Trading.
///
/// Inside an AppImage our environment points into Click Trading's own mount (its GTK modules,
/// pixbuf loaders and schemas) and names the AppImage (`APPIMAGE`, `APPDIR`). Another program
/// must not inherit that: the mount vanishes when Click Trading quits, and a Tauri app that sees
/// `APPIMAGE` takes itself for that AppImage, so Click Widget's autostart entry and resources
/// would point at Click Trading's.
#[cfg(target_os = "linux")]
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    if in_appimage() {
        let appdir = std::env::var("APPDIR").unwrap_or_default();
        let vars = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)));
        for (key, value) in outside_appimage(vars, &appdir) {
            match value {
                Some(v) => cmd.env(key, v),
                None => cmd.env_remove(key),
            };
        }
    }
    cmd
}

/// The environment changes that leave the AppImage behind: its own variables go, and entries
/// inside `appdir` are taken out of every other variable (which goes when nothing is left).
#[cfg(target_os = "linux")]
fn outside_appimage(
    vars: impl IntoIterator<Item = (String, String)>,
    appdir: &str,
) -> Vec<(String, Option<String>)> {
    vars.into_iter()
        .filter_map(|(key, value)| {
            if matches!(key.as_str(), "APPIMAGE" | "APPDIR" | "ARGV0" | "OWD") {
                return Some((key, None));
            }
            if appdir.is_empty() || !value.contains(appdir) {
                return None;
            }
            let kept: Vec<&str> = value
                .split(':')
                .filter(|p| !p.is_empty() && !p.starts_with(appdir))
                .collect();
            Some((key, (!kept.is_empty()).then(|| kept.join(":"))))
        })
        .collect()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn programs_started_from_the_appimage_leave_its_environment_behind() {
        let appdir = "/tmp/.mount_ClickT8sXa2";
        let env = [
            ("APPIMAGE", "/home/me/Apps/Click_Trading.AppImage"),
            ("APPDIR", appdir),
            ("ARGV0", "Click_Trading.AppImage"),
            ("GTK_PATH", "/tmp/.mount_ClickT8sXa2//usr/lib/gtk-3.0"),
            (
                "XDG_DATA_DIRS",
                "/tmp/.mount_ClickT8sXa2/usr/share:/usr/local/share:/usr/share",
            ),
            ("LD_LIBRARY_PATH", "/tmp/.mount_ClickT8sXa2/usr/lib:"),
            ("PATH", "/usr/local/bin:/usr/bin"),
            ("HOME", "/home/me"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()));
        let mut changes = outside_appimage(env, appdir);
        changes.sort();
        let want: Vec<(String, Option<String>)> = vec![
            ("APPDIR".into(), None),
            ("APPIMAGE".into(), None),
            ("ARGV0".into(), None),
            ("GTK_PATH".into(), None),
            ("LD_LIBRARY_PATH".into(), None),
            (
                "XDG_DATA_DIRS".into(),
                Some("/usr/local/share:/usr/share".into()),
            ),
        ];
        assert_eq!(changes, want);
    }

    #[test]
    fn outside_an_appimage_nothing_changes() {
        let env = [("PATH", "/usr/bin"), ("HOME", "/home/me")]
            .map(|(k, v)| (k.to_string(), v.to_string()));
        assert!(outside_appimage(env, "").is_empty());
    }
}
