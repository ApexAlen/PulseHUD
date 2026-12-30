use super::*;
pub const W: i32 = 1040;
pub const H: i32 = 666;
pub const BG: u32 = 0x0c121c;
const PANEL: u32 = 0x182434;
const TILE: u32 = 0x1c2a3b;
const TEXT: u32 = 0xf0f5ff;
const MUTED: u32 = 0x99aec5;
const ACC: u32 = 0x62e7bf;
const COLORS: [u32; 5] = [ACC, 0x7acbff, 0xffbf82, 0xc8aaff, 0xb2cbe3];
fn rgb(n: u32) -> u32 {
    n.swap_bytes() >> 8
}
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
// Paint once per state. The cached 32-bit DIB includes the surrounding panel color.
const SW: usize = 46;
const SH: usize = 24;
fn blend(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let channel = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        (x + (y - x) * t).round() as u32
    };
    channel(16) << 16 | channel(8) << 8 | channel(0)
}
fn switch_pixels(state: usize) -> [u32; SW * SH] {
    let (rim, top, bottom) = match state {
        1 => (0x8af4d4, 0x65e9c3, 0x41cda5),
        2 => (0x465a72, 0x26364b, 0x1c2a3b),
        3 => (0x976846, 0x382b24, 0x2b231f),
        _ => (0x53667e, 0x34465c, 0x29394d),
    };
    std::array::from_fn(|i| {
        let x = (i % SW) as f32 + 0.5;
        let y = (i / SW) as f32 + 0.5 - 12.;
        let dist = (x - x.clamp(12., 34.)).hypot(y);
        let mut c = blend(BG, rim, 11.5 - dist);
        c = blend(c, blend(top, bottom, (y + 10.) / 20.), 10.5 - dist);
        if state >= 2 {
            for p in [16., 23., 30.] {
                c = blend(
                    c,
                    if state == 2 { MUTED } else { 0xffbf82 },
                    2. - (x - p).hypot(y),
                );
            }
        } else {
            let dx = x - if state == 1 { 34. } else { 12. };
            c = blend(c, 0x071421, (10. - dx.hypot(y - 0.8)).clamp(0., 1.) * 0.28);
            let knob = blend(
                0xffffff,
                if state == 1 { 0xedfff9 } else { 0xdbe6f5 },
                (y + 8.) / 16.,
            );
            c = blend(c, knob, 8.5 - dx.hypot(y));
        }
        c
    })
}
unsafe fn startup_switch(dc: HDC, state: usize) {
    static CACHE: [std::sync::OnceLock<[u32; SW * SH]>; 4] =
        [const { std::sync::OnceLock::new() }; 4];
    let px = CACHE[state].get_or_init(|| switch_pixels(state));
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = 40;
    info.bmiHeader.biWidth = SW as i32;
    info.bmiHeader.biHeight = -(SH as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    SetDIBitsToDevice(
        dc,
        581,
        282,
        SW as u32,
        SH as u32,
        0,
        0,
        0,
        SH as u32,
        px.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
    );
}
struct Fonts(std::collections::HashMap<i32, HFONT>);
impl Drop for Fonts {
    fn drop(&mut self) {
        for f in self.0.values() {
            unsafe {
                DeleteObject(*f);
            }
        }
    }
}
thread_local! {static FONTS:RefCell<Fonts>=RefCell::new(Fonts(Default::default()));}
pub unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    let b = GetStockObject(DC_BRUSH);
    SetDCBrushColor(dc, rgb(c));
    FillRect(dc, &r, b);
}
unsafe fn txt(dc: HDC, mut r: RECT, s: &str, sz: i32, c: u32, align: u32) {
    let f = FONTS.with(|fonts| {
        *fonts.borrow_mut().0.entry(sz).or_insert_with(|| {
            CreateFontW(
                -sz,
                0,
                0,
                0,
                if sz >= 16 { 600 } else { 500 },
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide("Microsoft YaHei UI").as_ptr(),
            )
        })
    });
    let old = SelectObject(dc, f);
    SetBkMode(dc, 1);
    SetTextColor(dc, rgb(c));
    let w = wide(s);
    DrawTextW(
        dc,
        w.as_ptr(),
        -1,
        &mut r,
        align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
    SelectObject(dc, old);
}
unsafe fn label(dc: HDC, x: i32, y: i32, w: i32, s: &str, sz: i32, c: u32) {
    txt(dc, rect(x, y, w, 28), s, sz, c, DT_LEFT)
}
fn tag_width(i: usize) -> i32 {
    if i == 1 {
        64
    } else {
        SHORT[i].len() as i32 * 5 + 15
    }
}
fn field_width(i: usize) -> i32 {
    match i {
        0 => 52,
        1 => 60,
        2 | 6 | 12 => 54,
        3 | 7 | 15 => 69,
        13 | 14 | 20 => 89,
        _ => 82,
    }
}
fn bar_parts(c: &Config, d: &[String]) -> Vec<(usize, String, i32, bool)> {
    let mut v = vec![];
    for (g, (group, ids)) in GROUPS.iter().enumerate() {
        if !ids.iter().any(|i| c.fields[*i]) {
            continue;
        }
        if !v.is_empty() {
            v.push((g, String::new(), 18, true));
        }
        if (1..=3).contains(&g) {
            v.push((g, group.to_string(), 46, true));
        }
        for &i in *ids {
            if !c.fields[i] {
                continue;
            }
            let t = SHORT[i];
            if !t.is_empty() {
                v.push((g, t.into(), tag_width(i), true));
            }
            let size = field_width(i);
            v.push((
                g,
                if d[i] == "—" && t.is_empty() {
                    match i {
                        2 | 6 | 12 => "— %",
                        3 | 7 => "— °C",
                        4 | 8 => "— MHz",
                        _ => "— V",
                    }
                    .into()
                } else {
                    d[i].clone()
                },
                size,
                false,
            ));
        }
    }
    v
}
#[test]
fn geometry() {
    let mut c = Config::default();
    let d = vec!["—".into(); 21];
    for j in 0..=21 {
        c.fields = std::array::from_fn(|i| i < j);
        assert_eq!(
            dimensions(&c, &d).0,
            20 + bar_parts(&c, &d).iter().map(|p| p.2).sum::<i32>()
        );
    }
}
fn dimensions(c: &Config, d: &[String]) -> (i32, i32) {
    let _ = d;
    let mut w = 20;
    for (g, (_, ids)) in GROUPS.iter().enumerate() {
        if !ids.iter().any(|&i| c.fields[i]) {
            continue;
        }
        if w > 20 {
            w += 18
        }
        if (1..=3).contains(&g) {
            w += 46
        }
        for &i in *ids {
            if c.fields[i] {
                w += field_width(i);
                if !SHORT[i].is_empty() {
                    w += tag_width(i)
                }
            }
        }
    }
    (w, 38)
}
pub fn bar_size(c: &Config, d: &[String], width: i32) -> (i32, i32) {
    let (w, h) = dimensions(c, d);
    (
        ((w as f32 * c.scale()) as i32).min(width),
        (h as f32 * c.scale()) as i32,
    )
}
pub unsafe fn bar(dc: HDC, r: RECT, c: &Config, d: &[String], preview: bool) {
    let mut bg = [0x0e1622, 0x000000, 0xf3f7fa][c.style];
    if preview {
        let a = c.opacity() as u32;
        let mut v = 0;
        for bit in [0, 8, 16] {
            v |=
                ((((bg >> bit) & 255) * a + ((0x304760u32 >> bit) & 255) * (255 - a)) / 255) << bit;
        }
        bg = v;
    }
    fill(dc, r, bg);
    let (natural, _) = dimensions(c, d);
    let scale = (r.right - r.left) as f32 / natural as f32;
    let mut x = 10;
    for (g, s, w, tag) in bar_parts(c, d) {
        let left = r.left + (x as f32 * scale).round() as i32;
        let width = ((x + w) as f32 * scale).round() as i32 + r.left - left;
        if s.is_empty() {
            fill(
                dc,
                rect(left + width / 2, r.top + 8, 1, r.bottom - r.top - 16),
                0x61738a,
            );
        } else {
            let col = if tag {
                [COLORS[g], TEXT, 0x046456][c.style]
            } else if c.style == 2 {
                BG
            } else {
                TEXT
            };
            let size = ((if tag { 14. } else { 16. }) * scale).round() as i32;
            txt(
                dc,
                rect(left, r.top, width, r.bottom - r.top),
                &s,
                size.max(7),
                col,
                DT_CENTER,
            );
        }
        x += w;
    }
}
impl App {
    unsafe fn button(&mut self, dc: HDC, id: usize, r: RECT, s: &str, on: bool) {
        self.hits.push((r, id));
        fill(dc, r, if on { ACC } else { TILE });
        txt(dc, r, s, 14, if on { BG } else { TEXT }, DT_CENTER);
    }
    pub unsafe fn draw(&mut self, dc: HDC) {
        self.hits.clear();
        let c = &self.cfg;
        fill(dc, rect(0, 0, W, H), BG);
        label(dc, 26, 18, 154, "Pulse HUD", 25, TEXT);
        label(dc, 174, 21, 141, "3.0.1", 14, ACC);
        fill(dc, rect(24, 64, 992, 1), 0x29384c);
        let on = c.enabled;
        let auto = c.auto;
        self.button(
            dc,
            30,
            rect(319, 14, 142, 38),
            "监控与显示",
            !self.rules && !self.stats_tab,
        );
        self.button(dc, 31, rect(465, 14, 126, 38), "游戏规则", self.rules);
        self.button(
            dc,
            32,
            rect(751, 16, 126, 34),
            if on {
                "横条已开启"
            } else {
                "横条已关闭"
            },
            on,
        );
        self.button(
            dc,
            33,
            rect(885, 16, 131, 34),
            if auto {
                "自动识别游戏"
            } else {
                "手动匹配"
            },
            auto,
        );
        self.button(dc, 35, rect(596, 14, 132, 38), "性能统计", self.stats_tab);
        if self.stats_tab {
            self.draw_report(dc);
        } else if self.rules {
            self.draw_rules(dc);
        } else {
            let c = &self.cfg;
            let data = &self.data;
            let (w, h) = bar_size(c, data, self.sw);
            let preview = rect(24, 82, 992, 110);
            fill(dc, preview, 0x273b51);
            for i in 1..31 {
                fill(dc, rect(24 + i * 32, 82, 1, 110), 0x2e435a);
            }
            if c.fields.contains(&true) {
                let marker = w * 992 / self.sw;
                let (x, y) = c.offset(992, 110, marker, 5);
                fill(dc, rect(24 + x, 82 + y, marker, 5), ACC);
                let bw = w.min(966);
                let bh = h.min(48);
                bar(dc, rect((W - bw) / 2, 126 - bh / 2, bw, bh), c, data, true);
                txt(
                    dc,
                    rect(24, 154, 992, 26),
                    &format!(
                        "{}    ·    {} × {} px    ·    亮线标示实际位置",
                        POS[c.pos], w, h
                    ),
                    13,
                    0xd2e6ff,
                    DT_CENTER,
                );
            } else {
                txt(
                    dc,
                    preview,
                    "未选择指标，游戏横条已隐藏",
                    16,
                    TEXT,
                    DT_CENTER,
                )
            }
            let opts = [
                POS[c.pos].to_string(),
                ["深色彩色", "黑底白字", "浅色深字"][c.style].into(),
                format!("{}%", 80 + c.size * 20),
                format!("{}%", 55 + c.alpha * 15),
                format!("{} ms", RATES[c.rate]),
            ];
            for (i, s) in opts.iter().enumerate() {
                let x = 24 + i as i32 * 200;
                label(
                    dc,
                    x,
                    199,
                    179,
                    ["横条位置", "颜色主题", "显示比例", "不透明度", "刷新间隔"][i],
                    13,
                    MUTED,
                );
                self.button(
                    dc,
                    40 + i,
                    rect(x, 230, 192, 34),
                    &format!("{s}      ▾"),
                    false,
                );
            }
            label(dc, 24, 280, 393, "显示项目", 17, TEXT);
            label(
                dc,
                121,
                280,
                340,
                "点击指标切换显示，设置自动保存",
                13,
                MUTED,
            );
            let waiting = self.startup.pending.is_some();
            let (state, caption, color) = match (waiting, self.startup.enabled) {
                (true, _) => (2, "处理中", MUTED),
                (_, None) => (3, "重试", 0xffbf82),
                (_, Some(true)) => (1, "已开启", ACC),
                (_, Some(false)) => (0, "已关闭", MUTED),
            };
            if !waiting {
                self.hits.push((rect(422, 275, 218, 38), 80));
            }
            label(dc, 430, 280, 88, "开机自启动", 15, TEXT);
            txt(dc, rect(515, 280, 54, 28), caption, 13, color, DT_RIGHT);
            startup_switch(dc, state);
            for (i, s) in ["仅帧率", "默认", "全选", "全不选"].iter().enumerate() {
                self.button(dc, 50 + i, rect(657 + i as i32 * 91, 277, 86, 33), s, false);
            }
            for (g, (title, ids)) in GROUPS.iter().enumerate() {
                let y = 322 + g as i32 * 55;
                label(dc, 24, y + 9, 81, title, 16, COLORS[g]);
                for (j, &i) in ids.iter().enumerate() {
                    let stride = 918 / ids.len().max(6) as i32;
                    let x = 105 + j as i32 * stride;
                    let active = self.cfg.fields[i];
                    let r = rect(x, y, stride - 7, 48);
                    self.hits.push((r, i));
                    fill(dc, r, if active { PANEL } else { 0x121c28 });
                    fill(
                        dc,
                        rect(x, y + 5, 3, 38),
                        if active { COLORS[g] } else { 0x27384c },
                    );
                    label(
                        dc,
                        x + 11,
                        y - 2,
                        120,
                        LABELS[i],
                        12,
                        if active { COLORS[g] } else { MUTED },
                    );
                    label(
                        dc,
                        x + 11,
                        y + 17,
                        stride - 24,
                        &self.data[i],
                        16,
                        if active { TEXT } else { MUTED },
                    );
                    txt(
                        dc,
                        rect(x + stride - 37, y, 24, 26),
                        if active { "●" } else { "○" },
                        12,
                        if active { COLORS[g] } else { MUTED },
                        DT_CENTER,
                    );
                }
            }
        }
        fill(dc, rect(24, 603, 992, 1), 0x29384c);
        let paused = self.engine.pause.load(Relaxed);
        label(
            dc,
            24,
            611,
            660,
            &self.status,
            14,
            if paused { MUTED } else { ACC },
        );
        let mode = ["标准", "低功耗", "轻量"][self.cfg.mode];
        let g = self.cfg.gpu;
        let gpu = if g == 0 {
            "GPU 自动".to_owned()
        } else {
            format!(
                "{} · PCI {}",
                match g >> 40 {
                    0x10de => "NV",
                    0x1002 => "AMD",
                    0x8086 => "Intel",
                    _ => "GPU",
                },
                (g >> 8) & 255
            )
        };
        self.button(
            dc,
            82,
            rect(24, 638, 132, 25),
            &format!("模式 · {mode}"),
            false,
        );
        self.button(dc, 83, rect(164, 638, 124, 25), &gpu, false);
        self.button(
            dc,
            84,
            rect(296, 638, 116, 25),
            if self.updates.downloading() {
                "取消下载"
            } else if self.updates.pending.is_some() {
                "检查中…"
            } else {
                "检查更新"
            },
            false,
        );
        self.button(
            dc,
            85,
            rect(420, 638, 142, 25),
            "启动检查更新",
            self.cfg.updates,
        );
        if !self.saved {
            label(dc, 570, 635, 125, "配置保存失败", 13, 0xff9866);
        }
        self.button(
            dc,
            60,
            rect(712, 615, 102, 35),
            if paused {
                "恢复采集"
            } else {
                "暂停采集"
            },
            false,
        );
        self.button(dc, 61, rect(822, 615, 100, 35), "收起到托盘", false);
        self.button(dc, 62, rect(930, 615, 86, 35), "退出", false);
    }
    unsafe fn draw_report(&mut self, dc: HDC) {
        let n = self.history.len();
        let i = self.history.index;
        if self.history.managing {
            let page = self.history.page;
            label(
                dc,
                26,
                85,
                480,
                &format!("记录管理    ·    共 {} 条", n),
                23,
                TEXT,
            );
            self.button(dc, 201, rect(748, 82, 128, 36), "返回报告", true);
            if n > 0 {
                self.button(dc, 205, rect(888, 82, 128, 36), "清空全部", false);
            }
            let rows = self.history.rows(page * 8, 8);
            for j in 0..8 {
                let k = page * 8 + j;
                if k >= n {
                    break;
                }
                let y = 133 + j as i32 * 49;
                let Some(row) = rows.get(j).filter(|s| !s.is_empty()) else {
                    self.history.failed = true;
                    continue;
                };
                let mut parts = row.split('\t');
                let title = parts.next().unwrap();
                let fps = parts.next().unwrap();
                fill(dc, rect(24, y, 992, 43), PANEL);
                label(dc, 36, y + 4, 642, title, 15, TEXT);
                label(dc, 684, y + 4, 124, &format!("{} FPS", fps), 15, ACC);
                self.button(dc, 210 + j, rect(816, y + 5, 92, 33), "查看", true);
                self.button(dc, 220 + j, rect(918, y + 5, 86, 33), "删除", false);
            }
            if n == 0 {
                label(dc, 26, 150, 950, "暂无游戏记录", 18, MUTED);
            }
            label(
                dc,
                26,
                542,
                506,
                if self.history.failed {
                    "读写失败，请检查 Records 目录及文件完整性"
                } else {
                    "安装目录 / Records     ·     永久保留，直至手动删除"
                },
                15,
                ACC,
            );
            if self.history.failed {
                self.button(dc, 204, rect(510, 542, 100, 34), "重试保存", false);
            }
            label(
                dc,
                625,
                542,
                150,
                &format!("{} / {} 页", page + 1, n.div_ceil(8).max(1)),
                15,
                TEXT,
            );
            self.button(dc, 202, rect(778, 542, 110, 34), "上一页", page > 0);
            self.button(
                dc,
                203,
                rect(900, 542, 116, 34),
                "下一页",
                (page + 1) * 8 < n,
            );
            return;
        }
        self.button(dc, 200, rect(482, 84, 132, 36), "记录管理", false);
        label(dc, 26, 88, 440, "游戏性能报告", 24, TEXT);
        if n == 0 {
            label(
                dc,
                28,
                157,
                970,
                if self.history.failed {
                    "记录读取失败，请检查安装目录 Records 的权限和文件完整性。"
                } else {
                    "暂无报告。游戏进程退出后，统计会自动保存在这里。"
                },
                18,
                MUTED,
            );
            return;
        }
        label(dc, 644, 86, 116, &format!("{} / {}", i + 1, n), 16, MUTED);
        self.button(dc, 36, rect(778, 84, 110, 36), "较新一局", i > 0);
        self.button(dc, 37, rect(900, 84, 116, 36), "较早一局", i + 1 < n);
        let rows = self.history.rows(i, 1);
        let Some(row) = rows.first().filter(|s| !s.is_empty()) else {
            label(
                dc,
                26,
                146,
                900,
                "记录读取失败，请检查 Records 文件夹",
                17,
                MUTED,
            );
            return;
        };
        let v: Vec<_> = row.split('\t').collect();
        label(dc, 26, 130, 988, v[0], 17, ACC);
        for (j, title) in report::LABELS.iter().enumerate() {
            let x = 24 + 251 * (j % 4) as i32;
            let y = 178 + 116 * (j / 4) as i32;
            fill(dc, rect(x, y, 239, 104), PANEL);
            label(dc, x + 16, y + 12, 212, title, 15, MUTED);
            label(
                dc,
                x + 16,
                y + 46,
                212,
                v[j + 1],
                if j < 4 { 27 } else { 22 },
                if j < 4 { ACC } else { TEXT },
            );
        }
        label(dc,26,531,988,"硬件数据为系统采样均值 / 峰值     ·     1% Low 取最慢 1% 帧的平均耗时换算，至少需要 100 帧",15,MUTED);
        label(
            dc,
            26,
            560,
            988,
            if self.history.failed {
                "记录读写失败，请在记录管理中检查并重试"
            } else {
                "记录长期保存在安装目录 Records     ·     包含切到后台期间的有效样本     ·     无有效数据时显示 —"
            },
            15,
            ACC,
        );
    }
    unsafe fn draw_rules(&mut self, dc: HDC) {
        label(
            dc,
            25,
            87,
            918,
            "按 EXE 文件名匹配。排除名单优先，同名程序共用规则。",
            16,
            TEXT,
        );
        label(dc,25,120,985,"自动匹配参考持续出帧、游戏目录及窗口大小。若游戏未识别，请将游戏的实际渲染程序加入右侧名单。",14,MUTED);
        for k in 0..2 {
            let x = 24 + 504 * k as i32;
            label(
                dc,
                x,
                172,
                240,
                ["排除应用", "指定游戏"][k],
                18,
                if k == 0 { 0xffac94 } else { ACC },
            );
            self.button(dc, 70 + k, rect(x + 242, 167, 107, 34), "选择 EXE", false);
            self.button(dc, 72 + k, rect(x + 355, 167, 132, 34), "从进程添加", false);
            fill(dc, rect(x, 212, 488, 318), PANEL);
            let items: Vec<_> = self.cfg.rules[k]
                .iter()
                .skip(self.page[k] * 7)
                .take(7)
                .cloned()
                .collect();
            if items.is_empty() {
                txt(dc, rect(x, 212, 488, 318), "暂无应用", 15, MUTED, DT_CENTER);
            }
            for (i, name) in items.iter().enumerate() {
                let y = 218 + i as i32 * 44;
                label(dc, x + 12, y + 3, 384, name, 14, TEXT);
                self.button(
                    dc,
                    100 + k * 10 + i,
                    rect(x + 405, y, 74, 33),
                    "移除",
                    false,
                );
            }
            self.button(dc, 74 + k * 2, rect(x, 541, 90, 32), "上一页", false);
            self.button(dc, 75 + k * 2, rect(x + 398, 541, 90, 32), "下一页", false);
            txt(
                dc,
                rect(x + 103, 542, 281, 30),
                &format!(
                    "第 {} 页   ·   共 {} 项",
                    self.page[k] + 1,
                    self.cfg.rules[k].len()
                ),
                14,
                MUTED,
                DT_CENTER,
            );
        }
    }
}
