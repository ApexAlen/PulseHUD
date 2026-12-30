param([string]$Iscc, [switch]$CompileOnly, [switch]$PackageOnly)
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
New-Item -ItemType Directory build -Force | Out-Null
if(!$PackageOnly){
 cargo test --release --locked
 if($LASTEXITCODE){throw 'Tests failed'}
 cargo build --release --locked --features installer
 if($LASTEXITCODE){throw 'Build failed'}
 Copy-Item target/release/PulseHUD.exe build/
}
if(!$CompileOnly){
 $dep=Join-Path $PSScriptRoot 'installer/deps/PawnIO_setup.exe'
 if(!(Test-Path -LiteralPath $dep)){
  New-Item -ItemType Directory -Force installer/deps|Out-Null
  Invoke-WebRequest 'https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe' -OutFile $dep
 }
 if((Get-FileHash -LiteralPath $dep).Hash -ne '1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032' -or (Get-AuthenticodeSignature -LiteralPath $dep).Status -ne 'Valid'){throw 'PawnIO verification failed'}
 if(!$Iscc){$Iscc=(Get-Command ISCC.exe).Source}
 & $Iscc /Qp installer/PulseHUD.iss
 if($LASTEXITCODE){throw 'Installer build failed'}
}

