use std::{
    ffi::c_void,
    mem::{transmute, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::*, SystemInformation::*, Threading::*},
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
type Run = unsafe extern "system" fn(
    HANDLE,
    *const u8,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type Close = unsafe extern "system" fn(HANDLE) -> i32;
macro_rules! sym {
    ($m:expr,$s:literal,$t:ty) => {
        transmute::<unsafe extern "system" fn() -> isize, $t>(
            GetProcAddress($m, concat!($s, "\0").as_ptr()).ok_or($s)?,
        )
    };
}
#[path = "gpu.rs"]
mod gpu;
pub struct Zen {
    h: HANDLE,
    lock: HANDLE,
    run: Run,
    close: Close,
    pub version: u64,
    package: Option<(u32, std::time::Instant)>,
}
impl Drop for Zen {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.h);
            CloseHandle(self.lock);
        }
    }
}
impl Zen {
    pub unsafe fn open() -> Result<Self, &'static str> {
        let id = std::arch::x86_64::__cpuid(1).eax;
        let v = std::arch::x86_64::__cpuid(0);
        let family = ((id >> 8) & 15) + ((id >> 20) & 255);
        let intel = (v.ebx, v.edx, v.ecx) == (0x756e6547, 0x49656e69, 0x6c65746e);
        let amd = (v.ebx, v.edx, v.ecx) == (0x68747541, 0x69746e65, 0x444d4163);
        if intel && v.eax >= 6 && std::arch::x86_64::__cpuid(6).eax & (1 << 6) != 0 {
            return Self::module(include_bytes!("../vendor/IntelMSR.bin"), 1);
        }
        if !amd || !matches!(family, 0x17 | 0x19 | 0x1a) {
            return Err("Windows CPU");
        }
        if (id & 0x0fff0ff0) == 0x00b40f40 {
            if let Ok(z) = Self::module(include_bytes!("../vendor/RyzenSMU.bin"), 0) {
                if z.version == 0x620105 {
                    return Ok(z);
                }
            }
        }
        Self::module(include_bytes!("../vendor/AMDFamily17.bin"), 2)
    }
    unsafe fn module(bytes: &[u8], kind: u64) -> Result<Self, &'static str> {
        let mut dir = [0u16; 260];
        if windows_sys::Win32::UI::Shell::SHGetFolderPathW(
            null_mut(),
            38,
            null_mut(),
            0,
            dir.as_mut_ptr(),
        ) != 0
        {
            return Err("Program Files");
        }
        let path = format!(
            r"{}\PawnIO\PawnIOLib.dll",
            String::from_utf16_lossy(&dir[..dir.iter().position(|&c| c == 0).unwrap_or(260)])
        );
        let dll = LoadLibraryExW(
            wide(&path).as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
        );
        if dll.is_null() {
            return Err("未找到 PawnIO");
        }
        let open = sym!(
            dll,
            "pawnio_open",
            unsafe extern "system" fn(*mut HANDLE) -> i32
        );
        let load = sym!(
            dll,
            "pawnio_load",
            unsafe extern "system" fn(HANDLE, *const u8, usize) -> i32
        );
        let run = sym!(dll, "pawnio_execute", Run);
        let close = sym!(dll, "pawnio_close", Close);

        let mut h = null_mut();
        let rc = open(&mut h);
        if rc < 0 {
            return Err("PawnIO 访问失败");
        }
        let mut z = Self {
            h,
            lock: CreateMutexW(null(), 0, wide("Global\\Access_PCI").as_ptr()),
            run,
            close,
            version: kind,
            package: None,
        };
        if load(h, bytes.as_ptr(), bytes.len()) < 0 {
            return Err("PawnIO 模块不可用");
        }
        if kind != 0 {
            return Ok(z);
        }
        let mut v = [0; 2];
        z.query(b"ioctl_resolve_pm_table\0", &mut v)?;
        z.version = v[0];
        Ok(z)
    }
    unsafe fn metric(&self, addr: u64, smn: bool) -> Option<u64> {
        if smn && !matches!(WaitForSingleObject(self.lock, 12), 0 | 128) {
            return None;
        }
        let mut out = 0;
        let mut n = 0;
        let name = if smn {
            b"ioctl_read_smn\0"
        } else {
            b"ioctl_read_msr\0"
        };
        let rc = (self.run)(self.h, name.as_ptr(), &addr, 1, &mut out, 1, &mut n);
        if smn {
            ReleaseMutex(self.lock);
        }
        (rc >= 0 && n == 1).then_some(out)
    }
    unsafe fn package(&mut self, d: &mut [String]) -> String {
        let intel = self.version == 1;
        let temp = if intel {
            self.metric(0x1a2, false)
                .zip(self.metric(0x1b1, false))
                .and_then(|(a, b)| intel_temp(a, b))
        } else {
            self.metric(0x59800, true).and_then(amd_temp)
        };
        if let Some(t) = temp {
            d[7] = format!("{t:.1}°C")
        }
        let (unit, energy) = if intel {
            (0x606, 0x611)
        } else {
            (0xc0010299, 0xc001029b)
        };
        let source = if intel {
            "Intel DTS / RAPL"
        } else {
            "Ryzen Tctl / Package"
        };
        if let (Some(u), Some(n)) = (self.metric(unit, false), self.metric(energy, false)) {
            let now = std::time::Instant::now();
            if let Some((prev, t)) = self.package.replace((n as u32, now)) {
                if let Some(w) = watts(
                    prev,
                    n as u32,
                    ((u >> 8) & 31) as u32,
                    now.duration_since(t).as_secs_f64(),
                ) {
                    d[17] = format!("{w:.1}W");
                }
            }
        } else {
            self.package = None
        }
        source.into()
    }
    unsafe fn query(&self, name: &[u8], out: &mut [u64]) -> Result<(), &'static str> {
        if !matches!(WaitForSingleObject(self.lock, 150), 0 | 128) {
            return Err("PCI 忙");
        }
        let mut n = 0;
        let r = (self.run)(
            self.h,
            name.as_ptr(),
            null(),
            0,
            if out.is_empty() {
                null_mut()
            } else {
                out.as_mut_ptr()
            },
            out.len(),
            &mut n,
        );
        ReleaseMutex(self.lock);
        if r < 0 || n != out.len() {
            return Err("SMU 读取失败");
        }
        Ok(())
    }
    pub unsafe fn read(&self) -> Result<[f32; 614], &'static str> {
        if !matches!(self.version, 0x620105) {
            return Err("未知 PM 表版本");
        }
        let mut buf = [0u64; 307];
        self.query(b"ioctl_update_pm_table\0", &mut [])?;
        self.query(b"ioctl_read_pm_table\0", &mut buf[..229])?;
        Ok(transmute(buf))
    }
}

type Create =
    unsafe extern "C" fn(unsafe extern "C" fn(i32) -> *mut c_void, i32, *mut HANDLE) -> i32;
type Query = unsafe extern "C" fn(HANDLE, i32, *mut i32) -> i32;
type Destroy = unsafe extern "C" fn(HANDLE) -> i32;
#[link(name = "msvcrt")]
extern "C" {
    fn malloc(n: usize) -> *mut c_void;
}
unsafe extern "C" fn alloc(n: i32) -> *mut c_void {
    malloc(n as usize)
}
pub struct Adl {
    ctx: HANDLE,
    read: Query,
    drop: Destroy,
    count: i32,
    addresses: Vec<([u32; 3], i32)>,
}
impl Drop for Adl {
    fn drop(&mut self) {
        unsafe {
            (self.drop)(self.ctx);
        }
    }
}
impl Adl {
    unsafe fn open() -> Result<Self, &'static str> {
        let m = LoadLibraryExW(
            wide("atiadlxx.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if m.is_null() {
            return Err("AMD ADL 不可用");
        }
        let create = sym!(m, "ADL2_Main_Control_Create", Create);
        let count = sym!(
            m,
            "ADL2_Adapter_NumberOfAdapters_Get",
            unsafe extern "C" fn(HANDLE, *mut i32) -> i32
        );
        let read = sym!(m, "ADL2_New_QueryPMLogData_Get", Query);
        let drop = sym!(m, "ADL2_Main_Control_Destroy", Destroy);
        let mut ctx = null_mut();
        let mut n = 0;
        if create(alloc, 1, &mut ctx) != 0 {
            return Err("ADL 初始化失败");
        }
        count(ctx, &mut n);
        let mut addresses = vec![];
        if let Some(p) = GetProcAddress(m, b"ADL2_Adapter_AdapterInfo_Get\0".as_ptr()) {
            let info: unsafe extern "C" fn(HANDLE, *mut i32, i32) -> i32 = transmute(p);
            let mut rows = vec![[0i32; 393]; n.clamp(0, 64) as usize];
            if !rows.is_empty()
                && info(ctx, rows.as_mut_ptr().cast(), (rows.len() * 1572) as i32) == 0
            {
                for row in rows {
                    if (0..64).contains(&row[1]) {
                        addresses.push(([row[66] as u32, row[67] as u32, row[68] as u32], row[1]));
                    }
                }
            }
        }
        Ok(Self {
            ctx,
            read,
            drop,
            count: n.clamp(0, 64),
            addresses,
        })
    }
    unsafe fn poll(&self, d: &mut Vec<String>, index: Option<i32>) -> Option<u32> {
        for i in 0..self.count {
            if index.is_some_and(|x| x != i) {
                continue;
            }
            let mut a = [0i32; 1025];
            a[0] = 4100;
            if (self.read)(self.ctx, i, a.as_mut_ptr()) != 0 || a[3] == 0 {
                continue;
            }
            for (dest, key, unit) in [
                (2, 19, "%"),
                (3, 8, "°C"),
                (4, 1, "MHz"),
                (5, 21, "V"),
                (15, 27, "°C"),
                (16, 2, "MHz"),
                (19, 73, "W"),
            ] {
                if a[2 * key + 1] != 0 {
                    let val = a[2 * key + 2];
                    if dest == 19 && !(1..=1500).contains(&val) {
                        continue;
                    }
                    if val < 0
                        || val
                            > match dest {
                                2 => 100,
                                3 | 15 => 150,
                                5 => 3000,
                                _ => 50000,
                            }
                    {
                        continue;
                    }
                    d[dest] = if key == 21 {
                        format!("{:.3}V", val as f32 / 1000.)
                    } else {
                        format!("{val}{unit}")
                    }
                }
            }
            return Some(i as u32);
        }
        None
    }
}
pub fn ft(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}
pub struct Board {
    prev: (u64, u64),
    gpu: Option<Adl>,
    nv: Option<gpu::Nv>,
    intel: Option<gpu::Intel>,
    pinned: Option<usize>,
    cards: Vec<crate::wddm::Card>,
    memory: Option<crate::wddm::Memory>,
    route: Option<crate::wddm::Activity>,
    pid: u32,
    map: Vec<Option<u32>>,
    cpu: Result<Zen, &'static str>,
}
impl Board {
    pub fn reset(&mut self) {
        self.prev = (0, 0);
        if let Ok(cpu) = &mut self.cpu {
            cpu.package = None;
        }
        if let Some(g) = self.intel.as_mut() {
            g.prev = None;
            g.energy = None;
        }
    }
    pub unsafe fn open() -> Self {
        Self {
            prev: (0, 0),
            gpu: Adl::open().ok(),
            nv: gpu::Nv::open().ok(),
            intel: gpu::Intel::open().ok(),
            pinned: None,
            cards: crate::wddm::list(),
            memory: None,
            route: None,
            pid: 0,
            map: vec![],
            cpu: Zen::open(),
        }
    }
    pub unsafe fn sample(
        &mut self,
        choice: usize,
        locked: bool,
        pid: u32,
    ) -> (Vec<String>, String) {
        let mut d = vec!["—".to_string(); 21];
        let mut m: MEMORYSTATUSEX = zeroed();
        m.dwLength = 64;
        if GlobalMemoryStatusEx(&mut m) != 0 {
            d[10] = format!(
                "{:.1}GiB",
                (m.ullTotalPhys - m.ullAvailPhys) as f64 / 1073741824.
            );
            d[11] = format!("{:.1}GiB", m.ullTotalPhys as f64 / 1073741824.);
            d[12] = format!("{}%", m.dwMemoryLoad);
        }
        let (mut a, mut b, mut c) = (zeroed(), zeroed(), zeroed());
        if GetSystemTimes(&mut a, &mut b, &mut c) != 0 {
            let (idle, total) = (ft(a), ft(b) + ft(c));
            let (i, t) = self.prev;
            if t > 0 && total > t && idle >= i {
                d[6] = format!(
                    "{:.0}%",
                    (100. - 100. * (idle - i) as f64 / (total - t) as f64).clamp(0., 100.)
                );
            }
            self.prev = (idle, total);
        }
        let mut p = [0u32; 384];
        if windows_sys::Win32::System::Power::CallNtPowerInformation(
            11,
            null(),
            0,
            p.as_mut_ptr().cast(),
            1536,
        ) == 0
        {
            let f = p.chunks_exact(6).map(|v| v[2]).max().unwrap_or(0);
            if f > 0 {
                d[8] = format!("{f}MHz");
            }
        }
        if self.pid != pid {
            self.pid = pid;
            self.pinned = None;
            self.route = None;
        }
        if !locked {
            self.pinned = None;
        }
        if self.map.len() != self.cards.len() {
            self.map = self
                .cards
                .iter()
                .map(|c| {
                    let addr = c.pci?;
                    match c.vendor {
                        0x1002 => self
                            .gpu
                            .as_ref()?
                            .addresses
                            .iter()
                            .find(|(a, _)| *a == addr)
                            .map(|x| x.1 as u32),
                        0x10de => self.nv.as_ref()?.index(addr),
                        0x8086 => self.intel.as_ref()?.index(addr, c.luid).map(|n| n as u32),
                        _ => None,
                    }
                })
                .collect();
        }
        let mut selection = self.pinned.or_else(|| {
            if choice != 0 {
                self.cards.iter().position(|c| c.id == choice)
            } else if self.cards.len() == 1 {
                Some(0)
            } else {
                None
            }
        });
        if choice == 0 && selection.is_none() && pid != 0 && self.cards.len() > 1 {
            if self.route.is_none() {
                self.route = crate::wddm::Activity::open(pid);
            }
            if let Some(luid) = self.route.as_mut().and_then(|r| r.current(pid)) {
                selection = self.cards.iter().position(|c| c.luid == luid);
            }
        }
        let mut source = "GPU 待匹配".to_string();
        if let Some(k) = selection {
            if locked {
                self.pinned = Some(k);
                self.route = None;
            }
            let c = &self.cards[k];
            let mut provider = "WDDM";
            if let Some(index) = self.map[k] {
                match c.vendor {
                    0x1002 => {
                        if self
                            .gpu
                            .as_ref()
                            .and_then(|g| g.poll(&mut d, Some(index as i32)))
                            .is_some()
                        {
                            provider = "ADL"
                        }
                    }
                    0x10de => {
                        if self.nv.as_ref().is_some_and(|g| g.sample(index, &mut d)) {
                            provider = "NVML"
                        }
                    }
                    0x8086 => {
                        if self
                            .intel
                            .as_mut()
                            .is_some_and(|g| g.sample(index as usize, &mut d))
                        {
                            provider = "IGCL"
                        }
                    }
                    _ => {}
                }
            }
            if self.memory.as_ref().map(|m| m.luid) != Some(c.luid) {
                self.memory = crate::wddm::Memory::open(c.luid)
            }
            if let Some(bytes) = self.memory.as_ref().and_then(|m| m.read()) {
                d[20] = format!("{:.2}GiB", bytes as f64 / 1073741824.);
            }
            let extra = c.supplement(&mut d);
            source = format!(
                "{} {}{}",
                c.name,
                provider,
                if extra && provider != "WDDM" {
                    "+WDDM"
                } else {
                    ""
                }
            );
        }
        let status = match &mut self.cpu {
            Err(e) => {
                if std::arch::x86_64::__cpuid(0).ebx == 0x756e6547 {
                    "Intel CPU · Windows".into()
                } else {
                    e.to_string()
                }
            }
            Ok(z) if matches!(z.version, 1 | 2) => z.package(&mut d),
            Ok(z) => match z.read() {
                Err(e) => format!("{e} · {:x}", z.version),
                Ok(b) => {
                    telemetry(&mut d, &b, z.version);
                    format!("Ryzen SMU  ·  {:06X}", z.version)
                }
            },
        };
        (d, format!("{source} / {status}"))
    }
}

fn telemetry(d: &mut [String], b: &[f32], _version: u64) {
    if (1.0..130.).contains(&b[11]) {
        d[7] = format!("{:.1}°C", b[11]);
    }
    if (0.1..1.8).contains(&b[49]) {
        d[9] = format!("{:.3}V", b[49]);
    }
    let ghz = b[325..333].iter().copied().fold(0f32, f32::max);
    if (0.05..8.0).contains(&ghz) {
        d[8] = format!("{:.0}MHz", ghz * 1000.);
    }
    if (1.0..400.).contains(&b[3]) {
        d[17] = format!("{:.1}W", b[3]);
    }
    if (400.0..6000.).contains(&b[79]) {
        d[18] = format!("{:.0}MHz", b[79]);
    }
}

fn intel_temp(target: u64, thermal: u64) -> Option<f64> {
    let tj = (target >> 16) & 255;
    let delta = (thermal >> 16) & 255;
    if !(60..=125).contains(&tj) || thermal == 0 || thermal == u64::MAX || delta > tj {
        return None;
    }
    Some((tj - delta) as f64)
}
fn amd_temp(raw: u64) -> Option<f64> {
    let v = raw as u32;
    if v == 0 || v == u32::MAX {
        return None;
    }
    let t = (v >> 21) as f64 * 0.125
        - if v & (1 << 19) != 0 || v & 0x30000 == 0x30000 {
            49.
        } else {
            0.
        };
    (0.0..=130.).contains(&t).then_some(t)
}
fn watts(base: u32, now: u32, exp: u32, dt: f64) -> Option<f64> {
    if !(8..=24).contains(&exp) || !(0.025..=6.).contains(&dt) {
        return None;
    }
    let w = now.wrapping_sub(base) as f64 / (1u64 << exp) as f64 / dt;
    (w <= 1500.).then_some(w)
}
#[test]
fn cpu_decoders() {
    assert_eq!(intel_temp(100 << 16, 38 << 16), Some(62.));
    assert_eq!(intel_temp(0, 38 << 16), None);
    assert_eq!(amd_temp((900 << 21) | (1 << 19)), Some(63.5));
    assert_eq!(amd_temp(0xffffffff), None);
    assert_eq!(watts(u32::MAX - 16383, 16384, 14, 0.5), Some(4.));
    assert_eq!(watts(1000, 0, 14, 1.), None);
}

#[cfg(test)]
#[test]
#[ignore]
fn sensor_smoke() {
    unsafe {
        let mut b = Board::open();
        let (d, status) = b.sample(0, false, 0);
        let mut text = format!("{status} {:?} {:?}\n", b.map, d);
        if std::arch::x86_64::__cpuid(0).ebx == 0x68747541 {
            if let Ok(mut z) = Zen::module(include_bytes!("../vendor/AMDFamily17.bin"), 2) {
                let mut v = vec!["—".to_owned(); 21];
                z.package(&mut v);
                std::thread::sleep(std::time::Duration::from_millis(500));
                z.package(&mut v);
                text += &format!("Tctl {} Pkg {}\n", v[7], v[17]);
            }
        }
        std::fs::write(
            std::env::current_exe()
                .unwrap()
                .with_file_name("board32.txt"),
            text,
        )
        .unwrap();
    }
}
