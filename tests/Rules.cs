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
partial class Hud
{
    [STAThread]
    public static int TestSuite()
    {
        using (var main = new Hud(true))
        {
            main.Add(main.allow, "Game.exe");
            bool ok = main.Match("game.exe", "", false, false) != "" &&
                      main.Match("chrome.exe", "", true, true) == "" &&
                      main.Match("other.exe", "", false, true) == "" && main.Match("other.exe", "", true, true) != "" &&
                      main.Match("other.exe", @"c:\steamapps\common\test", false, true) != "";
            main.Add(main.deny, "GAME.EXE");
            ok = ok && main.Match("game.exe", "", true, true) == "";
            main.auto.Checked = false;
            ok = ok && main.Match("other.exe", "", true, true) == "";
            main.file = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString(), "rules.ini");
            main.testing = false;
            foreach (int i in Enumerable.Range(0, 5))
            {
                main.rate.SelectedIndex = i;
                main.Save();
                main.loading=true;main.rate.SelectedIndex = 0;
                main.LoadRules();
                ok = ok && main.rate.SelectedIndex == i && main.deny.Items.Contains("game.exe") &&
                     main.allow.Items.Contains("game.exe");
            }
                        main.All(false);ok &= !main.style.Any;
            for(int i=0;i<15;i++){
                main.fields[i].Checked=true;
                ok &= main.style.show.Count(x=>x)==1 && main.style.show[i];
                main.LoadRules();ok &=main.style.show[i];main.fields[i].Checked=false;
            }
            main.All(true);
            foreach(int pos in Enumerable.Range(0,6)){
                main.position.SelectedIndex=pos;
                main.theme.SelectedIndex=pos%3;main.opacityBox.SelectedIndex=pos%4;main.sizeBox.SelectedIndex=pos%4;
                main.Save();string before=main.Options();main.loading=true;main.position.SelectedIndex=0;main.All(false);main.LoadRules();
                ok &=main.Options()==before&&main.style.position==pos;
                foreach(int w in new[]{1024,1920,3840}){
                    var screen=new Rectangle(-w,0,w,1080);var r=main.style.BoundsFor(screen);
                    ok &=screen.Contains(r)&&(pos<3?r.Top==0:r.Bottom==1080);
                }
            }
            File.Delete(main.file);
            Directory.Delete(Path.GetDirectoryName(main.file));
            var q = new Samples();
            for (int i = 0; i < 100; i++)
                q.Add(i, i == 0 ? 20 : 10);
            var v = q.Values(100);
            return ok && Math.Abs(v[0] - 99.01) < .01 && v[1] == 50 ? 0 : 1;
        }
    }
}
class Runner { [STAThread] static int Main(){return Hud.TestSuite();} }

