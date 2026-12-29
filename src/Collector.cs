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
class LocalEngine
{
    Sensors sensors;
    public volatile int samples;
    public volatile bool paused;
    public volatile bool framesLive;
    public void Pause(bool pause){paused=pause;}
    Process pm;
    volatile int pid;
    public volatile int interval = 500;
    public volatile string status = "等待游戏帧数据";
    public volatile string[] data = Sensors.Empty();
    ManualResetEvent stop = new ManualResetEvent(false);
    Thread worker;
    public void Target(int id)
    {
        lock (streams)
        {
            pid = id;
            streams.Clear();
            var fresh=(string[])data.Clone();fresh[0]=fresh[1]="—";data=fresh;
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
        if (paused || pid==0 || frameColumn < 0 || c.Length <= frameColumn || !int.TryParse(c[1], out id) || id != pid ||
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
    void StartFrames()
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
    }
    public void Start(bool frameCapture=true)
    {
        worker=new Thread(()=>{
            sensors=new Sensors();
            long retry=0;
            try{
                while(!stop.WaitOne(0)){
                    long start=clock.ElapsedMilliseconds;
                    if(paused){if(pm!=null){StopFrames();retry=0;}stop.WaitOne(200);continue;}
                    if(frameCapture && start>=retry && (pm==null||pm.HasExited)){
                        if(pm!=null){pm.Dispose();pm=null;}
                        status="等待游戏帧数据";StartFrames();retry=start+15000;
                    }
                    framesLive=pm!=null&&!pm.HasExited;
                    if(pm!=null&&!framesLive)status="帧采集离线，15 秒内重试";
                    string[] next;
                    try{sensors.Poll();next=sensors.rows;}catch{next=Sensors.Empty();}
                    lock(streams){
                        var now=clock.ElapsedMilliseconds;
                        var best=streams.Values.Select(x=>x.Values(now)).OrderByDescending(x=>x[0]).FirstOrDefault();
                        foreach(var k in streams.Where(x=>x.Value.list.Count==0).Select(x=>x.Key).ToArray())streams.Remove(k);
                        if(best!=null && best[0]>0){
                            next[0]=best[0].ToString("0");
                            if(best[1]>0)next[1]=best[1].ToString("0.0");
                        }
                        data=next;samples++;
                    }
                    stop.WaitOne((int)Math.Max(1,interval-(clock.ElapsedMilliseconds-start)));
                }
            }finally{StopFrames();sensors.Close();}
        }){IsBackground=true,Name="Pulse HUD local sensors"};
        worker.Start();
    }    public void End()
    {
        stop.Set();
        if (worker != null)
            worker.Join(5000);
    }
    void StopFrames(){
        framesLive=false;
        try
        {
            if (pm != null && !pm.HasExited)
            {
                if(Verified()){using (var exit = Process.Start(Info("--terminate_existing_session"))) exit.WaitForExit(2000);}
                if (!pm.WaitForExit(1500))
                    pm.Kill();
            }
        }
        catch
        {
        }
        if(pm!=null){pm.Dispose();pm=null;}
    }
}


