use std::{
    os::windows::process::CommandExt,
    process::Command,
    sync::mpsc::{self, Receiver},
};
#[derive(Default)]
pub struct Startup {
    pub enabled: Option<bool>,
    pub pending: Option<Receiver<(Option<bool>, bool)>>,
}
fn run(mode: &str) -> Option<bool> {
    let mut path = [0u16; 512];
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(path.as_mut_ptr(), 512)
    } as usize;
    if n == 0 || n >= 512 {
        return None;
    }
    let shell = std::path::PathBuf::from(String::from_utf16_lossy(&path[..n]))
        .join(r"WindowsPowerShell\v1.0\powershell.exe");
    let status = Command::new(shell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("logon.ps1"),
        ])
        .env("PULSE_APP", std::env::current_exe().ok()?)
        .env("PULSE_MODE", mode)
        .creation_flags(0x08000000)
        .output()
        .ok()?
        .status
        .code()?;
    match status {
        0 => Some(false),
        10 => Some(true),
        _ => None,
    }
}
impl Startup {
    pub fn start(&mut self, mode: &'static str) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let state = run(mode);
            let failed = mode != "query" && state != Some(mode == "enable");
            let _ = tx.send((if failed { run("query") } else { state }, failed));
        });
    }
    pub fn poll(&mut self) -> Option<bool> {
        let (state, error) = match self.pending.as_ref()?.try_recv() {
            Ok(s) => s,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => (None, true),
        };
        self.pending = None;
        self.enabled = state;
        Some(error)
    }
}
pub fn cleanup() {
    let _ = run("disable");
}
#[cfg(test)]
#[test]
#[ignore]
fn validate_task() {
    assert_eq!(run("validate"), Some(false));
}
