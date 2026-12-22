//! Opens a file, program or web link, the same as double-clicking it.

use std::path::Path;

pub fn is_link(target: &str) -> bool {
    target.starts_with("http://") || target.starts_with("https://")
}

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
