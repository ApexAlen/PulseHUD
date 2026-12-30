#![windows_subsystem = "windows"]
mod config;
mod engine;
mod history;
mod report;
mod sensors;
mod startup;
mod trace;
mod update;
mod upgrade;
mod view;
mod wddm;
use config::*;
use sensors::{ft, wide};
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{atomic::Ordering::Relaxed, Arc},
    time::{Duration, Instant},
};
use view::*;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::*, SystemInformation::*, Threading::*},
    UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
static UI: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn wake() {
    let win = UI.load(Relaxed) as HWND;
    if !win.is_null() {
        unsafe {
            PostMessageW(win, WM_APP + 5, 0, 0);
        }
    }
}
unsafe extern "system" fn foreground(
    _: windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    wake()
}
const TRAY: u32 = WM_APP + 1;
const ACT: u32 = WM_APP + 2;
const REFRESH: u32 = WM_APP + 5;
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
struct Session {
    handle: HANDLE,
    start: Instant,
    window: HWND,
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}
struct App {
    win: HWND,
    hud: HWND,
    engine: Arc<engine::Engine>,
    cfg: Config,
    hits: Vec<(RECT, usize)>,
    data: Vec<String>,
    rules: bool,
    stats_tab: bool,
    startup: startup::Startup,
    updates: update::Updates,
    history: report::History,
    session: Option<Session>,
    page: [usize; 2],
    saved: bool,
    pid: u32,
    exe: String,
    path: String,
    born: u64,
    active: Option<Instant>,
    matched: bool,
    status: String,
    sw: i32,
    seq: u64,
    lastsec: u64,
    visible: bool,
    hud_rect: Option<(i32, i32, i32, i32, u8)>,
    painted: Vec<String>,
    dirty: bool,
    prior: RECT,
}
unsafe fn process(id: u32) -> (String, String, u64) {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
    if h.is_null() {
        return Default::default();
    }
    let mut path = [0u16; 2048];
    let mut len = 2048;
    let s = if QueryFullProcessImageNameW(h, 0, path.as_mut_ptr(), &mut len) != 0 {
        String::from_utf16_lossy(&path[..len as usize]).to_lowercase()
    } else {
        String::new()
    };
    let (mut a, mut b, mut c, mut d) = (zeroed(), zeroed(), zeroed(), zeroed());
    GetProcessTimes(h, &mut a, &mut b, &mut c, &mut d);
    CloseHandle(h);
    (s.rsplit('\\').next().unwrap_or("").to_string(), s, ft(a))
}
unsafe extern "system" fn enumerator(h: HWND, p: LPARAM) -> BOOL {
    if IsWindowVisible(h) != 0 && GetWindowTextLengthW(h) > 0 {
        let mut id = 0;
        GetWindowThreadProcessId(h, &mut id);
        if id != GetCurrentProcessId() {
            let name = process(id).0;
            if name.ends_with(".exe") {
                (*(p as *mut std::collections::BTreeSet<String>)).insert(name);
            }
        }
    }
    1
}
unsafe fn menu(win: HWND, items: &[String]) -> Option<usize> {
    let m = CreatePopupMenu();
    for (i, v) in items.iter().enumerate() {
        AppendMenuW(m, MF_STRING, i + 1, wide(&v.replace('&', "&&")).as_ptr());
    }
    let mut p = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(win);
    let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, win, null());
    DestroyMenu(m);
    if id > 0 {
        Some(id as usize - 1)
    } else {
        None
    }
}
unsafe fn select_exe(w: HWND) -> Option<String> {
    let mut o: OPENFILENAMEW = zeroed();
    let mut b = [0u16; 4096];
    let filter = wide("应用程序 (*.exe)\0*.exe\0");
    o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    o.hwndOwner = w;
    o.lpstrFilter = filter.as_ptr();
    o.lpstrFile = b.as_mut_ptr();
    o.nMaxFile = b.len() as u32;
    o.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
    if GetOpenFileNameW(&mut o) == 0 {
        return None;
    }
    let s = String::from_utf16_lossy(&b[..b.iter().position(|&x| x == 0)?]).to_lowercase();
    Some(s.rsplit('\\').next()?.into())
}
unsafe fn tray(win: HWND, op: u32) {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = win;
    n.uID = 1;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as _);
    n.uCallbackMessage = TRAY;
    let w = wide("Pulse HUD 3.0.1  ·  双击打开");
    n.szTip[..w.len()].copy_from_slice(&w);
    Shell_NotifyIconW(op, &n);
}
unsafe fn screen(h: HWND) -> RECT {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut mi) != 0 {
        mi.rcMonitor
    } else {
        rect(0, 0, 1920, 1080)
    }
}
impl App {
    unsafe fn action(&mut self, id: usize) {
        match id {
            0..=20 => self.cfg.fields[id] ^= true,
            30 | 31 | 35 => {
                self.rules = id == 31;
                self.stats_tab = id == 35;
            }
            36 => self.history.index = self.history.index.saturating_sub(1),
            37 => {
                self.history.index =
                    (self.history.index + 1).min(self.history.len().saturating_sub(1))
            }
            200 => {
                self.history.managing = true;
                self.history.page = self.history.index / 8;
            }
            201 => self.history.managing = false,
            202 => self.history.page = self.history.page.saturating_sub(1),
            203 => {
                self.history.page =
                    (self.history.page + 1).min(self.history.len().saturating_sub(1) / 8)
            }
            204 => {
                self.history.save();
            }
            210..=217 => {
                let i = self.history.page * 8 + id - 210;
                if i < self.history.len() {
                    self.history.index = i;
                    self.history.managing = false;
                }
            }
            205 | 220..=227 => {
                let i = if id == 205 {
                    None
                } else {
                    Some(self.history.page * 8 + id - 220)
                };
                let msg = if let Some(k) = i {
                    let Some(row) = self.history.rows(k, 1).into_iter().next() else {
                        return;
                    };
                    format!(
                        "删除此记录？\n{}\n删除后无法撤销。",
                        row.split('\t').next().unwrap()
                    )
                } else {
                    format!(
                        "清空全部 {} 条游戏记录？\n删除后无法撤销。",
                        self.history.len()
                    )
                };
                if MessageBoxW(
                    self.win,
                    wide(&msg).as_ptr(),
                    wide("记录管理").as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                ) == IDYES
                    && !self.history.delete(i)
                {
                    MessageBoxW(
                        self.win,
                        wide("删除失败，原记录已保留。请检查 Records 文件夹权限或文件是否被修改。")
                            .as_ptr(),
                        wide("记录管理").as_ptr(),
                        MB_OK | MB_ICONERROR,
                    );
                }
            }
            80 => {
                self.startup.start(match self.startup.enabled {
                    Some(true) => "disable",
                    Some(false) => "enable",
                    None => "query",
                });
            }
            82 => {
                self.cfg.mode = (self.cfg.mode + 1) % 3;
            }
            83 => {
                if self.session.is_none() {
                    let cards = wddm::list();
                    let mut choices = vec!["自动匹配游戏的 3D 引擎".to_owned()];
                    for c in &cards {
                        choices.push(format!("{} · PCI {:?}", c.name, c.pci.unwrap_or_default()));
                    }
                    if let Some(k) = menu(self.win, &choices) {
                        self.cfg.gpu = if k == 0 { 0 } else { cards[k - 1].id };
                    }
                } else {
                    MessageBoxW(
                        self.win,
                        wide("请在本局结束后切换显卡，避免报告混入其他设备数据。").as_ptr(),
                        wide("Pulse HUD").as_ptr(),
                        MB_OK,
                    );
                }
            }
            84 => self.updates.start(false),
            85 => self.cfg.updates ^= true,
            86 => self.updates.start(true),
            81 => self.startup.start("query"),
            32 => self.cfg.enabled ^= true,
            33 => self.cfg.auto ^= true,
            34 => self.cfg.pos = (self.cfg.pos + 1) % 6,
            40..=44 => {
                let opts: &[&str] = match id {
                    40 => &POS,
                    41 => &["深色彩色", "黑底白字", "浅色深字"],
                    42 => &["80%", "100%", "120%", "140%"],
                    43 => &["55%", "70%", "85%", "100%"],
                    _ => &["100 ms", "250 ms", "500 ms", "1000 ms", "2000 ms"],
                };
                if let Some(i) = menu(
                    self.win,
                    &opts.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                ) {
                    match id {
                        40 => self.cfg.pos = i,
                        41 => self.cfg.style = i,
                        42 => self.cfg.size = i,
                        43 => self.cfg.alpha = i,
                        _ => self.cfg.rate = i,
                    }
                }
            }
            50..=53 => {
                self.cfg.fields = std::array::from_fn(|i| match id {
                    50 => i < 2,
                    51 => i < 15,
                    52 => true,
                    _ => false,
                })
            }
            60 => {
                self.engine.pause.fetch_xor(true, Relaxed);
                self.engine.wake();
                self.engine.target(0);
            }
            61 => {
                ShowWindow(self.win, SW_HIDE);
                return;
            }
            62 => {
                PostQuitMessage(0);
                return;
            }
            63 => {
                ShowWindow(self.win, SW_RESTORE);
                SetForegroundWindow(self.win);
            }
            70..=73 => {
                let k = id % 2;
                let name = if id < 72 {
                    select_exe(self.win)
                } else {
                    let mut set = std::collections::BTreeSet::<String>::new();
                    EnumWindows(Some(enumerator), &mut set as *mut _ as isize);
                    let v: Vec<String> = set.into_iter().collect();
                    menu(self.win, &v).and_then(|i| v.get(i).cloned())
                };
                if let Some(n) = name.filter(|x| x.ends_with(".exe")) {
                    self.cfg.rules[k].insert(n.clone());
                    self.page[k] = self.cfg.rules[k].iter().position(|x| *x == n).unwrap_or(0) / 7;
                }
            }
            74..=77 => {
                let k = (id - 74) / 2;
                self.page[k] = if id % 2 == 0 {
                    self.page[k].saturating_sub(1)
                } else {
                    (self.page[k] + 1).min(self.cfg.rules[k].len().saturating_sub(1) / 7)
                }
            }
            100..=116 => {
                let k = (id - 100) / 10;
                if let Some(n) = self.cfg.rules[k]
                    .iter()
                    .nth(self.page[k] * 7 + id % 10)
                    .cloned()
                {
                    self.cfg.rules[k].remove(&n);
                    self.page[k] = self.page[k].min(self.cfg.rules[k].len().saturating_sub(1) / 7);
                }
            }
            _ => return,
        }
        if matches!(id,0..=20|32..=53|70..=73|82..=83|85|100..=116) {
            self.saved = self.cfg.save();
        }

        self.engine.interval.store(RATES[self.cfg.rate], Relaxed);
        self.engine.mode.store(self.cfg.mode as u32, Relaxed);
        self.engine.gpu.store(self.cfg.gpu, Relaxed);
        if matches!(id, 44 | 82 | 83) {
            self.engine.wake();
        }
        self.dirty = true;
        self.tick();
    }
    unsafe fn tick(&mut self) {
        if self.session.is_none() {
            let pending = self.updates.pending.is_some();
            self.updates.poll(self.win);
            self.dirty |= pending != self.updates.pending.is_some();
        }
        if let Some(error) = self.startup.poll() {
            self.dirty = true;
            if error {
                MessageBoxW(
                    self.win,
                    wide("修改开机自启动失败，请检查 Windows 任务计划程序和管理员权限。").as_ptr(),
                    wide("Pulse HUD").as_ptr(),
                    MB_ICONWARNING,
                );
            }
        }
        let p = GetForegroundWindow();
        let mut id = 0;
        GetWindowThreadProcessId(p, &mut id);
        let own = id == GetCurrentProcessId();
        let paused = self.engine.pause.load(Relaxed);
        let mut ft_now = zeroed();
        GetSystemTimeAsFileTime(&mut ft_now);
        let now = ft(ft_now) / 10000000;
        let mut r = screen(p);
        if let Some(session) = &mut self.session {
            let ended = WaitForSingleObject(session.handle, 0) != WAIT_TIMEOUT;
            if ended || self.cfg.blocked(&self.exe) {
                if ended {
                    self.engine.finish();
                }
                self.engine.target(0);
                let record = self.engine.recording.lock().unwrap().take();
                if ended {
                    if let Some(stats) = record {
                        self.history
                            .add(stats.finish(&self.exe, session.start.elapsed().as_secs()));
                        self.stats_tab = true;
                        self.rules = false;
                    }
                }
                self.session = None;
                self.matched = false;
                self.pid = u32::MAX;
                self.dirty = true;
            } else {
                if id == self.pid && IsIconic(p) == 0 {
                    session.window = p;
                }
                id = self.pid;
                let mut owner = 0;
                GetWindowThreadProcessId(session.window, &mut owner);
                r = if owner == id {
                    screen(session.window)
                } else {
                    self.prior
                };
            }
        }
        self.sw = r.right - r.left;
        if self.pid != id {
            self.pid = id;
            (self.exe, self.path, self.born) = process(id);
            self.matched = false;
            self.active = None;
            self.dirty = true;
        }
        let mut client = zeroed();
        let full = GetClientRect(p, &mut client) != 0
            && client.right >= self.sw * 98 / 100
            && client.bottom >= (r.bottom - r.top) * 98 / 100;
        let target = if paused
            || self.cfg.blocked(&self.exe)
            || id == GetCurrentProcessId()
            || (!self.matched && !self.cfg.game(&self.exe, &self.path, full, true))
        {
            0
        } else {
            id
        };
        let preview = IsWindowVisible(self.win) != 0 && !self.rules && !self.stats_tab;
        if self.engine.preview.swap(preview, Relaxed) != preview {
            self.engine.wake();
        }
        self.engine.target(target);
        let sample = self.engine.last.lock().unwrap();
        let fresh = self.dirty
            || self.seq != sample.seq
            || now != self.lastsec
            || r.left != self.prior.left
            || r.top != self.prior.top
            || r.right != self.prior.right
            || r.bottom != self.prior.bottom;
        if fresh {
            self.seq = sample.seq;
            self.lastsec = now;
            self.data.clone_from(&sample.data);
            if sample.sampled.elapsed().as_millis()
                > u128::from(RATES[self.cfg.rate].max(1000)) * 2 + 500
            {
                self.data.fill("—".into());
            }
            if sample.pid != id || target == 0 {
                self.data[0] = "—".into();
                self.data[1] = "—".into();
            }
            if self.data[0].parse::<usize>().unwrap_or(0) >= 12 {
                self.active.get_or_insert_with(Instant::now);
            } else {
                self.active = None;
            }
        }
        if self.session.is_none() {
            self.matched = !own
                && IsIconic(p) == 0
                && target != 0
                && self.cfg.game(
                    &self.exe,
                    &self.path,
                    full,
                    self.active
                        .is_some_and(|t| t.elapsed() >= Duration::from_millis(1200)),
                );
        }
        if self.matched && self.session.is_none() {
            let handle = OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                id,
            );
            if handle.is_null() || self.born == 0 || process(id).2 != self.born {
                if !handle.is_null() {
                    CloseHandle(handle);
                }
                self.matched = false;
            } else {
                self.session = Some(Session {
                    handle,
                    start: Instant::now(),
                    window: p,
                });
                *self.engine.recording.lock().unwrap() = Some(report::Stats::begin());
            }
        }
        let visible =
            self.matched && !paused && self.cfg.enabled && self.cfg.fields.contains(&true);
        let controls_changed = self.dirty;
        if !fresh && visible == self.visible {
            return;
        }
        let redraw = self.dirty || !self.stats_tab && !self.rules;
        self.dirty = false;
        self.prior = r;
        if !self.matched {
            self.data[0] = "—".into();
            self.data[1] = "—".into();
        }
        if self.matched && self.born != 0 {
            let t = now.saturating_sub(self.born / 10000000);
            self.data[13] = format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60);
        }
        let mut local = zeroed();
        GetLocalTime(&mut local);
        self.data[14] = format!(
            "{:02}:{:02}:{:02}",
            local.wHour, local.wMinute, local.wSecond
        );
        self.status = if paused {
            self.data.fill("—".into());
            "已暂停采集".into()
        } else {
            format!(
                "{}   /   {}   /   {}",
                sample.status,
                if target == 0 {
                    "帧采集待机"
                } else if sample.pm {
                    "应用提交"
                } else {
                    "ETW 不可用"
                },
                if self.matched {
                    &self.exe
                } else {
                    "等待游戏"
                }
            )
        };
        drop(sample);
        if visible && !self.hud.is_null() {
            let (w, h) = bar_size(&self.cfg, &self.data, self.sw);
            let (x, y) = self.cfg.offset(self.sw, r.bottom - r.top, w, h);
            let geom = (r.left + x, r.top + y, w, h, self.cfg.opacity());
            let move_hud = !self.visible || self.hud_rect != Some(geom) || controls_changed;
            if move_hud {
                self.hud_rect = Some(geom);
                SetLayeredWindowAttributes(self.hud, 0, self.cfg.opacity(), LWA_ALPHA);
                SetWindowPos(
                    self.hud,
                    HWND_TOPMOST,
                    r.left + x,
                    r.top + y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if move_hud
                || self
                    .cfg
                    .fields
                    .iter()
                    .enumerate()
                    .any(|(i, on)| *on && self.painted.get(i) != self.data.get(i))
            {
                self.painted.clone_from(&self.data);
                InvalidateRect(self.hud, null(), 0);
            }
        } else if self.visible && !self.hud.is_null() {
            ShowWindow(self.hud, SW_HIDE);
        }
        self.visible = visible;
        let preview_due = match self.cfg.mode {
            1 => self.seq % 2 == 0,
            2 => self.seq % 4 == 0,
            _ => true,
        };
        if redraw
            && (controls_changed || preview_due || self.session.is_none())
            && IsWindowVisible(self.win) != 0
        {
            InvalidateRect(self.win, null(), 0);
        }
    }
}
unsafe fn paint(app: &mut App, h: HWND, dc: HDC, r: RECT) {
    let m = CreateCompatibleDC(dc);
    let b = CreateCompatibleBitmap(dc, r.right, r.bottom);
    let old = SelectObject(m, b);
    if h == app.win {
        app.draw(m);
    } else {
        bar(m, r, &app.cfg, &app.data, false);
    }
    BitBlt(dc, 0, 0, r.right, r.bottom, m, 0, 0, SRCCOPY);
    SelectObject(m, old);
    DeleteObject(b);
    DeleteDC(m);
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_ACTIVATE && w & 65535 != 0 {
        PostMessageW(h, ACT, 81, 0);
    }
    if msg == WM_DISPLAYCHANGE || msg == WM_POWERBROADCAST && matches!(w, 7 | 18) {
        APP.with(|cell| {
            if let Ok(g) = cell.try_borrow() {
                if let Some(a) = g.as_ref() {
                    a.engine.reset.store(true, Relaxed);
                    a.engine.wake();
                }
            }
        });
    }
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_PAINT {
        let mut ps = zeroed();
        let dc = BeginPaint(h, &mut ps);
        let mut r = zeroed();
        GetClientRect(h, &mut r);
        APP.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(a) = guard.as_mut() {
                    paint(a, h, dc, r);
                }
            }
        });
        EndPaint(h, &ps);
        return 0;
    }
    if msg == WM_CLOSE || msg == WM_SIZE && w == SIZE_MINIMIZED as usize {
        ShowWindow(h, SW_HIDE);
        return 0;
    }
    if msg == WM_ENDSESSION && w != 0 {
        PostQuitMessage(0);
        return 0;
    }
    if msg == WM_HOTKEY {
        PostMessageW(
            h,
            ACT,
            match w {
                1 => 32,
                2 => 34,
                _ => 62,
            },
            0,
        );
        return 0;
    }
    if msg == TRAY {
        if l as u32 == WM_LBUTTONDBLCLK {
            PostMessageW(h, ACT, 63, 0);
        }
        if l as u32 == WM_RBUTTONUP {
            if let Some(i) = menu(
                h,
                &[
                    "打开主窗口".into(),
                    "启用 / 隐藏横条".into(),
                    "暂停 / 恢复采集".into(),
                    "退出 Pulse HUD".into(),
                ],
            ) {
                PostMessageW(h, ACT, [63, 32, 60, 62][i], 0);
            }
        }
        return 0;
    }
    if matches!(msg, REFRESH | WM_TIMER | WM_LBUTTONUP | ACT) {
        APP.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                if let Some(a) = guard.as_mut() {
                    if msg == WM_TIMER || msg == REFRESH {
                        a.tick()
                    } else if msg == ACT {
                        a.action(w)
                    } else {
                        let x = (l & 65535) as i32;
                        let y = ((l >> 16) & 65535) as i32;
                        if let Some((_, id)) = a
                            .hits
                            .iter()
                            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                        {
                            PostMessageW(h, ACT, *id, 0);
                        }
                    }
                }
            }
        });
        return 0;
    }
    DefWindowProcW(h, msg, w, l)
}
fn installed_at(exe: &std::path::Path, dir: &std::path::Path) -> bool {
    if !dir.is_absolute() || !exe.is_absolute() {
        return false;
    }
    match (exe.canonicalize(), dir.join("PulseHUD.exe").canonicalize()) {
        (Ok(actual), Ok(expected)) => actual == expected && exe.file_name() == expected.file_name(),
        _ => false,
    }
}
fn installed() -> bool {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Registry::*;
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let key = wide(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{3C54AAAE-A91C-4935-B0C6-1C1783CE6C6B}_is1",
    );
    let mut buf = vec![0u16; 32768];
    for field in ["InstallLocation", "Inno Setup: App Path"] {
        let mut bytes = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                wide(field).as_ptr(),
                RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if rc == 0 && bytes > 2 {
            let dir = std::path::PathBuf::from(std::ffi::OsString::from_wide(
                &buf[..bytes as usize / 2 - 1],
            ));
            return installed_at(&exe, &dir);
        }
    }
    false
}
#[test]
fn installed_path_only() {
    let root = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("install-check-{}", std::process::id()));
    let app = root.join("app");
    let copy = root.join("copied");
    for dir in [&app, &copy] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("PulseHUD.exe"), b"test").unwrap();
    }
    assert!(installed_at(&app.join("PulseHUD.exe"), &app));
    assert!(!installed_at(&copy.join("PulseHUD.exe"), &app));
    assert!(!installed_at(
        &copy.join("PulseHUD.exe"),
        std::path::Path::new("")
    ));
    for dir in [&app, &copy] {
        std::fs::remove_file(dir.join("PulseHUD.exe")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    std::fs::remove_dir(root).unwrap();
}
fn main() {
    unsafe {
        let option = std::env::args().nth(1).unwrap_or_default();
        if option == "--prepare-upgrade" {
            std::process::exit(
                if upgrade::prepare(&std::env::args().nth(2).unwrap_or_default()) {
                    0
                } else {
                    1
                },
            )
        }
        if option == "--remove-startup" {
            startup::cleanup();
            return;
        }
        let silent = option == "--tray";
        if !installed() {
            if !silent {
                MessageBoxW(
                    null_mut(),
                    wide("请先使用 Pulse HUD 安装程序安装，随后从开始菜单启动。").as_ptr(),
                    wide("Pulse HUD · 需要安装").as_ptr(),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            std::process::exit(1);
        }
        SetProcessDPIAware();
        let mutex = CreateMutexW(
            null(),
            0,
            wide(option_env!("PULSE_TEST_MUTEX").unwrap_or("PulseHUD7900Mutex")).as_ptr(),
        );
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if silent {
                return;
            }
            let existing = FindWindowW(
                wide("PulseHUD2Native").as_ptr(),
                wide("Pulse HUD 3.0.1  ·  本地性能监控").as_ptr(),
            );
            if !existing.is_null() {
                PostMessageW(existing, ACT, 63, 0);
                return;
            }
            MessageBoxW(
                null_mut(),
                wide("Pulse HUD 已在运行。请双击托盘图标打开。").as_ptr(),
                wide("Pulse HUD").as_ptr(),
                MB_OK,
            );
            return;
        }
        let instance = GetModuleHandleW(null());
        let class = wide("PulseHUD2Native");
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.lpfnWndProc = Some(proc);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = LoadIconW(instance, 1 as _);
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let style = WS_OVERLAPPED | WS_CAPTION | WS_MINIMIZEBOX | WS_SYSMENU;
        let mut r = rect(0, 0, W, H);
        AdjustWindowRect(&mut r, style, 0);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let win = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Pulse HUD 3.0.1  ·  本地性能监控").as_ptr(),
            style,
            (GetSystemMetrics(SM_CXSCREEN) - w) / 2,
            ((GetSystemMetrics(SM_CYSCREEN) - h) / 2).max(0),
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        let hud = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class.as_ptr(),
            wide("Pulse HUD Overlay").as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if win.is_null() || hud.is_null() {
            return;
        }
        let cfg = Config::load();
        let engine = engine::Engine::new();
        engine.interval.store(RATES[cfg.rate], Relaxed);
        engine.mode.store(cfg.mode as u32, Relaxed);
        engine.gpu.store(cfg.gpu, Relaxed);
        if cfg.updates {
            PostMessageW(win, ACT, 86, 0);
        }
        let app = App {
            win,
            hud,
            cfg,
            engine: engine.clone(),
            hits: vec![],
            data: vec!["—".into(); 21],
            rules: false,
            stats_tab: false,
            startup: Default::default(),
            updates: Default::default(),
            history: report::History::load(),
            session: None,
            page: [0; 2],
            saved: true,
            pid: u32::MAX,
            exe: String::new(),
            path: String::new(),
            born: 0,
            active: None,
            matched: false,
            status: "正在启动".into(),
            sw: GetSystemMetrics(SM_CXSCREEN),
            seq: 0,
            lastsec: 0,
            visible: false,
            hud_rect: None,
            painted: vec![],
            dirty: true,
            prior: zeroed(),
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        let worker = engine.start();
        tray(win, NIM_ADD);
        for i in 1..=3 {
            if option_env!("PULSE_TEST_MUTEX").is_none() {
                RegisterHotKey(win, i, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 118 + i as u32);
            }
        }
        UI.store(win as usize, Relaxed);
        let hook = windows_sys::Win32::UI::Accessibility::SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        SetTimer(win, 1, if hook.is_null() { 200 } else { 500 }, None);
        PostMessageW(win, ACT, 81, 0);
        if !silent {
            ShowWindow(win, SW_SHOW);
        }
        let mut m = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        UI.store(0, Relaxed);
        if !hook.is_null() {
            windows_sys::Win32::UI::Accessibility::UnhookWinEvent(hook);
        }
        KillTimer(win, 1);
        tray(win, NIM_DELETE);
        DestroyWindow(hud);
        DestroyWindow(win);
        engine.stop.store(true, Relaxed);
        engine.wake();
        let _ = worker.join();
        CloseHandle(mutex);
    }
}
#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn fields() {
        let mut cfg = Config::default();
        let data = vec!["—".into(); 21];
        for i in 0..21 {
            cfg.fields.fill(false);
            cfg.fields[i] = true;
            for pos in 0..6 {
                cfg.pos = pos;
                let (w, h) = bar_size(&cfg, &data, 1920);
                let (x, y) = cfg.offset(1920, 1080, w, h);
                assert!(w > 30 && x >= 0 && x + w <= 1920 && y >= 0 && y + h <= 1080);
            }
        }
    }
    #[test]
    fn offscreen() {
        unsafe {
            let Ok(input) = std::env::var("PULSE_CAPTURE") else {
                return;
            };
            let line = std::fs::read_to_string(input).unwrap();
            let mut d: Vec<_> = line
                .lines()
                .last()
                .unwrap()
                .split_whitespace()
                .skip(4)
                .map(String::from)
                .collect();
            assert!(matches!(d.len(), 19 | 21));
            d.resize(21, "—".to_owned());
            let mut a = App {
                win: null_mut(),
                hud: null_mut(),
                cfg: Config::default(),
                engine: engine::Engine::new(),
                hits: vec![],
                data: d,
                rules: false,
                stats_tab: false,
                startup: Default::default(),
                updates: Default::default(),
                history: report::History::load(),
                session: None,
                page: [0; 2],
                saved: true,
                pid: 0,
                exe: String::new(),
                path: String::new(),
                born: 0,
                active: None,
                matched: false,
                status: "Ryzen SMU  ·  620105   /   本机采样预览".into(),
                sw: 3440,
                seq: 0,
                lastsec: 0,
                visible: false,
                hud_rect: None,
                painted: vec![],
                dirty: true,
                prior: zeroed(),
            };
            let dc = GetDC(null_mut());
            let m = CreateCompatibleDC(dc);
            let mut info: BITMAPINFO = zeroed();
            let mut bits = null_mut();
            info.bmiHeader.biSize = 40;
            info.bmiHeader.biWidth = W;
            info.bmiHeader.biHeight = H;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(m, bmp);
            if std::env::var_os("PULSE_REPORT_TEST").is_some() {
                use std::os::windows::io::AsRawHandle;
                let mut child = std::process::Command::new("ping.exe")
                    .args(["-n", "2", "127.0.0.1"])
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .unwrap();
                a.pid = child.id();
                (a.exe, a.path, a.born) = process(a.pid);
                a.matched = true;
                a.cfg.auto = false;
                a.cfg.enabled = true;
                let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, a.pid);
                assert!(!handle.is_null());
                assert_ne!(handle, child.as_raw_handle());
                a.session = Some(Session {
                    handle,
                    start: Instant::now(),
                    window: null_mut(),
                });
                a.prior = rect(0, 0, 1920, 1080);
                let mut stats = report::Stats::default();
                stats.hardware(&a.data);
                for _ in 0..999 {
                    stats.frame(1, 8.)
                }
                stats.frame(1, 40.);
                *a.engine.recording.lock().unwrap() = Some(stats);
                a.tick();
                assert!(a.visible && a.matched);
                assert_eq!(a.pid, child.id());
                child.wait().unwrap();
                a.tick();
                assert!(!a.visible && a.session.is_none() && a.stats_tab);
                assert_eq!(a.history.rows(0, 1), report::History::load().rows(0, 1));
                assert!(a.history.rows(0, 1)[0].contains("ping.exe"));
                a.data = line
                    .lines()
                    .last()
                    .unwrap()
                    .split_whitespace()
                    .skip(4)
                    .map(String::from)
                    .collect();
                a.stats_tab = false;
                a.startup.enabled = Some(true);
                a.cfg.auto = true;
                a.status = "界面预览   /   自启动开关示例".into();
            }
            for (enabled, name) in [
                (Some(true), "preview-on"),
                (None, "preview-retry"),
                (Some(false), "preview"),
            ] {
                a.startup.enabled = enabled;
                a.draw(m);
                GdiFlush();
                let mut bytes = vec![66u8, 77];
                for v in [
                    54 + W * H * 4,
                    0,
                    54,
                    40,
                    W,
                    H,
                    0x200001,
                    0,
                    W * H * 4,
                    0,
                    0,
                    0,
                    0,
                ] {
                    bytes.extend(v.to_le_bytes())
                }
                bytes.extend_from_slice(std::slice::from_raw_parts(
                    bits as *const u8,
                    (W * H * 4) as usize,
                ));
                std::fs::write(format!("build/{name}.bmp"), bytes).unwrap();
            }
            SelectObject(m, old);
            DeleteObject(bmp);
            DeleteDC(m);
            ReleaseDC(null_mut(), dc);
        }
    }
}
#[cfg(test)]
#[test]
#[ignore]
fn tray_smoke() {
    use std::{os::windows::io::AsRawHandle, process::Command, thread};
    use windows_sys::Win32::System::ProcessStatus::*;
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let run = dir.join("isolated");
    std::fs::create_dir_all(&run).unwrap();
    let file = run.join("PulseHUD.exe");
    std::fs::copy(dir.join("PulseHUD.exe"), &file).unwrap();
    let mut app = Command::new(file)
        .current_dir(&run)
        .arg("--tray")
        .spawn()
        .unwrap();
    unsafe {
        thread::sleep(Duration::from_secs(3));
        let w = FindWindowW(
            wide("PulseHUD2Native").as_ptr(),
            wide("Pulse HUD 3.0.1  ·  本地性能监控").as_ptr(),
        );
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        if pid != app.id() {
            let _ = app.kill();
            panic!("No test instance")
        }
        let handle = app.as_raw_handle();
        let cpu = || {
            let (mut a, mut b, mut k, mut u) = (zeroed(), zeroed(), zeroed(), zeroed());
            assert_ne!(GetProcessTimes(handle, &mut a, &mut b, &mut k, &mut u), 0);
            ft(k) + ft(u)
        };
        let t = Instant::now();
        let start = cpu();
        thread::sleep(Duration::from_secs(12));
        let pct = (cpu() - start) as f64
            / 100000.
            / t.elapsed().as_secs_f64()
            / std::thread::available_parallelism().unwrap().get() as f64;
        let mut mem: PROCESS_MEMORY_COUNTERS_EX = zeroed();
        let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = GetProcessMemoryInfo(
            handle,
            (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            n,
        );
        PostMessageW(w, ACT, 62, 0);
        if WaitForSingleObject(handle, 5000) != WAIT_OBJECT_0 {
            let _ = app.kill();
            panic!("exit timeout")
        }
        assert_ne!(ok, 0);
        std::fs::write(
            dir.join("idle.txt"),
            format!(
                "12s CPU {pct:.4}% normalized, WS {:.2} MiB, private commit {:.2} MiB",
                mem.WorkingSetSize as f64 / 1048576.,
                mem.PrivateUsage as f64 / 1048576.
            ),
        )
        .unwrap();
    }
}
