//! OS-level autostart at login (Windows Registry/Startup, Linux XDG/Flatpak/Snap, macOS LaunchAgent).

use std::path::Path;

/// Current autostart state, or `None` when the platform cannot be queried synchronously (Flatpak).
pub fn is_enabled() -> Option<bool> {
    platform::is_enabled()
}

/// Enables or disables launching Sorbi when the user signs in.
pub fn set_enabled(enable: bool) -> Result<(), String> {
    platform::set_enabled(enable)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content).and_then(|()| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
fn remove_if_exists(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[allow(dead_code)]
fn quote_windows_exe(exe: &Path) -> String {
    let cleaned: String = exe.to_string_lossy().chars().filter(|&c| c != '"').collect();
    format!("\"{cleaned}\"")
}

#[allow(dead_code)]
fn desktop_exec(exe: &Path) -> String {
    let raw = exe.to_string_lossy();
    let mut out = String::with_capacity(raw.len() + 4);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' | '"' | '$' | '`' => {
                out.push('\\');
                out.push(ch);
            }
            '%' => out.push_str("%%"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[allow(dead_code)]
fn desktop_entry(exec: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Sorbi\n\
         Exec={exec}\n\
         Icon=io.github.zeyckler.Sorbi\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

#[allow(dead_code)]
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

#[allow(dead_code)]
fn launch_agent_plist(exe: &Path) -> String {
    let escaped = xml_escape(&exe.to_string_lossy());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>io.github.zeyckler.Sorbi</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n\
         \t\t<string>{escaped}</string>\n\
         \t</array>\n\
         \t<key>RunAtLoad</key>\n\
         \t<true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

#[cfg(target_os = "windows")]
mod platform {
    use super::{quote_windows_exe, remove_if_exists};
    use core::ffi::c_void;
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};

    type Hkey = *mut c_void;

    const HKEY_CURRENT_USER: Hkey = 0x8000_0001usize as Hkey;
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const ERROR_SUCCESS: u32 = 0;
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "Sorbi";

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(hkey: Hkey, subkey: *const u16, options: u32, sam: u32, result: *mut Hkey) -> u32;
        fn RegCreateKeyExW(
            hkey: Hkey,
            subkey: *const u16,
            reserved: u32,
            class: *const u16,
            options: u32,
            sam: u32,
            sec: *const c_void,
            result: *mut Hkey,
            disp: *mut u32,
        ) -> u32;
        fn RegQueryValueExW(hkey: Hkey, value: *const u16, reserved: *mut u32, kind: *mut u32, data: *mut u8, len: *mut u32) -> u32;
        fn RegSetValueExW(hkey: Hkey, value: *const u16, reserved: u32, kind: u32, data: *const u8, len: u32) -> u32;
        fn RegDeleteValueW(hkey: Hkey, value: *const u16) -> u32;
        fn RegCloseKey(hkey: Hkey) -> u32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn startup_shortcut() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Sorbi.lnk"))
    }

    fn reg_has_value() -> bool {
        let subkey = wide(RUN_SUBKEY);
        let value = wide(VALUE_NAME);
        let mut key: Hkey = null_mut();
        // SAFETY: `subkey` is NUL-terminated UTF-16 and `key` is a valid out-pointer.
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut key) };
        if status != ERROR_SUCCESS {
            return false;
        }
        // SAFETY: `key` is an open registry key and `value` is NUL-terminated UTF-16.
        let found = unsafe { RegQueryValueExW(key, value.as_ptr(), null_mut(), null_mut(), null_mut(), null_mut()) } == ERROR_SUCCESS;
        // SAFETY: `key` was opened by `RegOpenKeyExW` above.
        unsafe { RegCloseKey(key) };
        found
    }

    pub fn is_enabled() -> Option<bool> {
        Some(reg_has_value() || startup_shortcut().is_some_and(|p| p.is_file()))
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let subkey = wide(RUN_SUBKEY);
        let value = wide(VALUE_NAME);
        if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let data = wide(&quote_windows_exe(&exe));
            let bytes = u32::try_from(data.len() * 2).map_err(|_| "executable path is too long".to_owned())?;
            let mut key: Hkey = null_mut();
            // SAFETY: `subkey` is NUL-terminated UTF-16 and `key` is a valid out-pointer.
            let status = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut key, null_mut()) };
            if status != ERROR_SUCCESS {
                return Err(format!("RegCreateKeyExW failed with error {status}"));
            }
            // SAFETY: `key` is an open registry key, `value` is NUL-terminated UTF-16, and `data` has `bytes` bytes.
            let set_status = unsafe { RegSetValueExW(key, value.as_ptr(), 0, REG_SZ, data.as_ptr().cast::<u8>(), bytes) };
            // SAFETY: `key` was opened by `RegCreateKeyExW` above.
            unsafe { RegCloseKey(key) };
            if set_status != ERROR_SUCCESS {
                return Err(format!("RegSetValueExW failed with error {set_status}"));
            }
            if let Some(lnk) = startup_shortcut() {
                remove_if_exists(&lnk)?;
            }
            Ok(())
        } else {
            let mut key: Hkey = null_mut();
            // SAFETY: `subkey` is NUL-terminated UTF-16 and `key` is a valid out-pointer.
            let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut key) };
            if status == ERROR_SUCCESS {
                // SAFETY: `key` is an open registry key and `value` is NUL-terminated UTF-16.
                let del_status = unsafe { RegDeleteValueW(key, value.as_ptr()) };
                // SAFETY: `key` was opened by `RegOpenKeyExW` above.
                unsafe { RegCloseKey(key) };
                if del_status != ERROR_SUCCESS && del_status != ERROR_FILE_NOT_FOUND {
                    return Err(format!("RegDeleteValueW failed with error {del_status}"));
                }
            } else if status != ERROR_FILE_NOT_FOUND {
                return Err(format!("RegOpenKeyExW failed with error {status}"));
            }
            if let Some(lnk) = startup_shortcut() {
                remove_if_exists(&lnk)?;
            }
            Ok(())
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::{desktop_entry, desktop_exec, remove_if_exists, write_atomic};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::time::Duration;
    use zbus::blocking::{Proxy, connection::Builder};
    use zbus::zvariant::{OwnedObjectPath, Value};

    fn is_flatpak() -> bool {
        std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty())
    }

    fn autostart_dir() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("autostart"))
    }

    fn desktop_paths() -> Vec<PathBuf> {
        let Some(dir) = autostart_dir() else { return Vec::new() };
        vec![dir.join("io.github.zeyckler.Sorbi.desktop"), dir.join("sorbi.desktop")]
    }

    pub fn is_enabled() -> Option<bool> {
        if is_flatpak() { None } else { Some(desktop_paths().iter().any(|p| p.is_file())) }
    }

    fn set_flatpak(enable: bool) -> Result<(), String> {
        let bus = Builder::session()
            .and_then(|b| b.method_timeout(Duration::from_millis(500)).build())
            .map_err(|e| e.to_string())?;
        let portal = Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Background")
            .map_err(|e| e.to_string())?;
        let options = HashMap::from([("autostart", Value::Bool(enable)), ("background", Value::Bool(enable))]);
        let _: OwnedObjectPath = portal.call("RequestBackground", &("", options)).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        if is_flatpak() {
            return set_flatpak(enable);
        }
        let paths = desktop_paths();
        let Some(primary) = paths.first() else {
            return Err("cannot locate autostart directory".to_owned());
        };
        if enable {
            let exec = if std::env::var_os("SNAP").is_some_and(|v| !v.is_empty()) {
                "sorbi".to_owned()
            } else {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                desktop_exec(&exe)
            };
            write_atomic(primary, &desktop_entry(&exec))?;
            for legacy in &paths[1..] {
                remove_if_exists(legacy)?;
            }
            Ok(())
        } else {
            for path in &paths {
                remove_if_exists(path)?;
            }
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{launch_agent_plist, remove_if_exists, write_atomic};
    use std::path::PathBuf;

    fn launch_agent_path() -> Option<PathBuf> {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/LaunchAgents/io.github.zeyckler.Sorbi.plist"))
    }

    pub fn is_enabled() -> Option<bool> {
        Some(launch_agent_path().is_some_and(|p| p.is_file()))
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let Some(path) = launch_agent_path() else {
            return Err("cannot locate LaunchAgents directory".to_owned());
        };
        if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            write_atomic(&path, &launch_agent_plist(&exe))
        } else {
            remove_if_exists(&path)
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
mod platform {
    pub fn is_enabled() -> Option<bool> {
        Some(false)
    }

    pub fn set_enabled(_: bool) -> Result<(), String> {
        Err("autostart is not supported on this platform".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_exe_quoting_handles_spaces_and_strips_quotes() {
        assert_eq!(quote_windows_exe(Path::new(r"C:\Program Files\Sorbi\sorbi.exe")), r#""C:\Program Files\Sorbi\sorbi.exe""#);
        assert_eq!(quote_windows_exe(Path::new(r#"C:\My "App"\sorbi.exe"#)), r#""C:\My App\sorbi.exe""#);
    }

    #[test]
    fn desktop_exec_escapes_special_characters() {
        let quoted = desktop_exec(Path::new("/opt/My $Sorbi/bin/100%"));
        assert_eq!(quoted, "\"/opt/My \\$Sorbi/bin/100%%\"");
        let entry = desktop_entry(&quoted);
        assert!(entry.contains("Exec=\"/opt/My \\$Sorbi/bin/100%%\"\n"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true\n"));
    }

    #[test]
    fn launch_agent_plist_escapes_xml() {
        let plist = launch_agent_plist(Path::new("/Applications/Sorbi & Co/Sorbi.app/Contents/MacOS/sorbi"));
        assert!(plist.contains("<string>io.github.zeyckler.Sorbi</string>"));
        assert!(plist.contains("<string>/Applications/Sorbi &amp; Co/Sorbi.app/Contents/MacOS/sorbi</string>"));
        assert!(plist.contains("<true/>"));
    }
}
