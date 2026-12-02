; PavoHorizon's Windows installer (Inno Setup 6), built by .github/workflows/build-windows.yml:
;   iscc /DAppVersion=1.2.0 /DSource=path\to\horizon-launcher.exe /Odist packaging\windows\setup.iss
; It installs for this user only, without administrator rights, in its own per-user install directory
; (%LOCALAPPDATA%\Programs\PavoHorizon), so it cannot replace the original launcher. Uninstalling
; keeps PavoHorizon game data in (%APPDATA%\pavohorizon) unless the user explicitly removes it.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Source
  #define Source "..\..\launcher\target\release\horizon-launcher.exe"
#endif
#define AppName "PavoHorizon"
#define AppExe "PavoHorizon.exe"

[Setup]
AppId={{6F0C3B7E-4A1D-4C8B-9E52-3D7A1F2B8C90}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=PavoHorizon
AppPublisherURL=https://github.com/ale5is/plataforma
AppSupportURL=https://github.com/ale5is/plataforma/issues
AppUpdatesURL=https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml
DefaultDirName={localappdata}\Programs\PavoHorizon
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=PavoHorizon-Setup
SetupIconFile=..\icons\horizon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=force

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Source}"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
