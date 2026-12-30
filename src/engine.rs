use crate::sensors::Board;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::*},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
#[derive(Default)]
struct Frames(
    VecDeque<(Instant, f64)>,
    std::collections::BTreeMap<u64, usize>,
);
impl Frames {
    fn pop(&mut self) {
        if let Some((_, dt)) = self.0.pop_front() {
            let k = dt.to_bits();
            if let Some(n) = self.1.get_mut(&k) {
                *n -= 1;
                if *n == 0 {
                    self.1.remove(&k);
                }
            }
        }
    }
    fn push(&mut self, t: Instant, dt: f64) -> bool {
        self.0.push_back((t, dt));
        *self.1.entry(dt.to_bits()).or_default() += 1;
        if self.0.len() > 120000 {
            self.pop();
            return false;
        }
        true
    }
    fn sample(&mut self, now: Instant) -> (usize, f64, f64) {
        while self
            .0
            .front()
            .is_some_and(|x| now.saturating_duration_since(x.0).as_secs() >= 30)
        {
            self.pop();
        }
        let (n, sum) = self
            .0
            .iter()
            .rev()
            .take_while(|v| now.saturating_duration_since(v.0).as_secs() == 0)
            .fold((0usize, 0.), |(n, t), v| (n + 1, t + v.1));
        if n == 0 {
            return (0, 0., 0.);
        }
        let fps = 1000. * n as f64 / sum;
        if self.0.len() < 100 {
            return (n, fps, 0.);
        }
        let k = self.0.len().div_ceil(100);
        let mut left = k;
        let mut slow = 0.;
        for (&bits, &num) in self.1.iter().rev() {
            let take = left.min(num);
            slow += f64::from_bits(bits) * take as f64;
            left -= take;
            if left == 0 {
                break;
            }
        }
        (n, fps, 1000. * k as f64 / slow)
    }
}
#[derive(Clone)]
pub struct Sample {
    pub data: Vec<String>,
    pub sampled: Instant,
    pub status: String,
    pub pm: bool,
    pub seq: u64,
    pub pid: u32,
}
pub struct Engine {
    pub last: Mutex<Sample>,
    pub recording: Mutex<Option<crate::report::Stats>>,
    pub pause: AtomicBool,
    pub stop: AtomicBool,
    pub interval: AtomicU32,
    pid: AtomicU32,
    frames: Mutex<Db>,
    freq: i64,
    pub mode: AtomicU32,
    pub gpu: std::sync::atomic::AtomicUsize,
    pub drain: AtomicBool,
    pub preview: AtomicBool,
    pub reset: AtomicBool,
    worker: Mutex<Option<thread::Thread>>,
}
#[derive(Default)]
struct Db {
    epoch: i64,
    pending: HashMap<u32, (u64, i64)>,
    last: HashMap<u64, i64>,
    queues: HashMap<u64, Frames>,
    bad: bool,
}
impl Engine {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            last: Mutex::new(Sample {
                data: vec!["—".into(); 21],
                sampled: Instant::now(),
                status: "正在连接传感器".into(),
                pm: false,
                seq: 0,
                pid: 0,
            }),
            recording: Mutex::default(),
            pause: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            interval: AtomicU32::new(500),
            pid: AtomicU32::new(0),
            frames: Mutex::default(),
            freq: crate::trace::frequency(),
            mode: AtomicU32::new(0),
            gpu: std::sync::atomic::AtomicUsize::new(0),
            drain: AtomicBool::new(false),
            preview: AtomicBool::new(true),
            reset: AtomicBool::new(false),
            worker: Mutex::new(None),
        })
    }
    pub fn wake(&self) {
        if let Some(t) = self.worker.lock().unwrap().as_ref() {
            t.unpark()
        }
    }
    pub fn target(&self, id: u32) {
        if self.pid.load(Relaxed) != id {
            let mut lock = self.frames.lock().unwrap();
            self.pid.store(id, Release);
            self.wake();
            *lock = Db {
                epoch: crate::trace::clock(),
                ..Db::default()
            };
        }
    }
    pub fn finish(&self) {
        if !self.pause.load(Relaxed) {
            self.drain.store(true, Release);
            self.wake();
            let deadline = Instant::now() + Duration::from_millis(800);
            while self.drain.load(Acquire) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5))
            }
            let db = self.frames.lock().unwrap();
            if let Some(s) = self.recording.lock().unwrap().as_mut() {
                s.incomplete |= db.bad || self.drain.load(Acquire) || !db.pending.is_empty();
            }
        }
        self.target(0);
    }
    pub fn accepts(&self, id: u32) -> bool {
        id != 0 && id == self.pid.load(Acquire) && !self.pause.load(Relaxed)
    }
    pub fn event(&self, id: u32, tid: u32, stamp: i64, start: Result<u64, bool>) {
        let mut db = self.frames.lock().unwrap();
        if !self.accepts(id) || stamp < db.epoch {
            return;
        }
        let success = match start {
            Ok(chain) => {
                if db.pending.insert(tid, (chain, stamp)).is_some() {
                    db.bad = true;
                }
                return;
            }
            Err(ok) => ok,
        };
        let Some((chain, qpc)) = db.pending.remove(&tid) else {
            return;
        };
        if chain == 0 || !success {
            return;
        }
        let Some(prev) = db.last.insert(chain, qpc) else {
            return;
        };
        if qpc <= prev {
            db.last.insert(chain, prev);
            db.bad = true;
            return;
        }
        let ms = (qpc - prev) as f64 * 1000. / self.freq as f64;
        let age = (crate::trace::clock() - qpc).max(0) as f64 / self.freq as f64;
        let Some(time) = Instant::now().checked_sub(Duration::from_secs_f64(age)) else {
            return;
        };
        if !db.queues.entry(chain).or_default().push(time, ms) {
            db.bad = true
        }
        if let Some(s) = self.recording.lock().unwrap().as_mut() {
            if prev >= s.start_qpc {
                s.frame(chain, ms);
            }
        }
    }
    pub fn start(self: &Arc<Self>) -> thread::JoinHandle<()> {
        let e = self.clone();
        thread::spawn(move || {
            *e.worker.lock().unwrap() = Some(thread::current());
            let mut board = None;
            let mut trace = None;
            let mut trace_pid = 0;
            let mut retry = Instant::now();
            while !e.stop.load(Relaxed) {
                let now = Instant::now();
                if e.drain.load(Acquire) {
                    drop(trace.take());
                    retry = now;
                    e.drain.store(false, Release);
                    continue;
                }
                if e.pause.load(Relaxed) {
                    if let Some(b) = board.as_mut() {
                        Board::reset(b);
                    }
                    *e.frames.lock().unwrap() = Db {
                        epoch: crate::trace::clock(),
                        ..Db::default()
                    };
                    trace = None;
                    retry = now;
                    thread::park_timeout(Duration::from_millis(500));
                    continue;
                }
                let requested = e.pid.load(Acquire);
                let needed = requested != 0;
                if e.reset.swap(false, AcqRel) {
                    board = None;
                    trace = None;
                    retry = now;
                    let mut db = e.frames.lock().unwrap();
                    *db = Db {
                        epoch: crate::trace::clock(),
                        bad: true,
                        ..Default::default()
                    };
                }
                if trace_pid != requested {
                    trace = None;
                    retry = now;
                    trace_pid = requested;
                }
                if !needed && !e.preview.load(Relaxed) {
                    trace = None;
                    retry = now;
                    if let Some(b) = board.as_mut() {
                        Board::reset(b);
                    }
                    thread::park_timeout(Duration::from_secs(1));
                    continue;
                }
                if !needed {
                    trace = None;
                    retry = now;
                }
                if needed && trace.is_none() && now >= retry {
                    trace = unsafe { crate::trace::Trace::open(e.clone(), requested) };
                    retry = now + Duration::from_secs(10);
                }
                let ok = trace.as_mut().is_some_and(|t| t.flush());
                let b = board.get_or_insert_with(|| unsafe { Board::open() });
                let locked = e.recording.lock().unwrap().is_some();
                let (mut d, status) = unsafe { b.sample(e.gpu.load(Relaxed), locked, requested) };
                let mut db = e.frames.lock().unwrap();
                let pid = e.pid.load(Acquire);
                if pid != requested {
                    drop(db);
                    continue;
                }
                let time = Instant::now();
                if !ok && pid != 0 && needed {
                    db.bad = true;
                    db.queues.clear();
                    db.last.clear();
                    db.pending.clear();
                    if trace.is_some() {
                        drop(db);
                        trace = None;
                        retry = now;
                        continue;
                    }
                }
                let mut best = None;
                let mut rank = (0usize, std::cmp::Reverse(u64::MAX));
                db.queues.retain(|key, q| {
                    let (n, fps, low) = q.sample(time);
                    let k = (n, std::cmp::Reverse(*key));
                    if n > 0 && k > rank {
                        best = Some((fps, low));
                        rank = k;
                    }
                    !q.0.is_empty()
                });
                if let Some(s) = e.recording.lock().unwrap().as_mut() {
                    s.incomplete |= db.bad;
                    s.flush();
                    if pid != 0 && locked && !e.pause.load(Relaxed) {
                        s.hardware(&d);
                    }
                }
                drop(db);
                if let Some((fps, low)) = best {
                    if fps > 0. {
                        d[0] = format!("{fps:.0}")
                    }
                    if low > 0. {
                        d[1] = format!("{low:.1}")
                    }
                }
                {
                    let mut v = e.last.lock().unwrap();
                    *v = Sample {
                        data: d,
                        sampled: Instant::now(),
                        status,
                        pm: ok,
                        seq: v.seq + 1,
                        pid,
                    };
                }
                crate::wake();
                let period = if e.recording.lock().unwrap().is_none() {
                    e.interval
                        .load(Relaxed)
                        .max([0, 500, 1000][e.mode.load(Relaxed).min(2) as usize])
                } else {
                    e.interval.load(Relaxed)
                };
                thread::park_timeout(
                    Duration::from_millis(period as u64).saturating_sub(now.elapsed()),
                );
            }
        })
    }
}
#[test]
fn stats() {
    let mut q = Frames::default();
    let n = Instant::now();
    for i in 0..100 {
        q.push(n, if i == 0 { 20. } else { 10. });
    }
    let (_, a, b) = q.sample(n);
    assert!((a - 99.01).abs() < 0.01 && b == 50.);
    assert_eq!(q.sample(n + Duration::from_secs(31)), (0, 0., 0.));
}
#[cfg(test)]
#[test]
#[ignore = "Run only with an explicit desktop PID and local sensor driver"]
fn live_engine() {
    let pid: u32 = std::env::args()
        .find_map(|s| s.strip_prefix("pid-").and_then(|x| x.parse().ok()))
        .unwrap();
    let e = Engine::new();
    e.interval.store(250, Relaxed);
    e.target(pid);
    let t = e.start();
    let mut log = String::new();
    for i in 0..20 {
        thread::sleep(Duration::from_millis(500));
        if i == 10 {
            e.pause.store(true, Relaxed);
            e.target(0);
        }
        if i == 13 {
            e.pause.store(false, Relaxed);
            e.target(pid);
        }
        let sample = e.last.lock().unwrap();
        log += &format!(
            "{} {} {} {:?}\n",
            sample.seq, sample.pm, sample.status, sample.data
        );
    }
    e.stop.store(true, Relaxed);
    e.wake();
    t.join().unwrap();
    std::fs::write(
        std::env::current_exe()
            .unwrap()
            .with_file_name("engine.log"),
        log,
    )
    .unwrap();
}
#[cfg(test)]
#[test]
#[ignore]
fn reference() {
    run_reference(250, 0);
}
#[cfg(test)]
#[test]
#[ignore]
fn matrix() {
    for (mode, period) in [100, 250, 500, 1000, 2000].into_iter().enumerate() {
        run_reference(period, (mode % 3) as u32);
    }
}
#[cfg(test)]
fn run_reference(rate: u32, mode: u32) {
    use std::{
        io::Write,
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let mut child = Command::new(dir.join("dxcheck.exe"))
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let e = Engine::new();
    e.target(pid);
    e.interval.store(rate, Relaxed);
    e.mode.store(mode, Relaxed);
    *e.recording.lock().unwrap() = Some(Default::default());
    let t = e.start();
    for _ in 0..60 {
        thread::sleep(Duration::from_millis(50));
        if e.last.lock().unwrap().pm {
            break;
        }
    }
    assert!(e.last.lock().unwrap().pm);
    let clock = || unsafe {
        use windows_sys::Win32::System::Threading::*;
        let (mut a, mut b, mut k, mut u) = std::mem::zeroed();
        GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u);
        crate::sensors::ft(k) + crate::sensors::ft(u)
    };
    let tic = Instant::now();
    let cpu = clock();
    child.stdin.take().unwrap().write_all(b"go\n").unwrap();
    let result = child.wait_with_output().unwrap();
    let elapsed = tic.elapsed().as_secs_f64();
    let pct = (clock() - cpu) as f64
        / 100000.
        / elapsed
        / thread::available_parallelism().unwrap().get() as f64;
    e.finish();
    let row = e
        .recording
        .lock()
        .unwrap()
        .take()
        .unwrap()
        .finish("dxcheck.exe", elapsed as u64);
    e.stop.store(true, Relaxed);
    e.wake();
    t.join().unwrap();
    let data = String::from_utf8(result.stdout).unwrap();
    let mut iter = data.lines().map(|v| v.parse::<i64>().unwrap());
    let freq = iter.next().unwrap() as f64;
    let ts: Vec<_> = iter.collect();
    let mut dt: Vec<_> = ts.windows(2).map(|p| (p[1] - p[0]) as f64 / freq).collect();
    dt.sort_by(|a, b| b.total_cmp(a));
    let k = dt.len().div_ceil(100);
    let avg = dt.len() as f64 / dt.iter().sum::<f64>();
    let low = k as f64 / dt[..k].iter().sum::<f64>();
    std::fs::write(
        dir.join("comparison.txt"),
        format!(
            "Reference: {} intervals, {avg:.3} FPS, {low:.3} low\n{row}\n",
            dt.len()
        ),
    )
    .unwrap();
    std::fs::write(dir.join(format!("rate-{rate}.txt")),format!("period {rate} ms, mode {mode}, engine CPU {pct:.4}%, {elapsed:.3} s, reference FPS {avg:.4}, low {low:.4}\n{row}")).unwrap();
    let v: Vec<_> = row.split('\t').collect();
    assert_eq!(dt.len(), 300);
    assert_eq!(v[4], "300");
    assert!(!v[0].contains("不完整"));
    assert!((v[1].parse::<f64>().unwrap() - avg).abs() < 0.2);
    assert!((v[2].parse::<f64>().unwrap() - low).abs() < 0.2);
}

#[test]
fn replay() {
    let e = Engine::new();
    e.target(7);
    let base = crate::trace::clock();
    let step = e.freq / 100;
    let submit = |pid, t, ok| {
        e.event(pid, 1, t, Ok(12));
        e.event(pid, 1, t + 1, Err(ok));
    };
    submit(9, base, true);
    submit(7, base, true);
    submit(7, base + step, false);
    submit(7, base + 2 * step, true);
    assert_eq!(e.frames.lock().unwrap().queues[&12].0.len(), 1);
    let ms = e.frames.lock().unwrap().queues[&12].0[0].1;
    assert!((ms - 20.).abs() < 0.01);
    e.target(0);
    e.target(7);
    submit(7, base + step * 500, true);
    assert!(e.frames.lock().unwrap().queues.is_empty());
}

#[test]
fn rolling_exact() {
    let mut q = Frames::default();
    let start = Instant::now();
    let mut baseline = vec![];
    for n in 0..20001u64 {
        let ms = if n % 113 == 0 {
            22.1234
        } else {
            (n % 89) as f64 / 100. + 1.
        };
        let t = start + Duration::from_millis(n * 2);
        q.push(t, ms);
        baseline.push((t, ms));
        if n % 317 == 0 {
            baseline.retain(|(v, _)| t.duration_since(*v) < Duration::from_secs(30));
            let mut sorted: Vec<_> = baseline.iter().map(|v| v.1).collect();
            sorted.sort_by(|a, b| b.total_cmp(a));
            let k = sorted.len().div_ceil(100);
            let low = if sorted.len() < 100 {
                0.
            } else {
                1000. * k as f64 / sorted[..k].iter().sum::<f64>()
            };
            let (count, _, measured) = q.sample(t);
            assert_eq!(count, (n as usize + 1).min(500));
            assert!((low - measured).abs() < 1e-7);
        }
    }
}
