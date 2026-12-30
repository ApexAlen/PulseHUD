using namespace System.Security.Cryptography
param([string]$Key,[string]$Exe,[string]$OutDir,[switch]$Initialize)
$ErrorActionPreference='Stop'
$r=[RSA]::Create(3072)
try{
if($Initialize){
 if(Test-Path -LiteralPath $Key){throw 'Key already exists'}
 $secret=[ProtectedData]::Protect($r.ExportPkcs8PrivateKey(),$null,[DataProtectionScope]::CurrentUser)
 [IO.File]::WriteAllBytes($Key,$secret)
 [IO.File]::WriteAllText("$PSScriptRoot/src/update.pub",$r.ToXmlString($false))
 return
}
$bytes=[ProtectedData]::Unprotect([IO.File]::ReadAllBytes($Key),$null,[DataProtectionScope]::CurrentUser)
$used=0
$r.ImportPkcs8PrivateKey($bytes,[ref]$used)
if($r.ToXmlString($false) -cne [IO.File]::ReadAllText("$PSScriptRoot/src/update.pub")){throw 'Key mismatch'}
$f=Get-Item -LiteralPath $Exe
$v=$f.VersionInfo.ProductVersion
if($v -notmatch '^\d+\.\d+\.\d+$'){throw 'Invalid version'}
[byte[]]$payload=[Text.Encoding]::ASCII.GetBytes("PulseHUD-x64-v$v`n")+[IO.File]::ReadAllBytes($f.FullName)
$sig=$r.SignData($payload,[HashAlgorithmName]::SHA256,[RSASignaturePadding]::Pkcs1)
[IO.File]::WriteAllBytes((Join-Path $OutDir "PulseHUD-$v-Update-x64.phu"),[byte[]]($sig+$payload))
}finally{$r.Dispose()}
