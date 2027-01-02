#define Version GetEnv("STACKS_VERSION")

[Setup]
AppId={{E0CA9B91-F57E-4570-93AD-E51D641DFAFC}
AppName=Stacks
AppVersion={#Version}
AppPublisher=Stacks contributors
AppPublisherURL=https://github.com/thinkwithstacks/stacks
DefaultDirName={autopf}\Stacks
DefaultGroupName=Stacks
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

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\target\release\stacks.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Stacks"; Filename: "{app}\stacks.exe"
Name: "{autodesktop}\Stacks"; Filename: "{app}\stacks.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\stacks.exe"; Description: "{cm:LaunchProgram,Stacks}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\stacks.exe"; Flags: nowait runasoriginaluser; Check: Relaunch

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;
