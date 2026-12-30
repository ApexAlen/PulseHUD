use super::*;
use std::collections::{BTreeMap, HashMap};
#[derive(Default)]
pub struct Stats {
    pending: HashMap<u64, Vec<f64>>,
    pub incomplete: bool,
    pub start_qpc: i64,
    bins: BTreeMap<u64, u64>,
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
    "CPU 功耗 · W",
    "内存占用 · GiB",
];
impl Stats {
    pub fn begin() -> Self {
        Self {
            start_qpc: crate::trace::clock(),
            ..Default::default()
        }
    }
    pub fn frame(&mut self, chain: u64, ms: f64) {
        if let Some(q) = self.pending.get_mut(&chain) {
            q.push(ms)
        } else {
            self.pending.insert(chain, vec![ms]);
        }
    }
    pub fn flush(&mut self) {
        if self.pending.len() > 1 {
            self.incomplete = true;
        }
        if let Some((_, q)) = self
            .pending
            .drain()
            .max_by_key(|(key, q)| (q.len(), std::cmp::Reverse(*key)))
        {
            for ms in q {
                self.count += 1;
                self.total += ms;
                *self.bins.entry(ms.to_bits()).or_default() += 1;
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
        let name = format!(
            "{} · 应用提交{} · 有效 {:.1}s",
            name,
            if self.incomplete { " (不完整)" } else { "" },
            self.total / 1000.
        );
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
            slow += f64::from_bits(*ms) * take as f64;
            left -= take;
            if left == 0 {
                break;
            }
        }
        v.push(if self.count >= 100 {
            format!("{:.1}", 1000. * k as f64 / slow)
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
pub use crate::history::History;
#[test]
fn report() {
    let mut s = Stats::default();
    for _ in 0..99 {
        s.frame(1, 10.)
    }
    s.frame(1, 40.);
    s.frame(2, 500.);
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
