#define Ver "3.0.1"
[Setup]
LicenseFile=..\LICENSE
SetupIconFile=..\assets\PulseHUD.ico
AppId={{3C54AAAE-A91C-4935-B0C6-1C1783CE6C6B}
AppName=Pulse HUD
AppVersion={#Ver}
AppPublisher=Pulse HUD contributors
VersionInfoVersion=3.0.1.2
VersionInfoProductVersion=3.0.1.0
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
Name: "pawnio"; Description: "安装或升级 PawnIO 2.2.0 官方签名版（用于 CPU 温度和功耗，已有可用版本时跳过）"
Name: "desktopicon"; Description: "创建桌面快捷方式"; Flags: unchecked
[Files]
Source: "deps\PawnIO_setup.exe"; Flags: dontcopy
Source: "..\build\PulseHUD.exe"; DestName: "UpgradeCheck.exe"; Flags: dontcopy
Source: "..\build\PulseHUD.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\*.txt"; DestDir: "{app}"
Source: "..\vendor\*.zip"; DestDir: "{app}"
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\docs\使用说明.txt"; DestDir: "{app}"
[Icons]
Name: "{autoprograms}\Pulse HUD"; Filename: "{app}\PulseHUD.exe"
Name: "{autodesktop}\Pulse HUD"; Filename: "{app}\PulseHUD.exe"; Tasks: desktopicon
[Run]
Filename: "{app}\PulseHUD.exe"; Description: "运行 Pulse HUD"; Flags: nowait postinstall runascurrentuser skipifsilent unchecked








[UninstallRun]
Filename: "{app}\PulseHUD.exe"; Parameters: "--remove-startup"; Flags: runhidden waituntilterminated skipifdoesntexist

[Code]
function EnsurePawn(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  Temp, Lib: String;
  Ver: Int64;
begin
  Result := '';
  if not WizardIsTaskSelected('pawnio') then Exit;
  Lib := ExpandConstant('{commonpf64}\PawnIO\PawnIOLib.dll');
  if FileExists(Lib) and RegKeyExists(HKLM64, 'SYSTEM\CurrentControlSet\Services\PawnIO') then
    if GetPackedVersion(Lib, Ver) then
      if ComparePackedVersion(Ver, PackVersionComponents(2,2,0,0)) >= 0 then Exit;
  ExtractTemporaryFile('PawnIO_setup.exe');
  Temp := ExpandConstant('{tmp}\PawnIO_setup.exe');
  if CompareText(GetSHA256OfFile(Temp),'1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032') <> 0 then
  begin
    Result := '驱动安装包校验失败，已停止。';
    Exit;
  end;
  if not Exec(Temp, '-install -silent', ExpandConstant('{tmp}'), SW_HIDE, ewWaitUntilTerminated, Code) then
    Result := '无法启动 PawnIO 安装。请重试或取消勾选驱动组件。'
  else if Code = 3010 then NeedsRestart := True
  else if (Code <> 0) or not FileExists(Lib) or not RegKeyExists(HKLM64, 'SYSTEM\CurrentControlSet\Services\PawnIO') then
    Result := 'PawnIO 未就绪，返回码 ' + IntToStr(Code) + '。请重试或取消勾选驱动组件继续基础安装。';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  ExtractTemporaryFile('UpgradeCheck.exe');
  if not Exec(ExpandConstant('{tmp}\UpgradeCheck.exe'), '--prepare-upgrade "' + ExpandConstant('{app}\PulseHUD.exe') + '"', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    Result := '无法结束旧版 Pulse HUD，本次尚未替换应用文件。请重试。';
  if Result = '' then Result := EnsurePawn(NeedsRestart);
end;




