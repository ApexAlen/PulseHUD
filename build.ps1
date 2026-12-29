param([string]$Iscc, [switch]$CompileOnly, [switch]$PackageOnly)
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$hash='809C339627136CB618B1C702A330045614D90BED42A9A4C74F0D817D8142845A'
New-Item -ItemType Directory build -Force | Out-Null
if(!(Test-Path build/PresentMon.exe)){
 Invoke-WebRequest 'https://github.com/GameTechDev/PresentMon/releases/download/v2.6.1/PresentMon-2.6.1-x64.exe' -OutFile build/PresentMon.exe
}
if((Get-FileHash build/PresentMon.exe).Hash -ne $hash){throw 'Unexpected PresentMon SHA256'}
if(!$PackageOnly){
 $csc="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
 & $csc /nologo /target:winexe /win32icon:assets\PulseHUD.ico /platform:x64 /optimize+ /out:build/PulseHUD.exe src\*.cs
 if($LASTEXITCODE){throw 'Compile failed'}
 & $csc /nologo /target:exe /main:Runner /platform:x64 /out:build/Tests.exe src\*.cs tests\*.cs
 if($LASTEXITCODE){throw 'Test compile failed'}
 & ./build/Tests.exe
 if($LASTEXITCODE){throw 'Test failed'}
 Write-Output 'Rules, preferences and frame statistics passed.'
}
if(!$CompileOnly){
 if(!$Iscc){$Iscc=(Get-Command ISCC.exe).Source}
 & $Iscc /Qp installer/PulseHUD.iss
 if($LASTEXITCODE){throw 'Installer build failed'}
}



