use crate::sensors::Board;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::*},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
#[derive(Default)]
struct Frames(VecDeque<(Instant, f64)>);
impl Frames {
    fn sample(&mut self, now: Instant) -> (f64, f64) {
        while self
            .0
            .front()
            .is_some_and(|x| now.duration_since(x.0).as_secs() >= 30)
        {
            self.0.pop_front();
        }
        let (n, sum) = self
            .0
            .iter()
            .rev()
            .take_while(|v| now.duration_since(v.0).as_millis() < 1000)
            .fold((0, 0.), |(n, t), v| (n + 1, t + v.1));
        if n == 0 {
            return (0., 0.);
        }
        let fps = 1000. * n as f64 / sum;
        if self.0.len() < 100 {
            return (fps, 0.);
        }
        let mut dt: Vec<_> = self.0.iter().map(|s| s.1).collect();
        let k = dt.len().div_ceil(100);
        dt.select_nth_unstable_by(k - 1, |a, b| b.total_cmp(a));
        (fps, 1000. * k as f64 / dt[..k].iter().sum::<f64>())
    }
}
#[derive(Clone)]
pub struct Sample {
    pub data: Vec<String>,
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
    frames: Mutex<HashMap<String, Frames>>,
}
fn pm() -> Option<Command> {
    let f = std::env::current_exe()
        .ok()?
        .with_file_name("PresentMon.exe");
    if format!("{:x}", Sha256::digest(std::fs::read(&f).ok()?))
        != "809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a"
    {
        return None;
    }
    let mut cmd = Command::new(f);
    cmd.args([
        "--session_name",
        &format!("PulseHUD2_{}", std::process::id()),
    ])
    .creation_flags(0x08000000)
    .stderr(Stdio::null())
    .stdout(Stdio::null());
    Some(cmd)
}
impl Engine {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            last: Mutex::new(Sample {
                data: vec!["—".into(); 19],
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
        })
    }
    pub fn target(&self, id: u32) {
        if self.pid.load(Relaxed) != id {
            let mut lock = self.frames.lock().unwrap();
            self.pid.store(id, Release);
            lock.clear();
        }
    }
    fn read_frames(self: &Arc<Self>) -> Option<Child> {
        let mut c = pm()?
            .args([
                "--output_stdout",
                "--no_console_stats",
                "--v1_metrics",
                "--stop_existing_session",
            ])
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let out = c.stdout.take()?;
        let e = self.clone();
        thread::spawn(move || {
            let mut col = 9;
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let mut it = line.split(',');
                let _ = it.next();
                let id = it.next().unwrap_or("");
                if id == "ProcessID" {
                    col = line
                        .split(',')
                        .position(|x| x.eq_ignore_ascii_case("msBetweenPresents"))
                        .unwrap_or(9);
                    continue;
                }
                let pid = e.pid.load(Acquire);
                if pid == 0 || id.parse::<u32>().ok() != Some(pid) {
                    continue;
                }
                let Some(chain) = it.next() else { continue };
                let Some(ms) = line.split(',').nth(col).and_then(|v| v.parse::<f64>().ok()) else {
                    continue;
                };
                if !(0.001..60000.).contains(&ms) {
                    continue;
                }
                let mut db = e.frames.lock().unwrap();
                if pid != e.pid.load(Acquire) {
                    continue;
                }
                if let Some(s) = e.recording.lock().unwrap().as_mut() {
                    s.frame(chain, ms);
                }
                let q = &mut db.entry(chain.to_string()).or_default().0;
                q.push_back((Instant::now(), ms));
                if q.len() > 120000 {
                    q.pop_front();
                }
            }
        });
        Some(c)
    }
    pub fn start(self: &Arc<Self>) -> thread::JoinHandle<()> {
        let e = self.clone();
        thread::spawn(move || {
            let mut b = unsafe { Board::open() };
            let mut child: Option<Child> = None;
            let mut retry = Instant::now();
            let close = |child: &mut Option<Child>| {
                if let Some(mut c) = child.take() {
                    if let Some(mut cmd) = pm() {
                        let _ = cmd.arg("--terminate_existing_session").status();
                    }
                    if c.try_wait().ok().flatten().is_none() {
                        let _ = c.kill();
                    }
                    let _ = c.wait();
                }
            };
            while !e.stop.load(Relaxed) {
                let now = Instant::now();
                if e.pause.load(Relaxed) {
                    close(&mut child);
                    retry = now;
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
                if child
                    .as_mut()
                    .is_some_and(|c| c.try_wait().ok().flatten().is_some())
                {
                    child = None;
                }
                if child.is_none() && now >= retry {
                    child = e.read_frames();
                    retry = now + Duration::from_secs(15);
                }
                let (mut d, status) = unsafe { b.sample() };
                let mut db = e.frames.lock().unwrap();
                let pid = e.pid.load(Acquire);
                let time = Instant::now();
                let best = db
                    .values_mut()
                    .map(|q| q.sample(time))
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                db.retain(|_, q| !q.0.is_empty());
                if let Some(s) = e.recording.lock().unwrap().as_mut() {
                    s.flush();
                    s.hardware(&d);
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
                        status,
                        pm: child.is_some(),
                        seq: v.seq + 1,
                        pid,
                    };
                }
                while now.elapsed().as_millis() < (e.interval.load(Relaxed) as u128)
                    && !e.pause.load(Relaxed)
                    && !e.stop.load(Relaxed)
                {
                    thread::sleep(Duration::from_millis(10));
                }
            }
            close(&mut child);
        })
    }
}
#[test]
fn stats() {
    let mut q = Frames::default();
    let n = Instant::now();
    for i in 0..100 {
        q.0.push_back((n, if i == 0 { 20. } else { 10. }));
    }
    let (a, b) = q.sample(n);
    assert!((a - 99.01).abs() < 0.01 && b == 50.);
    assert_eq!(q.sample(n + Duration::from_secs(31)), (0., 0.));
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
        }
        if i == 13 {
            e.pause.store(false, Relaxed);
        }
        let sample = e.last.lock().unwrap();
        log += &format!(
            "{} {} {} {:?}\n",
            sample.seq, sample.pm, sample.status, sample.data
        );
    }
    e.stop.store(true, Relaxed);
    t.join().unwrap();
    std::fs::write(
        std::env::current_exe()
            .unwrap()
            .with_file_name("engine.log"),
        log,
    )
    .unwrap();
}
