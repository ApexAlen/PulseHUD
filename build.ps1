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
 cargo test --release --locked
 if($LASTEXITCODE){throw 'Tests failed'}
 cargo build --release --locked --features installer
 if($LASTEXITCODE){throw 'Build failed'}
 Copy-Item target/release/PulseHUD.exe, vendor/RyzenSMU.bin build/
}
if(!$CompileOnly){
 if(!$Iscc){$Iscc=(Get-Command ISCC.exe).Source}
 & $Iscc /Qp installer/PulseHUD.iss
 if($LASTEXITCODE){throw 'Installer build failed'}
}
