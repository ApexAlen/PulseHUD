// Windows SDK d3dkmthk.h, x64. Device keys contain vendor, device and PCI address.
use std::{collections::BTreeMap, ffi::c_void, mem::size_of, ptr::null};
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Info {
    h: u32,
    lo: u32,
    hi: u32,
    sources: u32,
    precise: u32,
}
#[repr(C)]
struct List {
    n: u32,
    items: *mut Info,
}
#[repr(C)]
struct Query {
    h: u32,
    kind: u32,
    data: *mut c_void,
    n: u32,
}
#[link(name = "gdi32", kind = "raw-dylib")]
extern "system" {
    fn D3DKMTEnumAdapters2(list: *mut List) -> i32;
    fn D3DKMTQueryAdapterInfo(q: *const Query) -> i32;
    fn D3DKMTCloseAdapter(h: *const u32) -> i32;
}
pub struct Card {
    h: u32,
    pub vendor: u32,
    pub name: String,
    pub luid: u64,
    pub pci: Option<[u32; 3]>,
    pub id: usize,
}
impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            D3DKMTCloseAdapter(&self.h);
        }
    }
}
fn query<T>(h: u32, kind: u32, d: &mut T) -> bool {
    unsafe {
        D3DKMTQueryAdapterInfo(&Query {
            h,
            kind,
            data: (d as *mut T).cast(),
            n: size_of::<T>() as u32,
        }) == 0
    }
}
pub fn list() -> Vec<Card> {
    let mut info = [Info::default(); 64];
    let mut l = List {
        n: 64,
        items: info.as_mut_ptr(),
    };
    if unsafe { D3DKMTEnumAdapters2(&mut l) } != 0 {
        return vec![];
    }
    let mut cards = vec![];
    for a in info.into_iter().take(l.n as usize) {
        let mut c = Card {
            h: a.h,
            vendor: 0,
            name: String::new(),
            luid: ((a.hi as u64) << 32) | a.lo as u64,
            pci: None,
            id: 0,
        };
        let mut ids = [0u32; 7];
        if !query(a.h, 31, &mut ids) || !matches!(ids[1], 0x8086 | 0x1002 | 0x10de) {
            continue;
        }
        c.vendor = ids[1];
        let mut addr = [0u32; 3];
        if query(a.h, 6, &mut addr) && addr[0] < 256 && addr[1] < 32 && addr[2] < 8 {
            c.pci = Some(addr);
        }
        let mut reg = [0u16; 1040];
        if query(a.h, 8, &mut reg) {
            c.name = String::from_utf16_lossy(
                &reg[..reg.iter().position(|&v| v == 0).unwrap_or(260).min(260)],
            );
        }
        if c.name.is_empty() {
            c.name = format!(
                "{} {:04x}",
                match c.vendor {
                    0x10de => "NVIDIA",
                    0x1002 => "AMD",
                    _ => "Intel",
                },
                ids[2]
            );
        }
        let bus = c.pci.map_or(0x10000, |[b, d, f]| (b << 8) | (d << 3) | f);
        c.id = ((c.vendor as usize) << 40) | ((ids[2] as usize) << 20) | bus as usize;
        if c.pci.is_some() {
            cards.push(c);
        }
    }
    cards.sort_by_key(|c| c.id);
    cards.dedup_by_key(|c| c.id);
    cards
}
impl Card {
    pub fn supplement(&self, d: &mut [String]) -> bool {
        let mut changed = false;
        let mut perf = [0u64; 8];
        if (d[3] == "—" || d[16] == "—") && query(self.h, 62, &mut perf) {
            let t = perf[7] as u32;
            if d[3] == "—" && (1..=1500).contains(&t) {
                d[3] = format!("{:.1}°C", t as f64 / 10.);
                changed = true
            }
            if d[16] == "—" && (1_000_000..=50_000_000_000).contains(&perf[1]) {
                d[16] = format!("{}MHz", perf[1] / 1_000_000);
                changed = true
            }
        }
        let mut engine = [0u64; 7];
        if (d[4] == "—" || d[5] == "—") && query(self.h, 61, &mut engine) {
            let v = engine[4] as u32;
            if d[5] == "—" && (100..=3000).contains(&v) {
                d[5] = format!("{:.3}V", v as f64 / 1000.);
                changed = true
            }
            if d[4] == "—" && (1_000_000..=10000000000).contains(&engine[1]) {
                d[4] = format!("{}MHz", engine[1] / 1_000_000);
                changed = true
            }
        }
        changed
    }
}
#[repr(C)]
struct Value {
    status: u32,
    value: f64,
}
#[repr(C)]
struct Entry {
    name: *const u16,
    data: Value,
}
#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryW(src: *const u16, user: usize, out: *mut isize) -> u32;
    fn PdhAddEnglishCounterW(q: isize, path: *const u16, user: usize, out: *mut isize) -> u32;
    fn PdhCollectQueryData(q: isize) -> u32;
    fn PdhGetFormattedCounterArrayW(
        c: isize,
        format: u32,
        sz: *mut u32,
        n: *mut u32,
        out: *mut Entry,
    ) -> u32;
    fn PdhGetFormattedCounterValue(c: isize, format: u32, ty: *mut u32, out: *mut Value) -> u32;
    fn PdhCloseQuery(q: isize) -> u32;
}
pub struct Memory {
    pub luid: u64,
    q: isize,
    c: isize,
}
impl Drop for Memory {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.q);
        }
    }
}
impl Memory {
    pub unsafe fn open(luid: u64) -> Option<Self> {
        let mut q = 0;
        if PdhOpenQueryW(null(), 0, &mut q) != 0 {
            return None;
        }
        let mut m = Self { luid, q, c: 0 };
        let p = crate::sensors::wide(&format!(
            r"\GPU Adapter Memory(luid_0x{:08x}_0x{:08x}_phys_0)\Dedicated Usage",
            luid >> 32,
            luid as u32
        ));
        if PdhAddEnglishCounterW(q, p.as_ptr(), 0, &mut m.c) != 0 {
            return None;
        }
        Some(m)
    }
    pub unsafe fn read(&self) -> Option<f64> {
        let mut v = Value {
            status: 0,
            value: 0.,
        };
        if PdhCollectQueryData(self.q) != 0
            || PdhGetFormattedCounterValue(self.c, 0x200, std::ptr::null_mut(), &mut v) != 0
            || v.status > 1
            || !(0.0..=1.1e15).contains(&v.value)
        {
            return None;
        }
        Some(v.value)
    }
}
pub struct Activity {
    q: isize,
    c: isize,
    buf: Vec<u64>,
    pid: u32,
}
impl Drop for Activity {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.q);
        }
    }
}
fn parse(name: &str, pid: u32) -> Option<u64> {
    let (p, l) = name.strip_prefix("pid_")?.split_once("_luid_0x")?;
    if p.parse::<u32>().ok()? != pid || !(l.ends_with("_3D") || l.ends_with("_Graphics")) {
        return None;
    }
    let (hi, lo) = l.split_once("_0x")?;
    Some(
        ((u32::from_str_radix(hi, 16).ok()? as u64) << 32)
            | u32::from_str_radix(lo.split('_').next()?, 16).ok()? as u64,
    )
}
impl Activity {
    pub fn open(pid: u32) -> Option<Self> {
        unsafe {
            let mut q = 0;
            if PdhOpenQueryW(null(), 0, &mut q) != 0 {
                return None;
            }
            let mut x = Self {
                q,
                c: 0,
                buf: vec![0; 4096],
                pid,
            };
            let path = crate::sensors::wide(r"\GPU Engine(*)\Utilization Percentage");
            if PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut x.c) != 0
                || PdhCollectQueryData(q) != 0
            {
                return None;
            }
            Some(x)
        }
    }
    pub fn current(&mut self, pid: u32) -> Option<u64> {
        unsafe {
            if self.pid != pid || PdhCollectQueryData(self.q) != 0 {
                return None;
            }
            let (mut sz, mut n) = ((self.buf.len() * 8) as u32, 0);
            let mut rc = PdhGetFormattedCounterArrayW(
                self.c,
                0x200,
                &mut sz,
                &mut n,
                self.buf.as_mut_ptr().cast(),
            );
            if rc == 0x800007d2 && sz > 0 && sz < 4194304 {
                self.buf.resize((sz as usize).div_ceil(8), 0);
                rc = PdhGetFormattedCounterArrayW(
                    self.c,
                    0x200,
                    &mut sz,
                    &mut n,
                    self.buf.as_mut_ptr().cast(),
                );
            }
            if rc != 0 || n as usize * size_of::<Entry>() > self.buf.len() * 8 {
                return None;
            }
            let mut loads = BTreeMap::<u64, f64>::new();
            for e in std::slice::from_raw_parts(self.buf.as_ptr() as *const Entry, n as usize) {
                if e.data.status > 1
                    || !e.data.value.is_finite()
                    || e.data.value <= 0.
                    || e.name.is_null()
                {
                    continue;
                }
                let start = e.name as usize;
                let end = self.buf.as_ptr() as usize + self.buf.len() * 8;
                if start < self.buf.as_ptr() as usize || start >= end || start % 2 != 0 {
                    continue;
                }
                let w = std::slice::from_raw_parts(e.name, ((end - start) / 2).min(512));
                if let Some(i) = w.iter().position(|&v| v == 0) {
                    if let Some(luid) = parse(&String::from_utf16_lossy(&w[..i]), pid) {
                        *loads.entry(luid).or_default() += e.data.value;
                    }
                }
            }
            if loads.len() == 1 {
                loads.keys().next().copied()
            } else {
                None
            }
        }
    }
}
#[test]
fn identity() {
    let s = "pid_73_luid_0x00000000_0x0000cafe_phys_0_eng_0_engtype_3D";
    assert_eq!(parse(s, 73), Some(0xcafe));
    assert_eq!(parse(s, 7), None);
    assert_eq!(parse(&s.replace("3D", "Copy"), 73), None);
}
#[test]
fn enumerate() {
    for c in list() {
        let mut d = vec!["—".to_string(); 21];
        c.supplement(&mut d);
        println!("{} {:x} {:?} {:?}", c.name, c.id, c.pci, d);
    }
}
