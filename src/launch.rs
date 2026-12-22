//! Opens a file, program or web link, the same as double-clicking it.

use std::path::Path;

pub fn is_link(target: &str) -> bool {
    target.starts_with("http://") || target.starts_with("https://")
}

/// True if Windows will stop with a "Run or Cancel?" question before opening this file.
/// Windows does that for programs and scripts that carry its "came from the internet" mark.
/// We only read the mark. Removing it is the person's choice, made in the file's Properties.
pub fn windows_will_ask(target: &str) -> bool {
    const ASKS: [&str; 11] = ["bat", "cmd", "com", "exe", "hta", "js", "msi", "pif", "scr", "vbs", "wsf"];
    let ext = Path::new(target).extension().map(|e| e.to_string_lossy().to_lowercase());
    cfg!(windows)
        && !is_link(target)
        && ext.is_some_and(|e| ASKS.contains(&e.as_str()))
        && std::fs::read(format!("{target}:Zone.Identifier"))
            .is_ok_and(|mark| is_internet_mark(&String::from_utf8_lossy(&mark)))
}

/// Zone 3 is the internet and 4 is restricted sites.
fn is_internet_mark(mark: &str) -> bool {
    mark.lines().filter_map(|l| l.trim().strip_prefix("ZoneId=")).any(|z| matches!(z.trim(), "3" | "4"))
}

/// Show the file's own Properties window, where Windows has the Unblock box.
#[cfg(windows)]
pub fn show_properties(target: &str) {
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("properties"), wide(target));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_INVOKEIDLIST;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.nShow = windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        ShellExecuteExW(&mut info);
    }
}
#[cfg(not(windows))]
pub fn show_properties(_target: &str) {}

pub fn open(target: &str) -> Result<(), String> {
    if !is_link(target) && !Path::new(target).exists() {
        return Err("the file was not found".into());
    }
    open_native(target)
}

#[cfg(windows)]
fn open_native(target: &str) -> Result<(), String> {
    use std::{os::windows::ffi::OsStrExt, ptr::null};
    use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }
    let file = wide(target.as_ref());
    // Start programs in their own folder, as Explorer does.
    let dir = Path::new(target).parent().filter(|p| !is_link(target) && p.is_dir()).map(|p| wide(p.as_os_str()));
    let code = unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        ShellExecuteW(
            std::ptr::null_mut(), null(), file.as_ptr(), null(),
            dir.as_ref().map_or(null(), |d| d.as_ptr()), SW_SHOWNORMAL,
        ) as isize
    };
    match code {
        c if c > 32 => Ok(()),
        5 => Err("Windows did not allow it".into()),
        31 => Err("no program is set to open this type of file".into()),
        c => Err(format!("Windows could not open it (code {c})")),
    }
}

#[cfg(target_os = "macos")]
fn open_native(target: &str) -> Result<(), String> {
    let mut cmd = std::process::Command::new("/usr/bin/open");
    cmd.arg(target);
    run_opener(cmd)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_native(target: &str) -> Result<(), String> {
    use std::process::Command;
    let path = Path::new(target);
    if !is_link(target) && is_program(path) {
        let mut child = Command::new(path)
            .current_dir(path.parent().unwrap_or(Path::new("/")))
            .spawn()
            .map_err(|e| e.to_string())?;
        std::thread::spawn(move || child.wait());
        return Ok(());
    }
    if path.extension().is_some_and(|e| e == "desktop") {
        let mut cmd = Command::new("gio");
        cmd.arg("launch").arg(target);
        return run_opener(cmd);
    }
    let mut cmd = Command::new("xdg-open");
    cmd.arg(target);
    run_opener(cmd)
}

/// Executable, and really a program or script (files on USB drives are often all marked executable).
#[cfg(all(unix, not(target_os = "macos")))]
fn is_program(path: &Path) -> bool {
    use std::{io::Read, os::unix::fs::PermissionsExt};
    let Ok(meta) = path.metadata() else { return false };
    if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
        return false;
    }
    let mut head = [0u8; 4];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    head[..n].starts_with(b"\x7fELF") || head[..n].starts_with(b"#!")
}

/// Run the system's "open this" command and notice if it fails straight away.
#[cfg(unix)]
fn run_opener(mut cmd: std::process::Command) -> Result<(), String> {
    let mut child = cmd.spawn().map_err(|e| format!("could not start the system opener: {e}"))?;
    for _ in 0..30 {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(_)) => return Err("the system could not open it".into()),
            _ => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_download_mark() {
        assert!(is_internet_mark("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.com/a.zip\r\n"));
        assert!(!is_internet_mark("[ZoneTransfer]\r\nZoneId=0\r\n"));
        assert!(!is_internet_mark(""));
    }
}
