use super::*;
use std::collections::{BTreeMap, HashMap};
#[derive(Default)]
pub struct Stats {
    pending: HashMap<String, Vec<f64>>,
    bins: BTreeMap<u32, u64>,
    count: u64,
    total: f64,
    hw: [(f64, f64, u64); 8],
}
pub const LABELS: [&str; 12] = [
    "平均 FPS",
    "1% Low",
    "平均帧时间 · ms",
    "有效帧间隔数",
    "GPU 占用 · %",
    "GPU 温度 · °C",
    "GPU 热点 · °C",
    "显存频率 · MHz",
    "CPU 占用 · %",
    "CPU 温度 · °C",
    "CPU PPT · W",
    "内存占用 · GiB",
];
impl Stats {
    pub fn frame(&mut self, chain: &str, ms: f64) {
        if let Some(q) = self.pending.get_mut(chain) {
            q.push(ms)
        } else {
            self.pending.insert(chain.into(), vec![ms]);
        }
    }
    pub fn flush(&mut self) {
        if let Some((_, q)) = self.pending.drain().max_by_key(|(_, q)| q.len()) {
            for ms in q {
                self.count += 1;
                self.total += ms;
                *self
                    .bins
                    .entry((ms * 100.).round().max(1.) as u32)
                    .or_default() += 1;
            }
        }
    }
    pub fn hardware(&mut self, data: &[String]) {
        for ((sum, peak, n), i) in self.hw.iter_mut().zip([2, 3, 15, 16, 6, 7, 17, 10]) {
            if let Ok(x) = data[i]
                .trim_end_matches(|c: char| !c.is_ascii_digit())
                .parse::<f64>()
            {
                *sum += x;
                if *n == 0 || x > *peak {
                    *peak = x
                }
                *n += 1;
            }
        }
    }
    pub fn finish(mut self, name: &str, duration: u64) -> String {
        self.flush();
        let mut t: SYSTEMTIME = unsafe { zeroed() };
        unsafe { GetLocalTime(&mut t) };
        let mut v = vec![format!(
            "{}   ·   {:04}-{:02}-{:02}  {:02}:{:02}:{:02}  结束   ·   追踪 {:02}:{:02}:{:02}",
            name,
            t.wYear,
            t.wMonth,
            t.wDay,
            t.wHour,
            t.wMinute,
            t.wSecond,
            duration / 3600,
            duration / 60 % 60,
            duration % 60
        )];
        let n = self.count as f64;
        v.push(if n > 0. {
            format!("{:.1}", 1000. * n / self.total)
        } else {
            "—".into()
        });
        let k = self.count.div_ceil(100);
        let mut left = k;
        let mut slow = 0.;
        for (ms, num) in self.bins.iter().rev() {
            let take = left.min(*num);
            slow += *ms as f64 * take as f64;
            left -= take;
            if left == 0 {
                break;
            }
        }
        v.push(if self.count >= 100 {
            format!("{:.1}", 100000. * k as f64 / slow)
        } else {
            "—".into()
        });
        v.push(if n > 0. {
            format!("{:.2}", self.total / n)
        } else {
            "—".into()
        });
        v.push(self.count.to_string());
        for (sum, peak, num) in self.hw {
            v.push(if num > 0 {
                format!("{:.1}  /  {:.1}", sum / num as f64, peak)
            } else {
                "—".into()
            });
        }
        v.join("\t")
    }
}
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
#[derive(Default)]
pub struct History {
    pub rows: Vec<String>,
    pub index: usize,
    pub failed: bool,
    pub managing: bool,
    pub page: usize,
    path: PathBuf,
    locked: bool,
    original: Option<[u8; 32]>,
}
fn digest(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(data).into()
}
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
impl History {
    pub fn load() -> Self {
        #[cfg(test)]
        let dir = PathBuf::from("target/test-records");
        #[cfg(not(test))]
        let dir = match std::env::current_exe() {
            Ok(p) => p.with_file_name("Records"),
            Err(_) => {
                return Self {
                    failed: true,
                    locked: true,
                    ..Self::default()
                }
            }
        };
        Self::open(&dir, &Config::path("sessions.tsv"))
    }
    fn open(dir: &Path, legacy: &Path) -> Self {
        let mut h = Self {
            path: dir.join("sessions.tsv"),
            ..Self::default()
        };
        let init = || -> io::Result<(Vec<String>, Option<[u8; 32]>)> {
            fs::create_dir_all(dir)?;
            let current = read(&h.path)?;
            let migrating = current.is_none();
            let Some(data) = (if migrating { read(legacy)? } else { current }) else {
                return Ok((vec![], None));
            };
            let rows: Vec<_> = std::str::from_utf8(&data)
                .map_err(|_| io::ErrorKind::InvalidData)?
                .lines()
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            if rows.iter().any(|s| s.split('\t').count() != 13) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            if migrating {
                // Same-volume upgrades move the old file. Across volumes keep the source intact.
                if fs::rename(legacy, &h.path).is_err() {
                    Self::write(&h.path, &data, None)?;
                }
            }
            Ok((rows, Some(digest(&data))))
        };
        match init() {
            Ok((rows, hash)) => {
                h.rows = rows;
                h.original = hash
            }
            Err(_) => {
                h.failed = true;
                h.locked = true
            }
        }
        h
    }
    fn write(path: &Path, data: &[u8], expected: Option<[u8; 32]>) -> io::Result<()> {
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)?;
        let commit = || -> io::Result<()> {
            file.write_all(data)?;
            file.sync_all()?;
            drop(file);
            if read(path)?.as_deref().map(digest) != expected {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(&tmp, path)
        };
        // Leave the live file intact on errors.
        let result = commit();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }
    pub fn save(&mut self) -> bool {
        let data = self.rows.join("\n");
        self.failed =
            self.locked || Self::write(&self.path, data.as_bytes(), self.original).is_err();
        if !self.failed {
            self.original = Some(digest(data.as_bytes()));
        }
        !self.failed
    }
    pub fn add(&mut self, row: String) {
        self.rows.insert(0, row);
        self.index = 0;
        self.page = 0;
        self.managing = false;
        self.save();
    }
    pub fn delete(&mut self, at: Option<usize>) -> bool {
        let mut old = std::mem::take(&mut self.rows);
        if let Some(i) = at {
            if i >= old.len() {
                self.rows = old;
                return false;
            }
            self.rows = old.clone();
            self.rows.remove(i);
        }
        if !self.save() {
            self.rows = std::mem::take(&mut old);
            return false;
        }
        if at.is_some_and(|i| i < self.index) {
            self.index -= 1;
        }
        self.index = self.index.min(self.rows.len().saturating_sub(1));
        self.page = self.page.min(self.rows.len().saturating_sub(1) / 8);
        true
    }
}
#[test]
fn history_lifetime() {
    let dir = PathBuf::from(format!(
        "target/history-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    let legacy = dir.join("legacy.tsv");
    let db = dir.join("Records");
    let row = |i| Stats::default().finish(&format!("game{i}.exe"), i);
    fs::write(&legacy, row(0)).unwrap();
    let load = || History::open(&db, &legacy);
    let mut h = load();
    for i in 1..=42 {
        h.add(row(i));
    }
    let mut h = load();
    assert_eq!(h.rows.len(), 43);
    assert!(h.rows.last().unwrap().starts_with("game0.exe"));
    assert!(h.delete(Some(1)));
    assert_eq!(load().rows.len(), 42);
    assert!(h.delete(None));
    assert!(load().rows.is_empty());
    fs::write(&h.path, "unexpected").unwrap();
    assert!(!h.save());
    assert!(load().failed);
    assert_eq!(fs::read_to_string(&h.path).unwrap(), "unexpected");
}
#[test]
fn report() {
    let mut s = Stats::default();
    for _ in 0..99 {
        s.frame("a", 10.)
    }
    s.frame("a", 40.);
    s.frame("b", 500.);
    let mut d = vec!["—".to_string(); 19];
    d[7] = "56.2°C".into();
    s.hardware(&d);
    d[7] = "60.2°C".into();
    s.hardware(&d);
    let row = s.finish("game.exe", 3610);
    let v: Vec<_> = row.split('\t').collect();
    assert_eq!(&v[1..5], ["97.1", "25.0", "10.30", "100"]);
    assert_eq!(v[10], "58.2  /  60.2");
    assert!(v[0].contains("01:00:10"));
    assert_eq!(
        Stats::default().finish("x", 0).split('\t').nth(2),
        Some("—")
    );
}
