#define Ver "1.1.0"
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
AppMutex=PulseHUD7900Mutex
SetupLogging=no
[Languages]
Name: "zh"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; Flags: unchecked
[Files]
Source: "..\build\PulseHUD.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\build\PresentMon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\PresentMon-License.txt"; DestDir: "{app}"
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\docs\使用说明.txt"; DestDir: "{app}"
[Icons]
Name: "{autoprograms}\Pulse HUD"; Filename: "{app}\PulseHUD.exe"
Name: "{autodesktop}\Pulse HUD"; Filename: "{app}\PulseHUD.exe"; Tasks: desktopicon
[Run]
Filename: "{app}\PulseHUD.exe"; Description: "运行 Pulse HUD"; Flags: nowait postinstall skipifsilent unchecked



