; UniLoader installer (Inno Setup 6). Built by .github/workflows/release.yml:
;   iscc /DAppVersion=0.2.0 /DSourceExe=path\to\uniloader.exe installer\uniloader.iss
; Installs for the current user only, so it never asks for admin rights.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\target\release\uniloader.exe"
#endif

[Setup]
AppId={{6F1E3C2A-9B4D-4C8E-A1F7-5D2B8E0C4A91}
AppName=UniLoader
AppVersion={#AppVersion}
AppVerName=UniLoader {#AppVersion}
AppPublisher=PoatanP
AppPublisherURL=https://github.com/PoatanP/UniLoader
AppSupportURL=https://github.com/PoatanP/UniLoader/issues
AppUpdatesURL=https://github.com/PoatanP/UniLoader/releases
VersionInfoVersion={#AppVersion}
VersionInfoProductName=UniLoader
VersionInfoDescription=UniLoader Setup
; Same folder the app's own "install" button uses.
DefaultDirName={localappdata}\Programs\UniLoader
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=UniLoader-Setup-{#AppVersion}
SetupIconFile=..\crates\uniloader-app\assets\logo\uniloader.ico
UninstallDisplayIcon={app}\UniLoader.exe
UninstallDisplayName=UniLoader
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
LicenseFile=..\LICENSE

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "UniLoader.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
; The AppUserModelID matches the app's, so taskbar pins and the custom
; taskbar icon keep working.
Name: "{userprograms}\UniLoader"; Filename: "{app}\UniLoader.exe"; AppUserModelID: "PoatanP.UniLoader"
Name: "{userdesktop}\UniLoader"; Filename: "{app}\UniLoader.exe"; AppUserModelID: "PoatanP.UniLoader"; Tasks: desktopicon

[Run]
Filename: "{app}\UniLoader.exe"; Description: "{cm:LaunchProgram,UniLoader}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Settings, accounts and instances in %APPDATA%\UniLoader are kept.
Type: filesandordirs; Name: "{app}"
