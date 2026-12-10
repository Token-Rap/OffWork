//! Login item, read from the system every time (never cached in settings).

use crate::model::Autostart;
use offwork_core::autostart as core;
#[cfg(any(all(test, unix), target_os = "macos"))]
use std::path::Path;
use std::path::PathBuf;

fn program() -> Option<PathBuf> {
    // An AppImage must be started through the image, not its mount point.
    #[cfg(target_os = "linux")]
    if let Some(image) = std::env::var_os("APPIMAGE") {
        return Some(image.into());
    }
    let exe = std::env::current_exe().ok()?;
    #[cfg(target_os = "macos")]
    let exe = exe.canonicalize().ok()?;
    Some(exe)
}

#[cfg(windows)]
fn read() -> Option<String> {
    core::registry::read(core::RUN_KEY, core::RUN_VALUE)
}
#[cfg(windows)]
fn write(enabled: bool) -> Result<(), String> {
    let exe = program().map(|p| dunce::simplified(&p).to_string_lossy().into_owned());
    core::registry::set(
        core::RUN_KEY,
        core::RUN_VALUE,
        enabled,
        &exe.unwrap_or_default(),
    )
}

#[cfg(not(windows))]
fn entry() -> Option<core::FileEntry> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    #[cfg(target_os = "macos")]
    return Some(core::FileEntry::launch_agent(&home));
    #[cfg(not(target_os = "macos"))]
    {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        Some(core::FileEntry::xdg(&config))
    }
}
#[cfg(target_os = "macos")]
fn read() -> Option<String> {
    let plist = plist::Value::from_file(entry()?.path).ok()?;
    let dict = plist.as_dictionary()?;
    if dict.get("Disabled").and_then(plist::Value::as_boolean) == Some(true) {
        return None;
    }
    dict.get("ProgramArguments")?
        .as_array()?
        .first()?
        .as_string()
        .map(str::to_owned)
}
#[cfg(all(not(windows), not(target_os = "macos")))]
fn read() -> Option<String> {
    let entry = entry()?;
    entry.enabled().then(|| entry.target().unwrap_or_default())
}
#[cfg(not(windows))]
fn write(enabled: bool) -> Result<(), String> {
    let entry = entry().ok_or("无法确定用户目录, 开机自启未改动")?;
    #[cfg(target_os = "macos")]
    return set_mac_entry(&entry, enabled, program().as_deref(), home().as_deref());
    #[cfg(not(target_os = "macos"))]
    {
        let exe = program().ok_or("无法读取程序路径, 开机自启未改动")?;
        entry.set(enabled, &exe)
    }
}

#[cfg(target_os = "macos")]
fn home() -> Option<PathBuf> {
    PathBuf::from(std::env::var_os("HOME")?).canonicalize().ok()
}

#[cfg(any(all(test, unix), target_os = "macos"))]
fn set_mac_entry(
    entry: &core::FileEntry,
    enabled: bool,
    exe: Option<&Path>,
    home: Option<&Path>,
) -> Result<(), String> {
    if enabled {
        if let Some(reason) = mac_location_hint(exe, home) {
            return Err(reason.to_owned());
        }
    }
    entry.set(enabled, exe.unwrap_or_else(|| Path::new("")))
}

#[cfg(any(all(test, unix), target_os = "macos"))]
fn mac_location_hint(exe: Option<&Path>, home: Option<&Path>) -> Option<&'static str> {
    const MOVE: &str = "请在访达中将 OffWork 移到 /Applications 或 ~/Applications，再重新打开";
    let Some(path) = exe else { return Some(MOVE) };
    if path
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return Some("macOS 已隔离运行此副本。请退出，在访达中重新移动应用并从应用程序文件夹打开");
    }
    let in_apps = path.starts_with("/Applications")
        || home.is_some_and(|h| h.is_absolute() && path.starts_with(h.join("Applications")));
    let in_bundle = path.parent().is_some_and(|p| {
        p.ends_with("Contents/MacOS")
            && p.parent()
                .and_then(Path::parent)
                .and_then(Path::extension)
                .is_some_and(|ext| ext == "app")
    });
    let installed = in_apps
        && in_bundle
        && !path.starts_with("/Volumes")
        && !path
            .components()
            .any(|c| c == std::path::Component::ParentDir);
    (!installed).then_some(MOVE)
}

pub fn state(error: Option<String>) -> Autostart {
    let value = read();
    let here = program().map(|p| p.to_string_lossy().into_owned());
    let other_target = value.as_deref().map(core::unquote).and_then(|target| {
        let same = here
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(target));
        (!same && !target.is_empty()).then(|| target.to_owned())
    });
    #[cfg(target_os = "macos")]
    let location_hint = mac_location_hint(here.as_deref().map(Path::new), home().as_deref());
    #[cfg(not(target_os = "macos"))]
    let location_hint = None;
    #[cfg(target_os = "macos")]
    let can_remove =
        location_hint.is_some() && entry().is_some_and(|e| e.path.symlink_metadata().is_ok());
    #[cfg(not(target_os = "macos"))]
    let can_remove = false;
    #[cfg(target_os = "macos")]
    let enabled = location_hint.is_none() && value.as_deref() == here.as_deref();
    #[cfg(not(target_os = "macos"))]
    let enabled = value.is_some();
    Autostart {
        enabled,
        location_hint,
        can_remove,
        other_target,
        error,
    }
}

/// Writes, then reads back: the result always reflects the real state.
pub fn set(enabled: bool) -> Autostart {
    let error = match write(enabled) {
        Err(e) => Some(e),
        Ok(()) if read().is_some() != enabled => Some("开机自启未生效, 请检查系统设置".into()),
        Ok(()) => None,
    };
    state(error)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn only_installed_bundles_can_register() {
        let exe = "OffWork.app/Contents/MacOS/offwork";
        let home = Some(Path::new("/Users/owner"));
        for base in [
            "/Volumes/OffWork",
            "/Users/owner/Downloads",
            "/Applications-temp",
            "/Applications/../tmp",
            "/Users/other/Applications",
        ] {
            assert!(
                mac_location_hint(Some(&Path::new(base).join(exe)), home).is_some(),
                "{base}"
            );
        }
        for base in ["/Applications", "/Users/owner/Applications"] {
            assert_eq!(
                mac_location_hint(Some(&Path::new(base).join(exe)), home),
                None
            );
        }
        let moved = Path::new("/private/var/folders/AppTranslocation/id/d").join(exe);
        assert!(mac_location_hint(Some(&moved), home)
            .unwrap()
            .contains("隔离"));
        assert!(mac_location_hint(Some(Path::new("/Applications/offwork")), home).is_some());
    }

    #[test]
    fn temporary_copy_can_remove_legacy_entry_but_cannot_register() {
        let dir = tempfile::tempdir().unwrap();
        let entry = core::FileEntry::launch_agent(dir.path());
        let dmg = Path::new("/Volumes/OffWork/OffWork.app/Contents/MacOS/offwork");
        entry.set(true, dmg).unwrap();
        assert!(set_mac_entry(&entry, true, Some(dmg), None).is_err());
        assert!(entry.path.exists());
        set_mac_entry(&entry, false, None, None).unwrap();
        assert!(!entry.path.exists());
    }
}
