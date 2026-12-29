use super::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
unsafe extern "system" fn quit_window(hwnd: HWND, arg: LPARAM) -> BOOL {
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == arg as u32 {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(hwnd, buf.as_mut_ptr(), 128);
        let class = String::from_utf16_lossy(&buf[..n as usize]);
        if class == "PulseHUD2Native" && GetWindowTextLengthW(hwnd) > 0 {
            PostMessageW(hwnd, ACT, 62, 0);
        } else if class.starts_with("WindowsForms10.") {
            PostMessageW(hwnd, WM_HOTKEY, 12, 0);
        }
    }
    1
}
unsafe fn stop(handle: HANDLE, id: u32, wanted: &str) -> bool {
    let mut buf = [0u16; 32768];
    let mut len = 32768;
    if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) == 0 {
        return true;
    }
    let actual = String::from_utf16_lossy(&buf[..len as usize]);
    if std::path::Path::new(&actual.to_lowercase()) != std::path::Path::new(&wanted.to_lowercase())
    {
        return true;
    }
    EnumWindows(Some(quit_window), id as LPARAM);
    if WaitForSingleObject(handle, 5000) == WAIT_TIMEOUT {
        TerminateProcess(handle, 0);
    }
    WaitForSingleObject(handle, 3000) == WAIT_OBJECT_0
}
pub unsafe fn prepare(wanted: &str) -> bool {
    let file = std::path::Path::new(wanted);
    if !file.is_absolute() || file.file_name() != Some(std::ffi::OsStr::new("PulseHUD.exe")) {
        return false;
    }
    let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if snap == INVALID_HANDLE_VALUE {
        return false;
    }
    let mut entry: PROCESSENTRY32W = zeroed();
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut more = Process32FirstW(snap, &mut entry);
    let mut ok = true;
    while more != 0 {
        let id = entry.th32ProcessID;
        let len = entry
            .szExeFile
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(entry.szExeFile.len());
        if id != GetCurrentProcessId()
            && String::from_utf16_lossy(&entry.szExeFile[..len])
                .eq_ignore_ascii_case("PulseHUD.exe")
        {
            let handle = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
                0,
                id,
            );
            if !handle.is_null() {
                ok &= stop(handle, id, wanted);
                CloseHandle(handle);
            }
        }
        more = Process32NextW(snap, &mut entry);
    }
    CloseHandle(snap);
    ok
}
#[test]
#[ignore]
fn upgrade_standin() {
    std::thread::sleep(Duration::from_secs(20));
}
#[test]
fn exact_upgrade_target() {
    use std::{fs, os::windows::process::CommandExt, process::Command};
    let spawn = |tag: &str| {
        let dir = std::env::current_dir().unwrap().join(format!(
            "target/up test {} {}",
            std::process::id(),
            tag
        ));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("PulseHUD.exe");
        fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
        let child = Command::new(&file)
            .args(["--ignored", "--exact", "upgrade::upgrade_standin"])
            .creation_flags(0x08000000)
            .spawn()
            .unwrap();
        (file, child)
    };
    let (path, mut old) = spawn("目标");
    let (_, mut other) = spawn("other");
    let ok = unsafe { prepare(path.to_str().unwrap()) };
    let ended = old.try_wait().unwrap().is_some();
    let untouched = other.try_wait().unwrap().is_none();
    let _ = other.kill();
    let _ = other.wait();
    let _ = old.kill();
    let _ = old.wait();
    assert!(ok && ended && untouched, "{ok} {ended} {untouched}");
}
