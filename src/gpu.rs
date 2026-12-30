// x64 only. Function pointers stay valid for the lifetime of the process.
use super::*;
type Status = unsafe extern "C" fn() -> i32;
type Device = unsafe extern "C" fn(u32, *mut HANDLE) -> i32;
type Scalar = unsafe extern "C" fn(HANDLE, u32, *mut u32) -> i32;
type Usage = unsafe extern "C" fn(HANDLE, *mut [u32; 2]) -> i32;
pub struct Nv {
    exit: Status,
    get: Device,
    temp: Scalar,
    clock: Scalar,
    usage: Usage,
    count: u32,
    power: Option<unsafe extern "C" fn(HANDLE, *mut u32) -> i32>,
    pci: Option<unsafe extern "C" fn(HANDLE, *mut u32) -> i32>,
}
impl Drop for Nv {
    fn drop(&mut self) {
        unsafe {
            (self.exit)();
        }
    }
}
impl Nv {
    pub unsafe fn open() -> Result<Self, &'static str> {
        let m = LoadLibraryExW(
            wide("nvml.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if m.is_null() {
            return Err("NVML");
        }
        let init = sym!(m, "nvmlInit_v2", Status);
        let count = sym!(
            m,
            "nvmlDeviceGetCount_v2",
            unsafe extern "C" fn(*mut u32) -> i32
        );
        let mut n = Self {
            exit: sym!(m, "nvmlShutdown", Status),
            get: sym!(m, "nvmlDeviceGetHandleByIndex_v2", Device),
            temp: sym!(m, "nvmlDeviceGetTemperature", Scalar),
            clock: sym!(m, "nvmlDeviceGetClockInfo", Scalar),
            usage: sym!(m, "nvmlDeviceGetUtilizationRates", Usage),
            count: 0,
            power: GetProcAddress(m, b"nvmlDeviceGetPowerUsage\0".as_ptr()).map(|p| transmute(p)),
            pci: GetProcAddress(m, b"nvmlDeviceGetPciInfo_v3\0".as_ptr()).map(|p| transmute(p)),
        };
        if init() != 0 {
            std::mem::forget(n);
            return Err("NVML init");
        }
        if count(&mut n.count) != 0 || n.count == 0 {
            return Err("NVML count");
        }
        Ok(n)
    }
    pub unsafe fn index(&self, addr: [u32; 3]) -> Option<u32> {
        let pci = self.pci?;
        (0..self.count).find(|&i| {
            let mut h = null_mut();
            let mut a = [0u32; 32];
            (self.get)(i, &mut h) == 0
                && !h.is_null()
                && pci(h, a.as_mut_ptr()) == 0
                && a[5] == addr[0]
                && a[6] == addr[1]
                && addr[2] == 0
        })
    }
    pub unsafe fn sample(&self, index: u32, d: &mut [String]) -> bool {
        let mut h = null_mut();
        if index >= self.count || (self.get)(index, &mut h) != 0 || h.is_null() {
            return false;
        }
        if let Some(f) = self.power {
            let mut mw = 0;
            if f(h, &mut mw) == 0 && (1..=1500000).contains(&mw) {
                d[19] = format!("{:.1}W", mw as f64 / 1000.)
            }
        }
        let mut u = [0; 2];
        if (self.usage)(h, &mut u) == 0 && u[0] <= 100 {
            d[2] = format!("{}%", u[0])
        }
        for (f, kind, k, max, unit) in [
            (self.temp, 0, 3, 150, "°C"),
            (self.clock, 0, 4, 10000, "MHz"),
            (self.clock, 2, 16, 50000, "MHz"),
        ] {
            let mut v = 0;
            if f(h, kind, &mut v) == 0 && v <= max {
                d[k] = format!("{v}{unit}")
            }
        }
        d[2..5].iter().any(|x| x != "—")
    }
}
type Enumerate = unsafe extern "C" fn(HANDLE, *mut u32, *mut HANDLE) -> i32;
type Telemetry = unsafe extern "C" fn(HANDLE, *mut u64) -> i32;
type End = unsafe extern "C" fn(HANDLE) -> i32;
pub struct Intel {
    api: HANDLE,
    exit: End,
    devices: Vec<HANDLE>,
    props: unsafe extern "C" fn(HANDLE, *mut u64) -> i32,
    get: Telemetry,
    pub(super) energy: Option<(usize, f64, f64)>,
    pub(super) prev: Option<(usize, f64, f64)>,
}
impl Drop for Intel {
    fn drop(&mut self) {
        unsafe {
            (self.exit)(self.api);
        }
    }
}
// ctl_oc_telemetry_item_t: support byte, unit, scalar type, aligned union.
fn item(a: &[u64; 128], offset: usize, unit: u32) -> Option<f64> {
    let i = offset / 8;
    if a[i] & 255 != 1 || a[i] >> 32 != unit as u64 {
        return None;
    }
    let bits = a[i + 2];
    let v = match a[i + 1] as u32 {
        9 => f64::from_bits(bits),
        8 => f32::from_bits(bits as u32) as f64,
        7 => bits as f64,
        5 => bits as u32 as f64,
        _ => return None,
    };
    v.is_finite().then_some(v)
}
impl Intel {
    pub unsafe fn open() -> Result<Self, &'static str> {
        let m = LoadLibraryExW(
            wide("ControlLib.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if m.is_null() {
            return Err("IGCL");
        }
        let init = sym!(
            m,
            "ctlInit",
            unsafe extern "C" fn(*mut u32, *mut HANDLE) -> i32
        );
        let enumerate = sym!(m, "ctlEnumerateDevices", Enumerate);
        let exit = sym!(m, "ctlClose", End);
        let get = sym!(m, "ctlPowerTelemetryGet", Telemetry);
        let mut args = [36, 0, 0x10001, 1, 0, 0, 0, 0, 0];
        let props = sym!(
            m,
            "ctlGetDeviceProperties",
            unsafe extern "C" fn(HANDLE, *mut u64) -> i32
        );
        let mut api = null_mut();
        if init(args.as_mut_ptr(), &mut api) != 0 || api.is_null() {
            return Err("IGCL init");
        }
        let mut obj = Self {
            api,
            exit,
            get,
            devices: vec![],
            props,
            energy: None,
            prev: None,
        };
        let mut n = 0;
        if enumerate(api, &mut n, null_mut()) != 0 || !(1..=64).contains(&n) {
            return Err("IGCL count");
        }
        obj.devices.resize(n as usize, null_mut());
        if enumerate(api, &mut n, obj.devices.as_mut_ptr()) != 0 {
            return Err("IGCL enum");
        }
        obj.devices.truncate(n as usize);
        Ok(obj)
    }
    pub unsafe fn index(&self, addr: [u32; 3], luid: u64) -> Option<usize> {
        self.devices.iter().position(|&dev| {
            let mut p = [0u64; 40];
            let mut os_id = 0u64;
            p[0] = 320;
            p[1] = (&mut os_id as *mut u64) as u64;
            p[2] = 8;
            if dev.is_null() || (self.props)(dev, p.as_mut_ptr()) != 0 {
                return false;
            }
            let b = p[25].to_le_bytes();
            if os_id != 0 {
                os_id == luid
            } else {
                addr == [b[0] as u32, b[1] as u32, b[2] as u32]
            }
        })
    }
    pub unsafe fn sample(&mut self, index: usize, d: &mut [String]) -> bool {
        let Some(&dev) = self.devices.get(index) else {
            return false;
        };
        let mut a = [0u64; 128];
        a[0] = 1024;
        if dev.is_null() || (self.get)(dev, a.as_mut_ptr()) != 0 {
            self.prev = None;
            self.energy = None;
            return false;
        }
        for (offset, unit, dest, max, suffix) in [
            (56, 3, 5, 3., "V"),
            (80, 0, 4, 10000., "MHz"),
            (104, 5, 3, 150., "°C"),
            (256, 0, 16, 50000., "MHz"),
        ] {
            if let Some(v) = item(&a, offset, unit).filter(|x| *x >= 0. && *x <= max) {
                d[dest] = if dest == 5 {
                    format!("{v:.3}V")
                } else {
                    format!("{v:.0}{suffix}")
                }
            }
        }
        if let (Some(t), Some(j)) = (item(&a, 8, 7), item(&a, 32, 6)) {
            if let Some((old, time, base)) = self.energy.replace((index, t, j)) {
                let watts = (j - base) / (t - time);
                if old == index && t > time && t - time <= 5. && (0.0..=1500.).contains(&watts) {
                    d[19] = format!("{watts:.1}W")
                }
            }
        } else {
            self.energy = None
        }
        if let (Some(t), Some(busy)) = (item(&a, 8, 7), item(&a, 128, 7)) {
            if let Some((old, start, base)) = self.prev.replace((index, t, busy)) {
                let pct = 100. * (busy - base) / (t - start);
                if old == index && t > start && (0.0..=100.).contains(&pct) {
                    d[2] = format!("{pct:.0}%")
                }
            }
        }
        d[2..6].iter().any(|x| x != "—")
    }
}
#[test]
fn units() {
    let mut a = [0; 128];
    a[13] = (5 << 32) | 1;
    a[14] = 9;
    a[15] = 52.5f64.to_bits();
    assert_eq!(item(&a, 104, 5), Some(52.5));
    assert_eq!(item(&a, 104, 3), None);
    a[15] = f64::NAN.to_bits();
    assert_eq!(item(&a, 104, 5), None);
}
