//! Login item, read from the system every time (never cached in settings).

use crate::model::Autostart;
use offwork_core::autostart as core;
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
    let exe = program().ok_or("无法读取程序路径, 开机自启未改动")?;
    #[cfg(target_os = "macos")]
    if enabled && !installed_mac_app(&exe) {
        return Err(MOVE_TO_APPLICATIONS.into());
    }
    entry.set(enabled, &exe)
}

#[cfg(target_os = "macos")]
const MOVE_TO_APPLICATIONS: &str = "请先将 OffWork 移到 /Applications，再开启开机自启";

#[cfg(any(test, target_os = "macos"))]
fn installed_mac_app(path: &std::path::Path) -> bool {
    path.starts_with("/Applications")
        && !path
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation" || c == std::path::Component::ParentDir)
        && path.parent().is_some_and(|p| {
            p.ends_with("Contents/MacOS")
                && p.parent()
                    .and_then(|c| c.parent())
                    .and_then(|b| b.extension())
                    .is_some_and(|ext| ext == "app")
        })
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
    let unavailable = !here
        .as_deref()
        .is_some_and(|p| installed_mac_app(p.as_ref()));
    #[cfg(not(target_os = "macos"))]
    let unavailable = false;
    #[cfg(target_os = "macos")]
    let enabled = !unavailable && value.as_deref() == here.as_deref();
    #[cfg(not(target_os = "macos"))]
    let enabled = value.is_some();
    Autostart {
        enabled,
        unavailable,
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

#[cfg(test)]
mod tests {
    use super::installed_mac_app;
    use std::path::Path;

    #[test]
    fn only_installed_bundles_can_register() {
        let exe = "OffWork.app/Contents/MacOS/offwork";
        for base in [
            "/Volumes/OffWork",
            "/private/var/folders/AppTranslocation/id/d",
            "/Users/owner/Downloads",
            "/Applications-temp",
            "/Applications/../tmp",
            "/Applications/AppTranslocation/id",
        ] {
            assert!(!installed_mac_app(&Path::new(base).join(exe)), "{base}");
        }
        assert!(installed_mac_app(&Path::new("/Applications").join(exe)));
        assert!(!installed_mac_app(Path::new("/Applications/offwork")));
    }
}
