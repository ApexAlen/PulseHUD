use crate::{engine::Engine, sensors::wide};
use std::{
    mem::{size_of, zeroed},
    ptr::null,
    sync::Arc,
    thread,
};
use windows_sys::{
    core::GUID,
    Win32::System::{Diagnostics::Etw::*, Performance::*},
};
const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
pub fn clock() -> i64 {
    unsafe {
        let mut v = 0;
        QueryPerformanceCounter(&mut v);
        v
    }
}
pub fn frequency() -> i64 {
    unsafe {
        let mut v = 0;
        QueryPerformanceFrequency(&mut v);
        v.max(1)
    }
}
#[repr(C)]
struct Props {
    p: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}
pub struct Trace {
    h: CONTROLTRACE_HANDLE,
    props: Box<Props>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Trace {
    pub unsafe fn open(e: Arc<Engine>, pid: u32) -> Option<Self> {
        let mut t = Self {
            h: zeroed(),
            props: Box::new(zeroed()),
            thread: None,
        };
        let mut name = wide(&format!("PulseHUD3-{}", std::process::id()));
        let p = &mut t.props.p;
        p.Wnode.BufferSize = size_of::<Props>() as u32;
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.Wnode.ClientContext = 1;
        p.BufferSize = 16;
        p.FlushTimer = 1;
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        p.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        if StartTraceW(&mut t.h, name.as_ptr(), p) != 0 {
            t.h.Value = 0;
            return None;
        }
        let mut filter = EVENT_FILTER_DESCRIPTOR {
            Ptr: (&pid as *const u32) as u64,
            Size: 4,
            Type: EVENT_FILTER_TYPE_PID,
        };
        let mut params: ENABLE_TRACE_PARAMETERS = zeroed();
        params.Version = 2;
        params.EnableFilterDesc = &mut filter;
        params.FilterDescCount = 1;
        let enable = |g: &GUID, mask: u64| {
            EnableTraceEx2(
                t.h,
                g,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                5,
                mask,
                0,
                1000,
                &params,
            ) == 0
                || EnableTraceEx2(
                    t.h,
                    g,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    5,
                    mask,
                    0,
                    1000,
                    null(),
                ) == 0
        };
        if !enable(&DXGI, 2) {
            return None;
        }
        let _ = enable(&D3D9, 0);
        let mut log: EVENT_TRACE_LOGFILEW = zeroed();
        log.LoggerName = name.as_mut_ptr();
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME
            | PROCESS_TRACE_MODE_EVENT_RECORD
            | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        log.Anonymous2.EventRecordCallback = Some(event);
        log.Context = Arc::as_ptr(&e) as *mut _;
        let reader = OpenTraceW(&mut log);
        if reader.Value == u64::MAX {
            return None;
        }
        t.thread = Some(thread::spawn(move || {
            let _name = name;
            ProcessTrace(&reader, 1, null(), null());
            CloseTrace(reader);
            drop(e);
        }));
        Some(t)
    }
    pub fn flush(&mut self) -> bool {
        unsafe {
            ControlTraceW(self.h, null(), &mut self.props.p, EVENT_TRACE_CONTROL_FLUSH) == 0
                && self.props.p.EventsLost == 0
                && self.props.p.RealTimeBuffersLost == 0
        }
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        unsafe {
            if self.h.Value != 0
                && ControlTraceW(self.h, null(), &mut self.props.p, EVENT_TRACE_CONTROL_STOP) == 0
            {
                if let Some(t) = self.thread.take() {
                    let _ = t.join();
                }
            }
        }
    }
}
unsafe extern "system" fn event(ptr: *mut EVENT_RECORD) {
    let r = &*ptr;
    let h = &r.EventHeader;
    let desc = &h.EventDescriptor;
    if desc.Version != 0 || r.UserContext.is_null() || r.UserData.is_null() {
        return;
    }
    let same = |g: GUID| {
        h.ProviderId.data1 == g.data1
            && h.ProviderId.data2 == g.data2
            && h.ProviderId.data3 == g.data3
            && h.ProviderId.data4 == g.data4
    };
    let legacy = matches!(desc.Id, 1 | 2) && same(D3D9);
    if !legacy && !(matches!(desc.Id, 42 | 43) && same(DXGI)) {
        return;
    }
    let e = &*(r.UserContext as *const Engine);
    if !e.accepts(h.ProcessId) {
        return;
    }
    let bytes = std::slice::from_raw_parts(r.UserData as *const u8, r.UserDataLength as usize);
    let width = if h.Flags as u32 & EVENT_HEADER_FLAG_32_BIT_HEADER != 0 {
        4
    } else {
        8
    };
    let decoded = if legacy && desc.Id == 1 {
        bytes.get(..width).map(|p| {
            let mut a = [0u8; 8];
            a[..width].copy_from_slice(p);
            Ok(u64::from_le_bytes(a) | (1u64 << 63))
        })
    } else {
        decode(if legacy { 43 } else { desc.Id }, width, bytes)
    };
    if let Some(start) = decoded {
        e.event(h.ProcessId, h.ThreadId, h.TimeStamp, start);
    }
}
fn decode(id: u16, width: usize, data: &[u8]) -> Option<Result<u64, bool>> {
    let u32at = |n| Some(u32::from_le_bytes(data.get(n..n + 4)?.try_into().ok()?));
    match id {
        42 => {
            let chain = if width == 4 {
                u32at(0)? as u64
            } else {
                u64::from_le_bytes(data.get(..8)?.try_into().ok()?)
            };
            Some(Ok(if u32at(width)? & 1 == 0 { chain } else { 0 }))
        }
        43 => Some(Err(u32at(0)? == 0)),
        _ => None,
    }
}
#[test]
fn decode_events() {
    assert_eq!(
        decode(42, 8, &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        Some(Ok(1))
    );
    assert_eq!(decode(42, 4, &[2, 0, 0, 0, 1, 0, 0, 0]), Some(Ok(0)));
    assert_eq!(decode(42, 8, &[1, 2]), None);
    assert_eq!(decode(43, 8, &[1, 0, 0, 0]), Some(Err(false)));
}
