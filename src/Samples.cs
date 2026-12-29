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
class Samples
{
    public List<Tuple<long, double>> list = new List<Tuple<long, double>>();
    public void Add(long time, double ms)
    {
        if (ms > 0 && ms < 60000)
            list.Add(Tuple.Create(time, ms));
    }
    public double[] Values(long now)
    {
        list.RemoveAll(x => x.Item1 < now - 30000);
        var recent = list.Where(x => x.Item1 >= now - 1000).ToArray();
        if (recent.Length == 0)
            return new double[] { 0, 0 };
        return new[] {
            1000 / recent.Average(x => x.Item2),
            list.Count < 100
                ? 0
                : 1000 / list.Select(x => x.Item2).OrderByDescending(x => x).Take((list.Count + 99) / 100).Average()
        };
    }
}
