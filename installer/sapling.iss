#ifndef MyAppVersion
  #define MyAppVersion "1.0.0"
#endif

[Setup]
AppId={{B1D6A3F4-92C7-4E58-8D0B-6F3A57E1C924}
AppName=Sapling
AppVersion={#MyAppVersion}
AppVerName=Sapling {#MyAppVersion}
AppPublisher=Sapling
DefaultDirName={localappdata}\Programs\Sapling
DefaultGroupName=Sapling
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputDir=..\dist
OutputBaseFilename=Sapling-Setup
SetupIconFile=..\assets\sapling.ico
UninstallDisplayIcon={app}\sapling.exe
LicenseFile=..\LICENSE
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "startup"; Description: "Start Sapling automatically when Windows starts"; GroupDescription: "Additional options:"; Flags: unchecked
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional options:"; Flags: unchecked

[Files]
Source: "..\target\release\sapling.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\tweaks\*"; DestDir: "{app}\tweaks"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Sapling"; Filename: "{app}\sapling.exe"
Name: "{group}\Start Sapling Shell"; Filename: "{app}\sapling.exe"; Parameters: "--shell"
Name: "{group}\Restore Windows Taskbar"; Filename: "{app}\sapling.exe"; Parameters: "--restore"
Name: "{group}\Uninstall Sapling"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Sapling"; Filename: "{app}\sapling.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Sapling"; ValueData: """{app}\sapling.exe"" --shell"; Tasks: startup; Flags: uninsdeletevalue

[Run]
Filename: "{app}\sapling.exe"; Description: "Open Sapling Launcher"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM sapling.exe"; Flags: runhidden; RunOnceId: "StopSapling"
Filename: "{app}\sapling.exe"; Parameters: "--restore"; Flags: runhidden; RunOnceId: "RestoreTaskbar"

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM sapling.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM macshell.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := '';
end;
