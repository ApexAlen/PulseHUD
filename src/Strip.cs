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
class Strip : Form
{
    protected override bool ShowWithoutActivation
    {
        get {
            return true;
        }
    }
    protected override CreateParams CreateParams
    {
        get {
            var c = base.CreateParams;
            c.ExStyle |= 0x080800A0;
            return c;
        }
    }
    public Strip()
    {
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        DoubleBuffered = true;
        AutoScaleMode = AutoScaleMode.None;
        BackColor = Color.FromArgb(15, 21, 31);
        Opacity = .86;
    }
    public string[] data;
    public DateTime began;
    public void Display(Rectangle rect, int pos, string[] d, DateTime start)
    {
        data = d;
        began = start;
        Size = BarSize(rect.Width);
        Location = new Point(rect.Left + (pos == 0   ? (rect.Width - Width) / 2
                                          : pos == 1 ? 0
                                                     : rect.Width - Width),
                             rect.Top);
        if (!Visible)
            Show();
        Invalidate();
    }
    protected override void OnPaint(PaintEventArgs e)
    {
        if (data == null)
            return;
        var span = DateTime.Now - began;
        Bar(e.Graphics, Width, data, data[3], data[4],
            began == DateTime.MinValue
                ? "—"
                : String.Format("{0:00}:{1:00}:{2:00}", (int)span.TotalHours, span.Minutes, span.Seconds),
            DateTime.Now.ToString("HH:mm:ss"));
    }
    static Size BarSize(int width)
    {
        int w = Math.Min(width, Math.Max(1360, (int)(width * .65)));
        return new Size(w, (int)Math.Ceiling(w * 38.0 / 1360));
    }
    public static void Bar(Graphics g, int width, string[] rows, string fps, string low, string elapsed, string time)
    {
        float scale = width / 1360f;
        g.ScaleTransform(scale, scale);
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
        string[] labels = { "FPS", "1% LOW", "GPU", "CPU", "RAM", "运行", "时间" };
        string[] val = { fps, low, rows[0], rows[1], rows[2], elapsed, time };
        int[] x = { 0, 104, 248, 554, 860, 1096, 1228, 1360 };
        string[] colors = { "#83F5B8", "#83F5B8", "#6AD9FF", "#FFC675", "#C5A7FF", "#AEC0D5", "#AEC0D5" };
        using (var fmt =
                   new StringFormat {
                       LineAlignment = StringAlignment.Center, Alignment = StringAlignment.Center,
                       FormatFlags = StringFormatFlags.NoWrap
                   }) using (var label = new Font("Microsoft YaHei UI", 14, FontStyle.Bold,
                                                  GraphicsUnit.Pixel)) using (var pen =
                                                                                  new Pen(Color.FromArgb(63, 75, 90)))
        {
            for (int i = 0; i < 7; i++)
            {
                int left = x[i], end = x[i + 1], size = i == 1 ? 72 : 48;
                if (i > 0)
                    g.DrawLine(pen, left, 10, left, 28);
                using (var brush = new SolidBrush(ColorTranslator.FromHtml(colors[i])))
                    g.DrawString(labels[i], label, brush, new RectangleF(left + 2, 0, size, 38), fmt);
                string value = val[i]
                                   .Replace("    ", "  ")
                                   .Replace(" %", "%")
                                   .Replace(" MHz", "MHz")
                                   .Replace(" °C", "°C")
                                   .Replace(" V", "V");
                int space = end - left - size - 8;
                using (var f = new Font("Segoe UI", i == 0 ? 21 : i == 1 ? 18 : 16, FontStyle.Bold, GraphicsUnit.Pixel))
                {
                    float ratio = Math.Min(1f, space / g.MeasureString(value, f).Width);
                    var state = g.Save();
                    g.TranslateTransform(left + size, 0);
                    g.ScaleTransform(ratio, 1);
                    g.DrawString(value, f, Brushes.WhiteSmoke, new RectangleF(0, 0, space / ratio, 38), fmt);
                    g.Restore(state);
                }
            }
        }
    }
}
