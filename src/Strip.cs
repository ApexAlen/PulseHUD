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
            }
    public string[] data;
    public int revision;
    public Rectangle monitor;
    BarStyle style;
    public void Display(Rectangle screen,BarStyle settings,string[] values,int change){
        data=values;style=settings;revision=change;monitor=screen;
        Bounds=settings.BoundsFor(screen);
        Opacity=settings.alpha;
        BackColor=settings.Background;
        if(!Visible)Show();
        Invalidate();
    }
    protected override void OnPaint(PaintEventArgs e){
        if(style!=null)style.Draw(e.Graphics,ClientRectangle,data);
    }
}
class BarStyle{
    public static readonly string[] Names={"FPS","1% Low","占用率","温度","频率","电压","占用率","温度","频率","电压","已用内存","总容量","占用率","游戏时长","系统时间"};
    public static readonly string[] Groups={"帧率","GPU","CPU","内存","时间"};
    public static readonly int[] Start={0,2,6,10,13,15};
    static readonly int[] widths={100,132,60,67,95,82,60,67,95,82,114,114,60,135,135};
    static readonly string[] prefix={"FPS","1% LOW","","","","","","","","","已用","总量","","运行","时间"};
    static readonly Color[] colors={Color.FromArgb(100,242,198),Color.FromArgb(106,211,255),Color.FromArgb(255,195,118),Color.FromArgb(206,173,255),Color.FromArgb(183,206,232)};
    public bool[] show=Enumerable.Repeat(true,15).ToArray();
    public int position,theme;
    public float scale=1;
    public double alpha=.88;
    public Color Background{get{return theme==2?Color.FromArgb(238,244,250):theme==1?Color.Black:Color.FromArgb(14,21,32);}}
    public Color Accent(int g){return theme==0?colors[g]:theme==1?Color.WhiteSmoke:Color.FromArgb(16,97,112);}
    public bool Any{get{return show.Any(x=>x);}}
    bool Has(int g){for(int i=Start[g];i<Start[g+1];i++)if(show[i])return true;return false;}
    int WidthOfBar(){
        int w=10;
        for(int g=0;g<5;g++)if(Has(g)){
            w+=12+(g>0&&g<4?48:0);
            for(int i=Start[g];i<Start[g+1];i++)if(show[i])w+=widths[i];
        }
        return w;
    }
    public Rectangle BoundsFor(Rectangle screen){
        int w=Math.Min(screen.Width,(int)Math.Round(WidthOfBar()*scale));
        int h=(int)Math.Round(38*scale);
        int x=position%3==0?(screen.Width-w)/2:position%3==1?0:screen.Width-w;
        return new Rectangle(screen.Left+x,position<3?screen.Top:screen.Bottom-h,w,h);
    }
    static void Text(Graphics g,string s,Font font,Color color,float x,float width){
        var saved=g.Save();
        using(var ink=new SolidBrush(color))
        using(var f=new StringFormat{Alignment=StringAlignment.Center,LineAlignment=StringAlignment.Center,FormatFlags=StringFormatFlags.NoWrap}){
            float fit=Math.Min(1,width/Math.Max(1,g.MeasureString(s,font).Width));
            g.TranslateTransform(x,0);g.ScaleTransform(fit,1);
            g.DrawString(s,font,ink,new RectangleF(0,0,width/fit,38),f);
        }g.Restore(saved);
    }
    public void Draw(Graphics g,Rectangle area,string[] values){
        if(!Any||area.Width<=0)return;
        var state=g.Save();
        g.TranslateTransform(area.X,area.Y);
        g.ScaleTransform(area.Width/(float)WidthOfBar(),area.Height/38f);
        g.TextRenderingHint=System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
        int x=5;
        using(var f=new Font("Segoe UI",16,FontStyle.Bold,GraphicsUnit.Pixel))
        using(var label=new Font("Microsoft YaHei UI",14,FontStyle.Bold,GraphicsUnit.Pixel))
        using(var pen=new Pen(theme==2?Color.Silver:Color.FromArgb(65,77,94))){
            for(int group=0;group<5;group++)if(Has(group)){
                if(x>5)g.DrawLine(pen,x,9,x,29);
                x+=6;
                if(group>0&&group<4){Text(g,group==3?"RAM":Groups[group],label,Accent(group),x,48);x+=48;}
                for(int i=Start[group];i<Start[group+1];i++)if(show[i]){
                    int tag=prefix[i]==""?0:i==1?68:42;
                    if(tag>0)Text(g,prefix[i],label,Accent(group),x,tag);
                    var v=values[i].Replace(" ","");
                    if(v=="—"&&tag==0)v=Names[i]+" —";
                    Text(g,v,f,theme==2?Color.FromArgb(12,28,49):Color.WhiteSmoke,x+tag,widths[i]-tag);
                    x+=widths[i];
                }x+=6;
            }
        }g.Restore(state);
    }
}
class Preview : Panel{
    public BarStyle style;
    public string[] values=Sensors.Empty();
    public int pixels=1920;
    public Preview(){DoubleBuffered=true;}
    protected override void OnPaint(PaintEventArgs e){
        var g=e.Graphics;
        using(var b=new System.Drawing.Drawing2D.LinearGradientBrush(ClientRectangle,Color.FromArgb(49,77,102),Color.FromArgb(27,42,61),25f))g.FillRectangle(b,ClientRectangle);
        using(var p=new Pen(Color.FromArgb(24,198,223,254))){
            for(int x=0;x<Width;x+=32)g.DrawLine(p,x,0,x,Height);
            for(int y=0;y<Height;y+=32)g.DrawLine(p,0,y,Width,y);}
        if(style==null)return;
        var screen=new Rectangle(0,0,Width,Height);
        var bounds=style.BoundsFor(new Rectangle(0,0,pixels,Height));
        int w=Math.Max(1,(int)(bounds.Width*Width/(float)pixels));
        int x0=style.position%3==0?(Width-w)/2:style.position%3==1?0:Width-w;
        if(style.Any){
            using(var marker=new SolidBrush(style.Accent(0)))g.FillRectangle(marker,x0,style.position<3?0:Height-6,w,6);
            int h=(int)(35*style.scale);
            int zoom=Math.Min(Width-22,bounds.Width);
            var r=new Rectangle((Width-zoom)/2,(Height-h)/2-11,zoom,h);
            using(var bmp=new Bitmap(zoom,h)){
                using(var ctx=Graphics.FromImage(bmp)){ctx.Clear(style.Background);style.Draw(ctx,new Rectangle(0,0,zoom,h),values);}
                using(var attr=new System.Drawing.Imaging.ImageAttributes()){
                    attr.SetColorMatrix(new System.Drawing.Imaging.ColorMatrix{Matrix33=(float)style.alpha});
                    g.DrawImage(bmp,r,0,0,zoom,h,GraphicsUnit.Pixel,attr);
                }
            }
        }
        var info=new Rectangle(0,style.Any?69:0,Width,style.Any?25:Height);
        TextRenderer.DrawText(g,style.Any?"亮线表示屏幕位置    ·    横条预览    ·    "+bounds.Width+" × "+bounds.Height+" px":"所有项目均已关闭",Font,info,Color.FromArgb(197,219,235),TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter);
    }
}
