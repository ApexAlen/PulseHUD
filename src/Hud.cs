using System;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Linq;
using System.Drawing;
using System.Windows.Forms;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Globalization;
using System.Threading;
partial class Hud : Form
{
    readonly int self = Process.GetCurrentProcess().Id;
    [DllImport("user32")]
    static extern IntPtr GetForegroundWindow();
    [DllImport("user32")]
    static extern uint GetWindowThreadProcessId(IntPtr h, out int id);
    [DllImport("user32")]
    static extern bool RegisterHotKey(IntPtr h, int id, uint mod, uint key);
    [DllImport("user32")]
    static extern bool SetProcessDPIAware();

    [DllImport("user32")]
    static extern bool GetClientRect(IntPtr hwnd, out Rectangle rect);
    [DllImport("user32")]
    static extern bool IsIconic(IntPtr hwnd);
    Strip strip = new Strip();
    LocalEngine collector = new LocalEngine();
    NotifyIcon tray = new NotifyIcon();
    CheckBox auto = new CheckBox(), enabled = new CheckBox();
    ComboBox rate = new ComboBox(), position = new ComboBox(), running = new ComboBox();
    ListBox deny = new ListBox(), allow = new ListBox();
    Label state, details;
    string file = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "PulseHUD",
                               "rules.ini");
    bool loading = true, testing;
    int pid = -1;
    string exe = "", path = "";
    DateTime began;
    long active = -1,recheck;
    Stopwatch clock = Stopwatch.StartNew();
    Color accent = Color.FromArgb(99, 231, 196), panel = Color.FromArgb(32, 43, 59);
    T Place<T>(T c, int x, int y, int w, int h)
        where T : Control
    {
        c.SetBounds(x, y, w, h);
        c.ForeColor = Color.WhiteSmoke;
        c.BackColor = BackColor;
        Controls.Add(c);
        return c;
    }
    Label Caption(string s, int x, int y, int w, int size)
    {
        var l = Place(new Label { Text = s, TextAlign = ContentAlignment.MiddleLeft }, x, y, w, size + 16);
        l.Font = new Font("Microsoft YaHei UI", size, FontStyle.Bold, GraphicsUnit.Pixel);
        return l;
    }
    Button Btn(string s, int x, int y, int w, Action action)
    {
        var b = Place(new Button { Text = s, FlatStyle = FlatStyle.Flat }, x, y, w, 34);
        b.BackColor = panel;
        b.FlatAppearance.BorderSize = 0;
        b.Click += (o, e) => action();
        return b;
    }
    void Combo(ComboBox c, int x, int y, int w, string[] opts)
    {
        Place(c, x, y, w, 32);
        c.DropDownStyle = ComboBoxStyle.DropDownList;
        c.FlatStyle = FlatStyle.Flat;
        c.BackColor = panel;
        c.DrawMode = DrawMode.OwnerDrawFixed;
        c.ItemHeight = 24;
        c.DrawItem += (o, e) =>
        {
            using (var b = new SolidBrush((e.State & DrawItemState.Selected) != 0 ? Color.FromArgb(44, 70, 85) : panel))
                e.Graphics.FillRectangle(b, e.Bounds);
            string item = e.Index >= 0 ? c.Items[e.Index].ToString() : c.Text;
            TextRenderer.DrawText(e.Graphics, item, c.Font, e.Bounds, Color.WhiteSmoke,
                                  TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);
        };
        c.Items.AddRange(opts);
        if (opts.Length > 0)
            c.SelectedIndex = 0;
    }
    void Rules(ListBox box, int x, string heading)
    {
        Caption(heading, x, 270, 320, 16).ForeColor = box == deny ? Color.LightSalmon : accent;
        Place(box, x, 311, 334, 148);
        box.BackColor = panel;
        box.BorderStyle = BorderStyle.None;
        box.HorizontalScrollbar = true;
        Btn("选择 EXE", x, 467, 108,
            () =>
            {
                using (var dlg =
                           new OpenFileDialog {
                               Filter = "应用程序 (*.exe)|*.exe", Multiselect = true, RestoreDirectory = true
                           }) if (dlg.ShowDialog(this) == DialogResult.OK) foreach (string name in dlg.SafeFileNames)
                    Add(box, name);
            });
        Btn("添加所选进程", x + 114, 467, 131, () => Add(box, running.Text));
        Btn("移除", x + 251, 467, 83,
            () =>
            {
                if (box.SelectedIndex >= 0)
                {
                    box.Items.RemoveAt(box.SelectedIndex);
                    Save();
                }
            });
    }
    void Add(ListBox box, string name)
    {
        if (!name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
            return;
        name = name.ToLowerInvariant();
        if (!box.Items.Contains(name))
            box.Items.Add(name);
        box.SelectedItem = name;
        Save();
    }
    void Save()
    {
        if (loading || testing)
            return;
        collector.interval = int.Parse(rate.Text.Split(' ')[0]);
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(file));
            File.WriteAllLines(file, new[] { rate.SelectedIndex.ToString(), position.SelectedIndex.ToString(),
                                             auto.Checked.ToString(), enabled.Checked.ToString(), Options() }
                                         .Concat(deny.Items.Cast<string>().Select(x => "-" + x))
                                         .Concat(allow.Items.Cast<string>().Select(x => "+" + x)));
        }
        catch
        {
            MessageBox.Show("设置无法写入本地，当前会话仍然有效。");
        }
    }
    void LoadRules()
    {
        loading=true; if (!testing && File.Exists(file))
            try
            {
                var a = File.ReadAllLines(file);
                rate.SelectedIndex = Math.Max(0, Math.Min(rate.Items.Count - 1, int.Parse(a[0])));
                position.SelectedIndex = Math.Max(0, Math.Min(5, int.Parse(a[1])));
                auto.Checked = bool.Parse(a[2]);
                enabled.Checked = bool.Parse(a[3]);
                foreach (string line in a.Skip(4))
                    if(line.StartsWith("@"))ReadStyle(line);else if (line.Length > 1)
                        Add(line[0] == '-' ? deny : allow, line.Substring(1));
            }
            catch
            {
            }
        ApplyStyle();loading = false;
        collector.interval = int.Parse(rate.Text.Split(' ')[0]);
    }
    void Processes()
    {
        var names = new SortedSet<string>();
        foreach (var p in Process.GetProcesses())
            using (p)
            try
            {
                if (p.MainWindowHandle != IntPtr.Zero && p.Id != self)
                    names.Add(p.ProcessName.ToLowerInvariant() + ".exe");
            }
            catch
            {
            }
        running.Items.Clear();
        running.Items.AddRange(names.Cast<object>().ToArray());
        if (names.Count > 0)
            running.SelectedIndex = 0;
    }
    public Hud(bool test = false)
    {
        testing = test;
        Icon = System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Text = "Pulse HUD  v" + Application.ProductVersion + "  ·  游戏监控";
        BackColor = Color.FromArgb(15, 22, 33);
        Font = new Font("Microsoft YaHei UI", 14, FontStyle.Regular, GraphicsUnit.Pixel);
        AutoScaleMode = AutoScaleMode.None;
        ClientSize = new Size(958,636);
        StartPosition = FormStartPosition.CenterScreen;
        FormBorderStyle = FormBorderStyle.FixedSingle;
        MaximizeBox = false;
        LayoutPages();
        LoadRules();
        if (test)
            return;
        Processes();
        
        
        auto.CheckedChanged += (o, e) => Save();
        enabled.CheckedChanged += (o, e) => Save();
        tray.Icon = Icon;
        tray.Text = "Pulse HUD";
        tray.DoubleClick += (o, e) => Restore();
        tray.ContextMenu = new ContextMenu(
            new[] { new MenuItem("打开主窗口", (o, e) => Restore()),
                    new MenuItem("启用 / 暂停   Ctrl+Alt+F8", (o, e) => enabled.Checked = !enabled.Checked),
                    new MenuItem("退出", (o, e) => ExitApp()) });
        tray.Visible = true;
        Resize += (o, e) =>
        {
            if (WindowState == FormWindowState.Minimized)
                Hide();
        };
        for (int i = 0; i < 3; i++)
            RegisterHotKey(Handle, 10 + i, 0x4003, (uint)(119 + i));
        collector.Start();
        var timer = new System.Windows.Forms.Timer { Interval = 40 };
        timer.Tick += (o, e) => TickHud();
        timer.Start();
        FormClosing += (o, e) =>
        {
            if(!quit&&e.CloseReason==CloseReason.UserClosing){e.Cancel=true;Hide();return;}
            timer.Stop();
            strip.Dispose();
            tray.Dispose();
            collector.End();
        };
    }
    void ExitApp(){quit=true;Close();}
    void Restore()
    {
        Show();
        WindowState = FormWindowState.Normal;
        Activate();
    }
    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 786)
            switch (m.WParam.ToInt32())
            {
            case 10:
                enabled.Checked = !enabled.Checked;
                break;
            case 11:
                position.SelectedIndex = (position.SelectedIndex + 1) % 6;
                break;
            case 12:
                ExitApp();
                break;
            }
        base.WndProc(ref m);
    }
    static string[] ignore = { "explorer",
                               "dwm",
                               "shellexperiencehost",
                               "applicationframehost",
                               "startmenuexperiencehost",
                               "chrome",
                               "msedge",
                               "firefox",
                               "brave",
                               "opera",
                               "vivaldi",
                               "discord",
                               "steam",
                               "steamwebhelper",
                               "epicgameslauncher",
                               "battle.net",
                               "obs64",
                               "vlc",
                               "mpv",
                               "potplayermini64",
                               "code",
                               "devenv",
                               "windowsterminal",
                               "pulsehud",
                               "codex",
                               "wechat",
                               "weixin",
                               "qq",
                               "msedgewebview2",
                               "wallpaper64",
                               "searchhost",
                               "taskmgr",
                               "wps",
                               "winword",
                               "excel",
                               "powerpnt",
                               "photoshop",
                               "blender",
                               "spotify" };
    string Match(string name, string full, bool fullscreen, bool frames)
    {
        if (name == "" || deny.Items.Contains(name))
            return "";
        if (allow.Items.Contains(name))
            return "指定游戏";
        string n = Path.GetFileNameWithoutExtension(name);
        if (!auto.Checked || ignore.Contains(n) || n.Contains("launcher") || n.Contains("crashreport") || !frames)
            return "";
        if (full.Contains(@"\steamapps\common\") || full.Contains(@"\epic games\") || full.Contains(@"\xboxgames\") ||
            full.Contains(@"\gog galaxy\games\") || n.EndsWith("-win64-shipping") || n.EndsWith("-win64-test"))
            return "游戏目录或引擎";
        return fullscreen ? "全屏持续渲染" : "";
    }
    void TickHud()
    {
        IntPtr h = GetForegroundWindow();
        int id;
        GetWindowThreadProcessId(h, out id);
        long now = clock.ElapsedMilliseconds;
        if(collector.paused){
            if(Visible&&state.Text!="采集已暂停"){
                state.Text="采集已暂停";details.Text="点击恢复采集以继续监控。";
                preview.values=Sensors.Empty();preview.Invalidate();foreach(var label in readings)label.Text="—";
            }
            return;
        }
        bool own=id==self;
        if(own&&matched&&pid>0&&!deny.Items.Contains(exe)){
            if(recheck>now)id=pid;else{recheck=now+1000;
            try{using(var game=Process.GetProcessById(pid))if(!game.HasExited&&game.StartTime==began)id=pid;}catch{}}
        }
        if (pid != id)
        {
            strip.Hide();
            pid = id;matched=false;
            exe = path = "";
            began = DateTime.MinValue;
            active = -1;
            try
            {
                using (var p = Process.GetProcessById(id))
                {
                    exe = p.ProcessName.ToLowerInvariant() + ".exe";
                    began = p.StartTime;
                    path = p.MainModule.FileName.ToLowerInvariant();
                }
            }
            catch
            {
            }
            collector.Target(deny.Items.Contains(exe)||id==self ? 0 : id);
        }
        var d = collector.data;
        double fps;
        if (double.TryParse(d[0], out fps) && fps >= 12)
        {
            if (active < 0)
                active = now;
        }
        else
            active = -1;
        Rectangle client;
        var rect = Screen.FromHandle(h).Bounds;
        bool full =
            GetClientRect(h, out client) && client.Width >= rect.Width * .98 && client.Height >= rect.Height * .98;
        string reason = Match(exe, path, full, active >= 0 && now - active >= 1200);
        if(!own)matched=reason!="";
        if(own||!enabled.Checked||IsIconic(h))reason="";
        UpdateLive(d,now,rect,reason);
    }    [STAThread]
    static void Main(string[] args)
    {
        bool first;
        using (var mutex = new Mutex(true, "PulseHUD7900Mutex", out first))
        {
            if (!first)
                return;
            SetProcessDPIAware();
            Application.EnableVisualStyles();
            if (!new System.Security.Principal.WindowsPrincipal(System.Security.Principal.WindowsIdentity.GetCurrent())
                     .IsInRole(System.Security.Principal.WindowsBuiltInRole.Administrator))
            {
                mutex.ReleaseMutex();
                mutex.Close();
                try
                {
                    Process.Start(
                        new ProcessStartInfo(Application.ExecutablePath) { UseShellExecute = true, Verb = "runas" });
                }
                catch
                {
                    MessageBox.Show("帧率采集需要管理员权限，已取消启动。");
                }
                return;
            }
            Application.Run(new Hud());
        }
    }
}



