#define Ver "2.3.0"
[Setup]
LicenseFile=..\LICENSE
SetupIconFile=..\assets\PulseHUD.ico
AppId={{3C54AAAE-A91C-4935-B0C6-1C1783CE6C6B}
AppName=Pulse HUD
AppVersion={#Ver}
AppPublisher=Pulse HUD contributors
VersionInfoVersion={#Ver}.0
VersionInfoProductVersion={#Ver}.0
VersionInfoCompany=Pulse HUD contributors
VersionInfoDescription=Pulse HUD 游戏性能监控安装程序
DefaultDirName={autopf}\Pulse HUD
DisableProgramGroupPage=yes
DisableWelcomePage=no
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
PrivilegesRequired=admin
OutputDir=..\build
OutputBaseFilename=PulseHUD-{#Ver}-Setup-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\PulseHUD.exe
CloseApplications=no
SetupLogging=no
[Languages]
Name: "zh"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; Flags: unchecked
[Files]
Source: "..\build\PulseHUD.exe"; DestName: "UpgradeCheck.exe"; Flags: dontcopy
Source: "..\build\PulseHUD.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\build\PresentMon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\*"; DestDir: "{app}"
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\docs\使用说明.txt"; DestDir: "{app}"
[Icons]
Name: "{autoprograms}\Pulse HUD"; Filename: "{app}\PulseHUD.exe"
Name: "{autodesktop}\Pulse HUD"; Filename: "{app}\PulseHUD.exe"; Tasks: desktopicon
[Run]
Filename: "{app}\PulseHUD.exe"; Description: "运行 Pulse HUD"; Flags: nowait postinstall skipifsilent unchecked








[UninstallRun]
Filename: "{app}\PulseHUD.exe"; Parameters: "--remove-startup"; Flags: runhidden waituntilterminated skipifdoesntexist

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  ExtractTemporaryFile('UpgradeCheck.exe');
  if not Exec(ExpandConstant('{tmp}\UpgradeCheck.exe'), '--prepare-upgrade "' + ExpandConstant('{app}\PulseHUD.exe') + '"', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    Result := '无法结束旧版 Pulse HUD，本次尚未替换应用文件。请重试。';
end;
