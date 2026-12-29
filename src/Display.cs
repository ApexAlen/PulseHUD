using System;
using System.Drawing;
using System.Linq;
using System.Windows.Forms;
using System.Collections.Generic;
using System.IO;
partial class Hud {
    BarStyle style=new BarStyle();
    Preview preview=new Preview();
    CheckBox[] fields=new CheckBox[15];
    Label[] readings=new Label[15];
    ComboBox theme=new ComboBox(),sizeBox=new ComboBox(),opacityBox=new ComboBox();
    Button displayPage,rulePage,engineButton;
    List<Control> visual=new List<Control>(),rules=new List<Control>();
    bool changing,quit;
    int revision;
    string[] latest;
    long second=-1;
    bool matched;
    void Switch(bool first){
        foreach(var c in visual)c.Visible=first;
        foreach(var c in rules)c.Visible=!first;
        displayPage.BackColor=first?accent:panel;displayPage.ForeColor=first?BackColor:Color.White;
        rulePage.BackColor=!first?accent:panel;rulePage.ForeColor=!first?BackColor:Color.White;
    }
    void All(bool on){
        changing=true;foreach(var f in fields)f.Checked=on;changing=false;Changed();
    }
    void Changed(){
        if(changing||loading)return;
        ApplyStyle();Save();
    }
    void ApplyStyle(){
        for(int i=0;i<15;i++){
            style.show[i]=fields[i].Checked;
            readings[i].ForeColor=style.show[i]?Color.WhiteSmoke:Color.FromArgb(156,175,193);
        }
        style.position=position.SelectedIndex;style.theme=theme.SelectedIndex;
        style.scale=new[]{.8f,1f,1.2f,1.4f}[sizeBox.SelectedIndex];
        style.alpha=new[]{.55,.70,.85,1.0}[opacityBox.SelectedIndex];
        revision++;preview.Invalidate();
    }
    string Options(){
        return "@"+String.Join("",fields.Select(x=>x.Checked?"1":"0"))+","+theme.SelectedIndex+","+sizeBox.SelectedIndex+","+opacityBox.SelectedIndex;
    }
    void ReadStyle(string line){
        var parts=line.Substring(1).Split(',');
        if(parts.Length!=4||parts[0].Length!=15)return;
        for(int i=0;i<15;i++)fields[i].Checked=parts[0][i]=='1';
        var boxes=new[]{theme,sizeBox,opacityBox};
        for(int i=0;i<3;i++){int n;if(int.TryParse(parts[i+1],out n)&&n>=0&&n<boxes[i].Items.Count)boxes[i].SelectedIndex=n;}
    }
    void LayoutPages(){
        Caption("Pulse HUD",24,10,200,26).ForeColor=accent;
        displayPage=Btn("实时监控与显示",260,14,148,()=>Switch(true));
        rulePage=Btn("游戏规则",414,14,116,()=>Switch(false));
        Place(enabled,695,16,105,29).Text="启用横条";enabled.Checked=true;
        Place(auto,802,16,135,29).Text="自动识别游戏";auto.Checked=true;
        state=Caption("本地引擎启动中",24,565,620,14);state.ForeColor=accent;
        details=Caption("关闭窗口后继续在托盘运行",24,593,615,12);details.ForeColor=Color.LightSteelBlue;
        engineButton=Btn("暂停采集",645,573,133,()=>{
            collector.Pause(!collector.paused);collector.Target(0);pid=-1;matched=false;strip.Hide();
            engineButton.Text=collector.paused?"恢复采集":"暂停采集";
        });
        Btn("最小化到托盘",788,573,145,()=>Hide());
        var shared=Controls.Cast<Control>().ToArray();
        Caption("前台应用匹配",30,76,450,19).ForeColor=accent;
        Caption("先检查排除名单，再匹配指定游戏。关闭自动识别后仅显示指定的游戏。",30,115,700,14);
        Caption("运行中的应用",30,211,115,14);Combo(running,154,212,437,new string[0]);
        Btn("刷新列表",602,208,120,Processes);
        Rules(deny,30,"排除应用   /   始终隐藏");Rules(allow,388,"指定游戏   /   手动补充");
        rules=Controls.Cast<Control>().Except(shared).ToList();
        foreach(var c in rules)c.Left+=103;
        preview.style=style;preview.pixels=Screen.PrimaryScreen.Bounds.Width;
        Place(preview,24,64,910,106);
        string[] labels={"横条位置","配色","显示比例","不透明度","数据刷新"};
        var boxes=new[]{position,theme,sizeBox,opacityBox,rate};
        var options=new[]{new[]{"顶部居中","顶部靠左","顶部靠右","底部居中","底部靠左","底部靠右"},
        new[]{"深色彩色","纯黑白字","浅色深字"},new[]{"80%","100%","120%","140%"},new[]{"55%","70%","85%","100%"},new[]{"100 ms","250 ms","500 ms","1000 ms","2000 ms"}};
        for(int i=0;i<5;i++){
            int left=24+i*185;Caption(labels[i],left,176,160,13).ForeColor=Color.LightSteelBlue;
            Combo(boxes[i],left,207,170,options[i]);boxes[i].SelectedIndex=new[]{0,0,1,2,2}[i];
            boxes[i].SelectedIndexChanged+=(o,e)=>Changed();
        }
        Caption("勾选要显示在横条上的数据",24,250,320,15);
        Btn("仅帧率",646,248,92,()=>{changing=true;for(int i=0;i<15;i++)fields[i].Checked=i<2;changing=false;Changed();});
        Btn("全选",744,248,92,()=>All(true));Btn("全不选",842,248,92,()=>All(false));
        for(int group=0;group<5;group++){
            int y=295+group*52;
            Caption(BarStyle.Groups[group],24,y+4,86,16).ForeColor=style.Accent(group);
            for(int i=BarStyle.Start[group];i<BarStyle.Start[group+1];i++){
                int x=108+208*(i-BarStyle.Start[group]);
                var f=fields[i]=Place(new CheckBox{Text=BarStyle.Names[i],Checked=true},x,y,106,42);
                f.BackColor=panel;f.Padding=new Padding(9,0,0,0);
                f.CheckedChanged+=(o,e)=>Changed();
                var l=readings[i]=Place(new Label{Text="—",TextAlign=ContentAlignment.MiddleRight},x+106,y,94,42);
                l.BackColor=panel;l.Padding=new Padding(0,0,8,0);
            }
        }
        visual=Controls.Cast<Control>().Except(shared).Except(rules).ToList();Switch(true);
    }
    void UpdateLive(string[] raw, long now,Rectangle rect,string reason){
        if(latest==raw&&second==now/1000&&strip.revision==revision&&strip.monitor==rect&&strip.Visible==(reason!=""&&style.Any))return;
        latest=raw;second=now/1000;
        var values=(string[])raw.Clone();
        if(!matched){values[0]=values[1]="—";}
        if(matched&&began!=DateTime.MinValue){
            var elapsed=DateTime.Now-began;
            values[13]=String.Format("{0:00}:{1:00}:{2:00}",(int)elapsed.TotalHours,elapsed.Minutes,elapsed.Seconds);
        }
        values[14]=DateTime.Now.ToString("HH:mm:ss");
        if(reason!=""&&style.Any)strip.Display(rect,style,values,revision);else strip.Hide();
        strip.monitor=rect;strip.revision=revision;
        if(Visible){
            preview.values=values;preview.pixels=rect.Width;preview.Invalidate();
            for(int i=0;i<15;i++)readings[i].Text=values[i];
            state.Text="●  本地引擎运行中    ·    "+collector.interval+" ms    ·    "+(matched?exe:"等待游戏")+"    ·    "+(!enabled.Checked?"横条已关闭":strip.Visible?"横条显示中":"横条隐藏中");
            details.Text=collector.status.StartsWith("等待")?"关闭窗口后继续采集   ·   双击托盘图标恢复   ·   Ctrl + Alt + F10 退出":collector.status;
        }
    }
}

