; Windows installer of Stacks. Built by .github/workflows/release-binaries.yml:
;   STACKS_VERSION=0.2.0 iscc packaging/windows/stacks.iss   (makes dist/stacks-windows-x86_64-setup.exe)
#define Version GetEnv("STACKS_VERSION")

[Setup]
AppId={{9A5A9701-FBF2-446B-8861-E78C81C9CA55}
AppName=Stacks
AppVersion={#Version}
AppPublisher=Stacks contributors
AppPublisherURL=https://github.com/jag3773/stacks
DefaultDirName={autopf}\Stacks
DefaultGroupName=Stacks
; Installed for the current user only (%LOCALAPPDATA%\Programs\Stacks): no administrator prompt.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=stacks.ico
UninstallDisplayIcon={app}\stacks.exe
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=stacks-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\target\release\stacks.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Stacks"; Filename: "{app}\stacks.exe"
Name: "{autodesktop}\Stacks"; Filename: "{app}\stacks.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\stacks.exe"; Description: "{cm:LaunchProgram,Stacks}"; Flags: nowait postinstall skipifsilent
; Update started by the app (setup /VERYSILENT ... /RELAUNCH=1): the app opens again by itself.
Filename: "{app}\stacks.exe"; Flags: nowait runasoriginaluser; Check: Relaunch

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;
