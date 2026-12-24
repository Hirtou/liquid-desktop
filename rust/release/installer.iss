; Установщик Liquid Desktop на Rust (Inno Setup 6). Собирается из build.py, руками не нужно.
; AppId, папка и имена прежние: версия на Python обновляется этим установщиком поверх, настройки остаются.
[Setup]
AppId={{8F3B2C61-4E0A-4B7D-9A55-6C1E2D7F4A10}
AppName=Liquid Desktop
AppVersion={#AppNum} beta ({#Build})
AppVerName=Liquid Desktop {#AppNum} beta
AppPublisher=Hirtou
AppPublisherURL=https://github.com/Hirtou/liquid-desktop
AppCopyright=(c) 2026 Hirtou - https://github.com/Hirtou
AppSupportURL=https://github.com/Hirtou/liquid-desktop/issues
AppUpdatesURL=https://github.com/Hirtou/liquid-desktop/releases
DefaultDirName={localappdata}\Programs\LiquidDesktop
DefaultGroupName=Liquid Desktop
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.18362
OutputDir={#Out}
OutputBaseFilename=LiquidDesktop-setup
SetupIconFile={#Src}\liquid.ico
UninstallDisplayIcon={app}\liquid-desktop.exe
UninstallDisplayName=Liquid Desktop
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ShowLanguageDialog=no
CloseApplications=no
RestartApplications=no
LicenseFile={#Src}\LICENSE

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
en.Widgets=Desktop widgets
en.Island=Dynamic Island
en.DesktopIcons=Desktop shortcuts
en.Startup=Start with Windows:

[Tasks]
Name: "startwidgets"; Description: "{cm:Widgets}"; GroupDescription: "{cm:Startup}"
Name: "startisland"; Description: "{cm:Island}"; GroupDescription: "{cm:Startup}"
Name: "desktopicons"; Description: "{cm:DesktopIcons}"; Flags: unchecked

[InstallDelete]
; версия на Python: программа целиком, но не настройки (config.json в обеих папках остаются)
Type: filesandordirs; Name: "{app}\python"
Type: filesandordirs; Name: "{app}\desktop-widgets\widgets"
Type: filesandordirs; Name: "{app}\desktop-widgets\bundled_mods"
Type: filesandordirs; Name: "{app}\desktop-widgets\rust_glass"
Type: filesandordirs; Name: "{app}\desktop-widgets\rust_snow"
Type: filesandordirs; Name: "{app}\desktop-widgets\preview_cache"
Type: filesandordirs; Name: "{app}\desktop-widgets\__pycache__"
Type: filesandordirs; Name: "{app}\dynamic-island\__pycache__"
Type: files; Name: "{app}\desktop-widgets\*.py"
Type: files; Name: "{app}\desktop-widgets\*.pyd"
Type: files; Name: "{app}\dynamic-island\*.py"
Type: files; Name: "{app}\README.md"

[Files]
Source: "{#Src}\*"; DestDir: "{app}"; Excludes: "*.bat"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\Liquid Desktop\{cm:Widgets}"; Filename: "{app}\liquid-desktop.exe"; WorkingDir: "{app}"
Name: "{userprograms}\Liquid Desktop\{cm:Island}"; Filename: "{app}\liquid-desktop.exe"; Parameters: "--island"; WorkingDir: "{app}"
Name: "{userdesktop}\{cm:Widgets}"; Filename: "{app}\liquid-desktop.exe"; WorkingDir: "{app}"; Tasks: desktopicons
Name: "{userdesktop}\{cm:Island}"; Filename: "{app}\liquid-desktop.exe"; Parameters: "--island"; WorkingDir: "{app}"; Tasks: desktopicons

[Registry]
; при тихом обновлении автозапуск, который человек выключил, не возвращаем
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "DesktopWidgets"; ValueData: """{app}\liquid-desktop.exe"" --tray"; Tasks: startwidgets; Check: WantRun('DesktopWidgets')
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "DynamicIsland"; ValueData: """{app}\liquid-desktop.exe"" --island"; Tasks: startisland; Check: WantRun('DynamicIsland')

[Run]
Filename: "{app}\liquid-desktop.exe"; WorkingDir: "{app}"; Flags: nowait
Filename: "{app}\liquid-desktop.exe"; Parameters: "--island"; WorkingDir: "{app}"; Flags: nowait; Check: WantIsland

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -Command ""Get-Process liquid-desktop -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -like '{app}\*' } | Stop-Process -Force"""; Flags: runhidden waituntilterminated; RunOnceId: "StopApps"
; убрать свои хуки AI-помощников и вернуть на стол ярлыки из виджетов «Папка»
Filename: "{app}\liquid-desktop.exe"; Parameters: "--cleanup"; WorkingDir: "{app}"; Flags: waituntilterminated; RunOnceId: "Cleanup"

[UninstallDelete]
Type: files; Name: "{app}\*.log"
Type: filesandordirs; Name: "{app}\logs"
Type: filesandordirs; Name: "{app}\icon_cache"

[Code]
var
  Update: Boolean; // поверх прошлой версии

function WantRun(Name: String): Boolean;
begin
  Result := (not WizardSilent) or (not Update) or RegValueExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', Name);
end;

// остров, который закрыли через «Выход» или выключили совсем, обновление не включает
function WantIsland: Boolean;
begin
  Result := (not WizardSilent) or not FileExists(ExpandConstant('{app}\dynamic-island\stopped'));
end;

// закрыть запущенные из этой папки виджеты и остров — и на Rust, и на Python
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Update := FileExists(ExpandConstant('{app}\version.json'));
  Exec('powershell.exe', '-NoProfile -Command "Get-Process liquid-desktop,pythonw,python -ErrorAction SilentlyContinue | Where-Object { $_.Path -like ''' +
       ExpandConstant('{app}') + '\*'' } | Stop-Process -Force"', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
  Result := '';
end;

// автозапуск — только свой: у копии из другой папки имена записей те же
procedure DropRun(Name: String);
var
  Value: String;
begin
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', Name, Value) and
     (Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Value)) > 0) then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', Name);
end;

procedure DropTask;
var
  Code: Integer;
begin
  Exec('powershell.exe', '-NoProfile -Command "$t = Get-ScheduledTask -TaskName ''LiquidDesktop Widgets'' -ErrorAction SilentlyContinue; ' +
       'if ($t -and ($t.Actions | Where-Object { ($_.Execute + $_.Arguments) -like ''*' + ExpandConstant('{app}') + '\*'' })) ' +
       '{ Unregister-ScheduledTask -TaskName ''LiquidDesktop Widgets'' -Confirm:$false }"', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    DropRun('DesktopWidgets');
    DropRun('DynamicIsland');
    DropTask;
  end;
end;
