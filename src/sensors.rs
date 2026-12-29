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
pub struct Zen {
    h: HANDLE,
    lock: HANDLE,
    run: Run,
    close: Close,
    pub version: u64,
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
        if (id & 0x0fff0ff0) != 0x00b40f40 {
            return Err("非 Granite Ridge CPU");
        }
        let dll = LoadLibraryExW(
            wide(r"C:\Program Files\PawnIO\PawnIOLib.dll").as_ptr(),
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
        let bytes = std::fs::read(
            std::env::current_exe()
                .unwrap()
                .with_file_name("RyzenSMU.bin"),
        )
        .map_err(|_| "缺少 RyzenSMU.bin")?;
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
            version: 0,
        };
        if load(h, bytes.as_ptr(), bytes.len()) < 0 {
            return Err("RyzenSMU 模块不可用");
        }
        let mut v = [0; 2];
        z.query(b"ioctl_resolve_pm_table\0", &mut v)?;
        z.version = v[0];
        Ok(z)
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
        Ok(Self {
            ctx,
            read,
            drop,
            count: n.clamp(0, 64),
        })
    }
    unsafe fn poll(&self, d: &mut Vec<String>) {
        for i in 0..self.count {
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
            ] {
                if a[2 * key + 1] != 0 {
                    let val = a[2 * key + 2];
                    d[dest] = if key == 21 {
                        format!("{:.3}V", val as f32 / 1000.)
                    } else {
                        format!("{val}{unit}")
                    }
                }
            }
            break;
        }
    }
}
pub fn ft(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}
pub struct Board {
    prev: (u64, u64),
    gpu: Option<Adl>,
    cpu: Result<Zen, &'static str>,
}
impl Board {
    pub unsafe fn open() -> Self {
        Self {
            prev: (0, 0),
            gpu: Adl::open().ok(),
            cpu: Zen::open(),
        }
    }
    pub unsafe fn sample(&mut self) -> (Vec<String>, String) {
        let mut d = vec!["—".to_string(); 19];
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
        if let Some(g) = &self.gpu {
            g.poll(&mut d);
        }
        let status = match &self.cpu {
            Err(e) => e.to_string(),
            Ok(z) => match z.read() {
                Err(e) => format!("{e} · {:x}", z.version),
                Ok(b) => {
                    telemetry(&mut d, &b, z.version);
                    format!("Ryzen SMU  ·  {:06X}", z.version)
                }
            },
        };
        (d, status)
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
