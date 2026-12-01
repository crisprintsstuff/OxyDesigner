; OxyDesigner Windows installer (Inno Setup 6).
;
; Per-user install: no administrator prompt, a Start Menu group and an
; uninstaller. Projects live wherever the user saves them; autosave recovery
; files live in the per-user data folder and an uninstall leaves them.
;
; ISCC /DMyVersion=0.0.1 /DSourceDir=... /DOutDir=... oxydesigner.iss

#ifndef MyVersion
  #define MyVersion "0.0.1"
#endif
#ifndef SourceDir
  #define SourceDir "staging"
#endif
#ifndef OutDir
  #define OutDir "dist"
#endif

#define MyAppName "OxyDesigner"
#define MyAppPublisher "The OxyDesigner Contributors"
#define MyAppExe "oxydesigner.exe"

[Setup]
AppId={{10744E97-176A-4829-8CA2-420FAF4CFD17}
AppName={#MyAppName}
AppVersion={#MyVersion}
AppVerName={#MyAppName} {#MyVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\OxyDesigner
DefaultGroupName=OxyDesigner
DisableProgramGroupPage=yes
DisableDirPage=no
OutputDir={#OutDir}
OutputBaseFilename=OxyDesigner-v{#MyVersion}-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
WizardStyle=modern
UninstallDisplayIcon={app}\{#MyAppExe}
CloseApplications=no
UsedUserAreasWarning=no

[Files]
Source: "{#SourceDir}\oxydesigner.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE-ROBOTO"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\PROVENANCE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\INSTALL.txt"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Icons]
Name: "{userdesktop}\OxyDesigner"; Filename: "{app}\{#MyAppExe}"; Tasks: desktopicon
Name: "{group}\OxyDesigner"; Filename: "{app}\{#MyAppExe}"; Comment: "3D garment design and cloth simulation"
Name: "{group}\Uninstall OxyDesigner"; Filename: "{uninstallexe}"

[Run]
Filename: "{app}\{#MyAppExe}"; Description: "Launch OxyDesigner"; Flags: nowait postinstall skipifsilent
