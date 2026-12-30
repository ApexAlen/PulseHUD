$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
$req=[Net.HttpWebRequest]::Create($env:PULSE_URL)
$req.UserAgent='PulseHUD-Updater'
$req.Timeout=20000
$req.ReadWriteTimeout=20000
$res=$req.GetResponse()
try{
 if($res.ResponseUri.Scheme -ne 'https' -or $res.ResponseUri.Host -notin 'github.com','release-assets.githubusercontent.com','objects.githubusercontent.com'){exit 3}
 $src=$res.GetResponseStream()
 $dst=[Console]::OpenStandardOutput()
 $buf=New-Object byte[] 65536
 $left=[long]$env:PULSE_SIZE
 while(($n=$src.Read($buf,0,$buf.Length)) -gt 0){
 $left-=$n
 if($left -lt 0){exit 4}
 $dst.Write($buf,0,$n)
 }
 if($left -ne 0){exit 5}
}finally{$res.Dispose()}
