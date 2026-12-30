use super::*;
use std::{
    os::windows::process::CommandExt,
    process::Command,
    sync::mpsc::{self, Receiver},
};
#[derive(Default)]
pub struct Updates {
    pub pending: Option<Receiver<Option<String>>>,
    silent: bool,
    download: bool,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
fn version(s: &str) -> Option<[u32; 3]> {
    let core = s.trim().strip_prefix('v').unwrap_or(s.trim());
    let mut p = core.split('.');
    let a = [
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
    ];
    if p.next().is_some() {
        None
    } else {
        Some(a)
    }
}
fn newer(tag: &str, local: &str) -> Option<bool> {
    let (base, pre) = local
        .split_once('-')
        .map_or((local, false), |(v, _)| (v, true));
    let a = version(tag)?;
    let b = version(base)?;
    Some(a > b || a == b && pre)
}
fn shell() -> Option<Command> {
    let mut dir = [0; 512];
    let len = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), 512) } as usize;
    if len == 0 || len >= 512 {
        return None;
    }
    let path = std::path::PathBuf::from(String::from_utf16_lossy(&dir[..len]))
        .join(r"WindowsPowerShell\v1.0\powershell.exe");
    let mut c = Command::new(path);
    c.creation_flags(0x08000000);
    Some(c)
}
fn kind() -> &'static str {
    "Update-x64.phu"
}
fn updater(path: &std::path::Path, version: &str, mode: &str) -> Option<Command> {
    let mut c = shell()?;
    c.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        include_str!("apply.ps1"),
    ])
    .env("PH_PACKAGE", path)
    .env("PH_MODE", mode)
    .env("PH_PUBLIC", include_str!("update.pub"))
    .env("PH_VERSION", version)
    .env("PH_PARENT", std::process::id().to_string())
    .env("PH_EXE", std::env::current_exe().ok()?);
    Some(c)
}
fn query() -> Option<String> {
    let out = shell()?
        .env("PULSE_KIND", kind())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("check.ps1"),
        ])
        .creation_flags(0x08000000)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}
fn download(tag: &str, meta: &str, cancel: &std::sync::atomic::AtomicBool) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    let v = tag.strip_prefix('v')?;
    version(v)?;
    if !v.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    let name = format!("PulseHUD-{v}-{}", kind());
    let url = format!("https://github.com/ApexAlen/PulseHUD/releases/download/{tag}/{name}");
    let (size, hash) = meta.split_once(" sha256:")?;
    let n = size.parse::<usize>().ok()?;
    if !(1..104857600).contains(&n) || hash.len() != 64 {
        return None;
    }
    let out = shell()?
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("download.ps1"),
        ])
        .env("PULSE_URL", url)
        .env("PULSE_SIZE", size)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    let mut child = out;
    let pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::with_capacity(n);
        pipe.take(n as u64 + 1).read_to_end(&mut buf).ok()?;
        Some(buf)
    });
    let start = std::time::Instant::now();
    let status = loop {
        if cancel.load(std::sync::atomic::Ordering::Acquire) || start.elapsed().as_secs() > 120 {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return None;
        }
        if let Some(s) = child.try_wait().ok()? {
            break s;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let bytes = reader.join().ok()??;
    if !status.success()
        || bytes.len() != n
        || format!("{:x}", Sha256::digest(&bytes)) != hash
        || cancel.load(std::sync::atomic::Ordering::Acquire)
    {
        return None;
    }
    let dir = std::env::current_exe().ok()?.with_file_name("Updates");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(name);
    if !path.exists() {
        let tmp = path.with_extension(format!("{}.part", std::process::id()));
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)
            .ok()?;
        let written = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        let saved = written
            .ok()
            .filter(|_| !cancel.load(std::sync::atomic::Ordering::Acquire))
            .and_then(|_| std::fs::hard_link(&tmp, &path).ok());
        let _ = std::fs::remove_file(tmp);
        saved?;
    }
    if std::fs::read(&path).ok()? != bytes {
        return None;
    }
    if !updater(&path, v, "verify")?.status().ok()?.success() {
        return None;
    }
    Some(v.to_owned())
}
impl Drop for Updates {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Release);
    }
}
impl Updates {
    pub fn downloading(&self) -> bool {
        self.download
    }
    pub fn start(&mut self, silent: bool) {
        if self.download && !silent {
            self.cancel
                .store(true, std::sync::atomic::Ordering::Release);
            return;
        }
        if self.pending.is_some() {
            return;
        }
        self.silent = silent;
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(query());
        });
    }
    pub unsafe fn poll(&mut self, win: HWND) {
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => None,
        };
        self.pending = None;
        if self.download {
            self.download = false;
            if result.is_none() && self.cancel.load(std::sync::atomic::Ordering::Acquire) {
                return;
            }
            if let Some(v) = result {
                let msg=format!("已核验 v{v} 的 SHA-256 和发布密钥签名。现在退出并更新主程序吗？配置和记录将保留，启动失败时尝试恢复旧版。");
                if MessageBoxW(
                    win,
                    wide(&msg).as_ptr(),
                    wide("Pulse HUD").as_ptr(),
                    MB_YESNO | MB_ICONINFORMATION,
                ) == IDYES
                {
                    let helper = std::env::current_exe()
                        .ok()
                        .and_then(|exe| {
                            updater(
                                &exe.with_file_name("Updates")
                                    .join(format!("PulseHUD-{v}-{}", kind())),
                                &v,
                                "apply",
                            )
                        })
                        .and_then(|mut c| c.spawn().ok());
                    if helper.is_some() {
                        PostQuitMessage(0)
                    } else {
                        MessageBoxW(
                            win,
                            wide("更新助手启动失败，当前版本未更改。").as_ptr(),
                            wide("Pulse HUD").as_ptr(),
                            MB_OK,
                        );
                    }
                }
            } else {
                MessageBoxW(
                    win,
                    wide("下载或签名验证失败，已停止更新。").as_ptr(),
                    wide("Pulse HUD").as_ptr(),
                    MB_OK | MB_ICONWARNING,
                );
            }
            return;
        }
        let text = result.unwrap_or_default();
        let meta = text.lines().nth(1).unwrap_or("missing");
        let prompt = if meta == "missing" {
            "打开 GitHub 发布页？".into()
        } else {
            format!(
                "下载 {} 并验证签名和 SHA-256？（{} 字节）",
                kind(),
                meta.split_whitespace().next().unwrap_or("?")
            )
        };
        let tag = text.lines().next().unwrap_or("").trim();
        let local = env!("CARGO_PKG_VERSION");
        let status = newer(tag, local);
        if self.silent && status != Some(true) {
            return;
        }
        let (msg, style) = match status {
            Some(true) => (
                format!(
                    "当前版本 {local}，GitHub 发现正式版 {tag}\n\n{}\n\n{prompt}",
                    text.lines()
                        .skip(2)
                        .collect::<Vec<_>>()
                        .join("\n")
                        .chars()
                        .take(640)
                        .collect::<String>()
                ),
                MB_YESNO | MB_ICONINFORMATION,
            ),
            Some(false) => (
                format!("当前版本 {local}\nGitHub 最新正式版 {tag}\n没有更高的正式版本。"),
                MB_OK | MB_ICONINFORMATION,
            ),
            None => (
                "无法检查版本。请检查网络连接或稍后重试。".into(),
                MB_OK | MB_ICONWARNING,
            ),
        };
        if MessageBoxW(
            win,
            wide(&msg).as_ptr(),
            wide("Pulse HUD · 检查更新").as_ptr(),
            style,
        ) == IDYES
        {
            if meta != "missing" {
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                self.download = true;
                self.cancel = Default::default();
                let cancel = self.cancel.clone();
                let tag = tag.to_owned();
                let meta = meta.to_owned();
                std::thread::spawn(move || {
                    let _ = tx.send(download(&tag, &meta, &cancel));
                });
                return;
            }
            ShellExecuteW(
                win,
                wide("open").as_ptr(),
                wide("https://github.com/ApexAlen/PulseHUD/releases/latest").as_ptr(),
                null(),
                null(),
                SW_SHOW,
            );
        }
    }
}
#[test]
fn versions() {
    assert_eq!(newer("v2.10.0", "2.9.9"), Some(true));
    assert_eq!(newer("v3.0.0", "3.0.0-alpha.1"), Some(true));
    assert_eq!(newer("v2.3.0", "3.0.0-alpha.1"), Some(false));
    assert_eq!(newer("v3.0.0-rc1", "2.0.0"), None);
}

#[test]
#[ignore]
fn release_smoke() {
    let r = query().expect("GitHub API");
    let mut lines = r.lines();
    let tag = lines.next().unwrap();
    let meta = lines.next().unwrap();
    assert!(version(tag).is_some());
    assert!(download(tag, meta, &Default::default()).is_some());
}
