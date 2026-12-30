use std::{collections::BTreeSet, fs, path::PathBuf};
pub const RATES: [u32; 5] = [100, 250, 500, 1000, 2000];
pub const POS: [&str; 6] = [
    "顶部居中",
    "左上角",
    "右上角",
    "底部居中",
    "左下角",
    "右下角",
];
pub const GROUPS: [(&str, &[usize]); 5] = [
    ("FPS", &[0, 1]),
    ("GPU", &[2, 3, 4, 5, 15, 16, 19]),
    ("CPU", &[6, 7, 8, 9, 17]),
    ("RAM", &[10, 11, 12, 18, 20]),
    ("时间", &[13, 14]),
];
pub const LABELS: [&str; 21] = [
    "帧率",
    "1% Low",
    "使用率",
    "温度",
    "核心频率",
    "电压",
    "使用率",
    "温度",
    "核心频率",
    "核心电压",
    "已用内存",
    "总容量",
    "使用率",
    "游戏时长",
    "系统时间",
    "热点温度",
    "显存频率",
    "封装功耗",
    "内存时钟",
    "显卡功耗",
    "专用显存",
];
pub const SHORT: [&str; 21] = [
    "FPS", "1% LOW", "", "", "", "", "", "", "", "", "已用", "总量", "", "运行", "时间", "热点",
    "显存", "CPU W", "MCLK", "GPU W", "VRAM",
];
pub struct Config {
    pub rate: usize,
    pub mode: usize,
    pub gpu: usize,
    pub updates: bool,
    pub pos: usize,
    pub auto: bool,
    pub enabled: bool,
    pub fields: [bool; 21],
    pub style: usize,
    pub size: usize,
    pub alpha: usize,
    pub rules: [BTreeSet<String>; 2],
}
impl Default for Config {
    fn default() -> Self {
        Self {
            rate: 2,
            mode: 0,
            gpu: 0,
            updates: false,
            pos: 0,
            auto: true,
            enabled: true,
            fields: std::array::from_fn(|i| i < 15),
            style: 0,
            size: 1,
            alpha: 2,
            rules: Default::default(),
        }
    }
}
impl Config {
    pub fn path(name: &str) -> PathBuf {
        #[cfg(test)]
        if name == "sessions.tsv" {
            return PathBuf::from("target/test-sessions.tsv");
        }
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join("PulseHUD")
            .join(name)
    }
    pub fn load() -> Self {
        let data = fs::read_to_string(Self::path("pulse3.ini"))
            .or_else(|_| fs::read_to_string(Self::path("pulse2.ini")))
            .or_else(|_| fs::read_to_string(Self::path("rules.ini")))
            .unwrap_or_default();
        Self::parse(&data)
    }
    fn parse(d: &str) -> Self {
        let mut s = Config::default();
        let mut lines = d.trim_start_matches('\u{feff}').lines();
        let index = |v: Option<&str>, n: usize, def: usize| {
            v.and_then(|v| v.parse::<usize>().ok())
                .filter(|v| *v < n)
                .unwrap_or(def)
        };
        s.rate = index(lines.next(), 5, 2);
        s.pos = index(lines.next(), 6, 0);
        s.auto = !lines
            .next()
            .is_some_and(|x| x.eq_ignore_ascii_case("false"));
        s.enabled = !lines
            .next()
            .is_some_and(|x| x.eq_ignore_ascii_case("false"));
        for l in lines {
            if let Some(v) = l.strip_prefix('@') {
                let mut p = v.split(',');
                for (i, b) in p.next().unwrap_or("").bytes().take(21).enumerate() {
                    s.fields[i] = b == b'1'
                }
                s.style = index(p.next(), 3, 0);
                s.size = index(p.next(), 4, 1);
                s.alpha = index(p.next(), 4, 2);
                s.mode = index(p.next(), 3, 0);
                s.gpu = index(p.next(), usize::MAX, 0);
                if s.gpu < 193 {
                    s.gpu = 0;
                }
                s.updates = p.next() == Some("true");
            } else if l.starts_with(['+', '-']) && l.to_lowercase().ends_with(".exe") {
                s.rules[l.starts_with('+') as usize].insert(l[1..].to_lowercase());
            }
        }
        s
    }
    fn encode(&self) -> String {
        let mut s = format!(
            "{}\n{}\n{}\n{}\n@{},{},{},{},{},{},{}\n",
            self.rate,
            self.pos,
            self.auto,
            self.enabled,
            self.fields
                .iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>(),
            self.style,
            self.size,
            self.alpha,
            self.mode,
            self.gpu,
            self.updates
        );
        for (i, set) in self.rules.iter().enumerate() {
            for n in set {
                s += &format!("{}{n}\n", ["-", "+"][i])
            }
        }
        s
    }
    pub fn save(&self) -> bool {
        let p = Self::path("pulse3.ini");
        let t = p.with_extension("tmp");
        fs::create_dir_all(p.parent().unwrap())
            .and_then(|_| fs::write(&t, self.encode()))
            .and_then(|_| fs::rename(t, p))
            .is_ok()
    }
    pub fn blocked(&self, n: &str) -> bool {
        n.is_empty() || self.rules[0].contains(n)
    }
    pub fn game(&self, n: &str, path: &str, full: bool, rendering: bool) -> bool {
        if self.blocked(n) {
            return false;
        }
        if self.rules[1].contains(n) {
            return true;
        }
        if !self.auto||!rendering||n.contains("launcher")||n.contains("crashreport")||"explorer dwm shellexperiencehost applicationframehost startmenuexperiencehost chrome msedge firefox brave opera vivaldi discord steam steamwebhelper obs64 vlc mpv potplayermini64 code devenv windowsterminal pulsehud codex wechat weixin qq msedgewebview2 wallpaper64 searchhost taskmgr wps winword excel powerpnt photoshop blender spotify".split_whitespace().any(|x|x==n.trim_end_matches(".exe")){return false}
        full || n.ends_with("-win64-shipping.exe")
            || n.ends_with("-win64-test.exe")
            || [
                "\\steamapps\\common\\",
                "\\epic games\\",
                "\\xboxgames\\",
                "\\gog galaxy\\games\\",
            ]
            .iter()
            .any(|v| path.contains(v))
    }
    pub fn scale(&self) -> f32 {
        [0.8, 1., 1.2, 1.4][self.size]
    }
    pub fn opacity(&self) -> u8 {
        [140, 179, 217, 255][self.alpha]
    }
    pub fn offset(&self, w: i32, h: i32, bw: i32, bh: i32) -> (i32, i32) {
        (
            match self.pos % 3 {
                0 => (w - bw) / 2,
                1 => 0,
                _ => w - bw,
            },
            if self.pos > 2 { h - bh } else { 0 },
        )
    }
}
#[test]
fn migrate() {
    let mut s =
        Config::parse("2\n5\nTrue\nTrue\n@111111111111111,1,2,3\n-abc.exe\n+abc.exe\n+d.exe");
    assert!(!s.game("abc.exe", "", true, true) && s.game("d.exe", "", false, false));
    assert_eq!(s.offset(200, 100, 80, 30), (120, 70));
    assert!(!s.fields[18]);
    for i in 0..21 {
        s.fields.fill(false);
        s.fields[i] = true;
        assert_eq!(Config::parse(&s.encode()).fields, s.fields);
    }
}
