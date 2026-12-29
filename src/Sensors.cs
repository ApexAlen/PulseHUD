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
class Sensors
{
    const string lib = "atiadlxx.dll";
    delegate IntPtr Alloc(int n);
    static Alloc alloc = Marshal.AllocHGlobal;
    [DllImport(lib)]
    static extern int ADL2_Main_Control_Create(Alloc a, int connected, out IntPtr ctx);
    [DllImport(lib)]
    static extern int ADL2_Adapter_NumberOfAdapters_Get(IntPtr ctx, out int count);
    [DllImport(lib)]
    static extern int ADL2_New_QueryPMLogData_Get(IntPtr ctx, int adapter, [In, Out] int[] data);
    [DllImport(lib)]
    static extern int ADL2_Main_Control_Destroy(IntPtr ctx);
    [DllImport("kernel32")]
    static extern bool GlobalMemoryStatusEx([In, Out] ulong[] info);
    [DllImport("kernel32")]
    static extern bool GetSystemTimes(out long idle, out long kernel, out long user);
    [DllImport("powrprof")]
    static extern int CallNtPowerInformation(int level, IntPtr input, int len, [Out] int[] data, int size);
    IntPtr ctx;
    int count;
    long prev, total;
    public volatile string[] rows = Empty();
    public static string[] Empty(){return Enumerable.Repeat("—",15).ToArray();}
    public Sensors()
    {
        try
        {
            if (ADL2_Main_Control_Create(alloc, 1, out ctx) == 0)
                ADL2_Adapter_NumberOfAdapters_Get(ctx, out count);
        }
        catch
        {
        }
    }
    public void Close()
    {
        if (ctx != IntPtr.Zero)
            ADL2_Main_Control_Destroy(ctx);
    }
    static string Read(int[] d, int n, string unit)
    {
        return d[n * 2 + 1] == 0 ? "—"
               : unit == "V"     ? (d[n * 2 + 2] / 1000.0).ToString("0.000") + " V"
                                 : d[n * 2 + 2] + " " + unit;
    }
    public void Poll()
    {
        var values = Empty();
        string temp = "—", volt = "—", freq = "—", usage = "—";
        try
        {
            for (int i = 0; i < count; i++)
            {
                int[] d = new int[1025];
                d[0] = d.Length * 4;
                if (ADL2_New_QueryPMLogData_Get(ctx, i, d) != 0 || d[3] == 0)
                    continue;
                values[2]=Read(d,19,"%"); values[3]=Read(d,8,"°C"); values[4]=Read(d,1,"MHz"); values[5]=Read(d,21,"V");
                break;
            }
        }
        catch
        {
        }
        long idle, k, u;
        if (GetSystemTimes(out idle, out k, out u))
        {
            if (total > 0 && k + u > total)
                usage = (100 - 100.0 * (idle - prev) / (k + u - total)).ToString("0") + " %";
            total = k + u;
            prev = idle;
        }
        int[] p = new int[6 * Environment.ProcessorCount];
        if (CallNtPowerInformation(11, IntPtr.Zero, 0, p, p.Length * 4) == 0)
            freq = Enumerable.Range(0, p.Length / 6).Max(i => p[i * 6 + 2]) + " MHz";
        ulong[] m = new ulong[8];
        m[0] = 64;
        if (GlobalMemoryStatusEx(m))
            {
            values[10]=((m[1]-m[2])/1073741824.0).ToString("F1")+" GiB";
            values[11]=(m[1]/1073741824.0).ToString("F1")+" GiB";
            values[12]=(m[0]>>32)+" %";
        }
        try
        {
            using (var mm = MemoryMappedFile.OpenExisting(
                       "Global\\HWiNFO_SENS_SM2",
                       MemoryMappedFileRights.Read)) using (var a = mm.CreateViewAccessor(0, 0,
                                                                                          MemoryMappedFileAccess.Read))
            {
                int start = a.ReadInt32(20), sz = a.ReadInt32(24), r = a.ReadInt32(32), step = a.ReadInt32(36),
                    n = a.ReadInt32(40);
                if (Math.Abs(DateTimeOffset.UtcNow.ToUnixTimeSeconds() - a.ReadInt64(12)) < 15)
                    for (int i = 0; i < Math.Min(n, 20000); i++)
                    {
                        long b = r + i * step;
                        string device = Label(a, start + a.ReadInt32(b + 4) * sz + 8);
                        if (!device.Contains("9700X"))
                            continue;
                        string name = Label(a, b + 12);
                        double v = a.ReadDouble(b + 284);
                        if (name == "CPU (Tctl/Tdie)" && v > 0 && v < 150)
                            temp = v.ToString("0") + " °C";
                        if (name.StartsWith("CPU Core Voltage") && v > 0 && v < 2)
                            volt = v.ToString("0.000") + " V";
                        if (name == "Core Clocks" && v > 0)
                            freq = v.ToString("0") + " MHz";
                    }
            }
        }
        catch
        {
        }
        values[6]=usage; values[7]=temp; values[8]=freq; values[9]=volt; rows=values;
    }
    static string Label(MemoryMappedViewAccessor a, long b)
    {
        byte[] buf = new byte[128];
        a.ReadArray(b, buf, 0, 128);
        return System.Text.Encoding.ASCII.GetString(buf).Split('\0')[0];
    }
}

