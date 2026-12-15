#define MyAppName "LinkFixer"
#define MyAppVersion "1.0.0"
#define MyAppExeName "linkfixer.exe"

[Setup]
AppId={{8F3A2B1C-5D4E-4A6B-9C2F-1E7A3B5D8F40}}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=LinkFixer
DefaultDirName={autopf}\LinkFixer
DefaultGroupName=LinkFixer
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputDir=target\installer
OutputBaseFilename=LinkFixer-Setup
SetupIconFile=assets\app.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
CloseApplications=yes

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Crear un acceso directo en el escritorio"; GroupDescription: "Accesos directos:"; Flags: unchecked
Name: "autostart"; Description: "Iniciar LinkFixer con Windows (oculto en la bandeja)"; GroupDescription: "Arranque:"; Flags: unchecked

[Files]
Source: "target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "LinkFixer"; ValueData: """{app}\{#MyAppExeName}"" --background"; Flags: uninsdeletevalue; Tasks: autostart

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Desinstalar LinkFixer"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Abrir LinkFixer"; Flags: nowait postinstall skipifsilent

[Code]
procedure KillLinkFixer;
var
  ResultCode: Integer;
begin
  Exec('taskkill.exe', '/F /IM linkfixer.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    KillLinkFixer;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    KillLinkFixer;
end;