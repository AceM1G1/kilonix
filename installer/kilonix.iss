; Inno Setup script for Kilonix (https://jrsoftware.org/isinfo.php)
; Build:  ISCC.exe /DAppVersion=0.1.0-beta.5 installer\kilonix.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
; Never change this id: it lets new versions replace old ones cleanly.
AppId={{6FD85E82-AB64-4F64-B5FE-CAAA5C15C984}
AppName=Kilonix
AppVersion={#AppVersion}
AppPublisher=Kilonix
AppPublisherURL=https://github.com/AceM1G1/kilonix
AppSupportURL=https://github.com/AceM1G1/kilonix/issues
AppUpdatesURL=https://github.com/AceM1G1/kilonix/releases
; Per-user install: no administrator rights, and the in-app updater can replace the program file.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Kilonix
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=Kilonix-Setup-v{#AppVersion}
SetupIconFile=..\launcher\assets\kilonix.ico
UninstallDisplayIcon={app}\kilonix.exe
UninstallDisplayName=Kilonix
InfoBeforeFile=what-it-does.txt
LicenseFile=terms.txt
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\release\kilonix.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Kilonix"; Filename: "{app}\kilonix.exe"
Name: "{autodesktop}\Kilonix"; Filename: "{app}\kilonix.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\kilonix.exe"; Description: "Launch Kilonix"; Flags: nowait postinstall skipifsilent

[Code]
// The uninstaller never deletes anything of yours without asking.
// Save-file backups (%LOCALAPPDATA%\Kilonix\backups) are never touched by it.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    if MsgBox('Also delete Kilonix settings, per-game settings and the removal history?' + #13#10 + #13#10 +
              'Your save-file backups are NOT deleted.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{userappdata}\Kilonix'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\Kilonix\art'), True, True, True);
    end;
  end;
end;
