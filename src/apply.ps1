$ErrorActionPreference='Stop'
function Read-Package {
 $file=Get-Item -LiteralPath $env:PH_PACKAGE
 if($file.Length -gt 100MB -or $file.Length -lt 1024){throw 'Size'}
 $raw=[IO.File]::ReadAllBytes($file.FullName)
 $sig=New-Object byte[] 384
 [Array]::Copy($raw,$sig,384)
 $rsa=[Security.Cryptography.RSACryptoServiceProvider]::new()
 $rsa.PersistKeyInCsp=$false
 try{
 $rsa.FromXmlString($env:PH_PUBLIC)
 if(!$rsa.VerifyData($raw,384,($raw.Length-384),$sig,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)){throw 'Signature'}
 }finally{$rsa.Dispose()}
 $prefix="PulseHUD-x64-v$($env:PH_VERSION)`n"
 if([Text.Encoding]::ASCII.GetString($raw,384,$prefix.Length) -cne $prefix){throw 'Version'}
 $start=384+$prefix.Length
 $pe=$start+[BitConverter]::ToInt32($raw,($start+60))
 if([BitConverter]::ToUInt16($raw,$start) -ne 23117 -or $pe -lt $start -or [BitConverter]::ToUInt32($raw,$pe) -ne 17744 -or [BitConverter]::ToUInt16($raw,($pe+4)) -ne 34404){throw 'Architecture'}
 return @{Raw=$raw;Start=$start}
}
$pkg=Read-Package
if($env:PH_MODE -ceq 'verify'){exit 0}
if($env:PH_MODE -cne 'apply'){throw 'Mode'}
$exe=$env:PH_EXE
$parent=Get-Process -Id ([int]$env:PH_PARENT) -ErrorAction SilentlyContinue
if($parent -and !$parent.WaitForExit(30000)){throw 'Still running'}
$backup="$exe.previous"
$tmp="$exe.$([Guid]::NewGuid()).tmp.exe"
$replaced=$false
try{
 $stream=[IO.File]::Open($tmp,'CreateNew','Write','None')
 try{$stream.Write($pkg.Raw,$pkg.Start,($pkg.Raw.Length-$pkg.Start));$stream.Flush($true)}finally{$stream.Dispose()}
 if([Diagnostics.FileVersionInfo]::GetVersionInfo($tmp).ProductVersion -cne $env:PH_VERSION){throw 'Product version'}
 [IO.File]::Replace($tmp,$exe,$backup)
 $replaced=$true
 $proc=Start-Process -FilePath $exe -PassThru
 $ready=$false
 for($i=0;$i -lt 100;$i++){
  if($proc.WaitForExit(200)){break}
  $proc.Refresh()
  if($proc.MainWindowHandle -ne 0 -and $proc.Responding -and $i -ge 14){$ready=$true;break}
 }
 if(!$ready){throw 'Startup'}
}catch{
 $reason=$_.Exception.Message
 if($replaced){
  if($proc -and !$proc.HasExited){$proc.Kill();$proc.WaitForExit()}
  [IO.File]::Replace($backup,$exe,"$tmp.failed")
 }
 Start-Process -FilePath $exe
 Add-Type -AssemblyName System.Windows.Forms
 [void][Windows.Forms.MessageBox]::Show("Update failed. Restarted previous version. $reason","Pulse HUD")
 exit 1
}finally{if([IO.File]::Exists($tmp)){[IO.File]::Delete($tmp)}}
