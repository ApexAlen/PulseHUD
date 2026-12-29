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
class Collector
{
    Sensors sensors = new Sensors();
    Process pm;
    volatile int pid;
    public volatile int interval = 500;
    public volatile string status = "等待游戏帧数据";
    public volatile string[] data = { "—", "—", "—", "—", "—" };
    ManualResetEvent stop = new ManualResetEvent(false);
    Thread worker;
    public void Target(int id)
    {
        lock (streams)
        {
            pid = id;
            streams.Clear();
            data = new[] { "—", "—", "—", "—", "—" };
        }
    }
    Dictionary<string, Samples> streams = new Dictionary<string, Samples>();
    Stopwatch clock = Stopwatch.StartNew();
    const string session = "PulseHUD7900";
    ProcessStartInfo Info(string args)
    {
        return new ProcessStartInfo(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "PresentMon.exe"),
                                    "--session_name " + session + " " + args) { UseShellExecute = false,
                                                                                CreateNoWindow = true };
    }
    static bool Verified()
    {
        try
        {
            using (var sha = System.Security.Cryptography.SHA256.Create()) using (
                var f = File.OpenRead(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,
                                                   "PresentMon.exe"))) return BitConverter.ToString(sha.ComputeHash(f))
                    .Replace("-", "") == "809C339627136CB618B1C702A330045614D90BED42A9A4C74F0D817D8142845A";
        }
        catch
        {
            return false;
        }
    }
    int frameColumn = 9;
    void Line(string line)
    {
        if (String.IsNullOrEmpty(line))
            return;
        string[] c = line.Split(',');
        int id;
        double ms;
        if (c.Length > 1 && c[1] == "ProcessID")
        {
            frameColumn =
                Array.FindIndex(c, x => String.Equals(x, "msBetweenPresents", StringComparison.OrdinalIgnoreCase));
            return;
        }
        if (frameColumn < 0 || c.Length <= frameColumn || !int.TryParse(c[1], out id) || id != pid ||
            !double.TryParse(c[frameColumn], NumberStyles.Float, CultureInfo.InvariantCulture, out ms))
            return;
        lock (streams)
        {
            if (id != pid)
                return;
            Samples s;
            if (!streams.TryGetValue(c[2], out s))
                streams[c[2]] = s = new Samples();
            s.Add(clock.ElapsedMilliseconds, ms);
        }
    }
    public void Start()
    {
        if (!Verified())
        {
            status = "PresentMon 文件缺失或校验失败，请重新安装";
        }
        else
        {
            var info = Info("--output_stdout --no_console_stats --v1_metrics --stop_existing_session");
            info.RedirectStandardOutput = true;
            info.RedirectStandardError = true;
            pm = new Process { StartInfo = info };
            pm.OutputDataReceived += (o, e) => Line(e.Data);
            pm.ErrorDataReceived += (o, e) =>
            {
                if (e.Data != null && e.Data.Contains("error:"))
                    status = "采集失败，请以管理员运行";
            };
            try
            {
                pm.Start();
                pm.BeginOutputReadLine();
                pm.BeginErrorReadLine();
            }
            catch
            {
                status = "缺少 PresentMon.exe";
                pm = null;
            }
        }
        worker = new Thread(() =>
                            {
                                try
                                {
                                    while (!stop.WaitOne(0))
                                    {
                                        try
                                        {
                                            sensors.Poll();
                                        }
                                        catch
                                        {
                                        }
                                        lock (streams)
                                        {
                                            var v = streams.Values.Select(x => x.Values(clock.ElapsedMilliseconds))
                                                        .OrderByDescending(x => x[0])
                                                        .FirstOrDefault();
                                            var r = sensors.rows;
                                            data = new[] { r[0], r[1], r[2],
                                                           v == null || v[0] <= 0 ? "—" : v[0].ToString("0"),
                                                           v == null || v[1] <= 0 ? "—" : v[1].ToString("0.0") };
                                        }
                                        if (pm != null && pm.HasExited)
                                            status = "帧率采集已停止，请重启程序";
                                        if (stop.WaitOne(interval))
                                            break;
                                    }
                                }
                                finally
                                {
                                    sensors.Close();
                                }
                            });
        worker.IsBackground = true;
        worker.Start();
    }
    public void End()
    {
        stop.Set();
        if (worker != null)
            worker.Join(1200);
        try
        {
            if (pm != null && !pm.HasExited)
            {
                using (var exit = Process.Start(Info("--terminate_existing_session"))) exit.WaitForExit(2000);
                if (!pm.WaitForExit(1500))
                    pm.Kill();
            }
        }
        catch
        {
        }
    }
}
