; Sorbi's Windows installer (Inno Setup 6.3 or newer). One installer for x64 and ARM64
; PCs: it installs the program built for the PC it runs on. It installs for the current user, so
; it needs no administrator rights.
; Build: ISCC /DAppVersion=1.2.3 packaging\windows\installer.iss
;   after: cargo build --release --target x86_64-pc-windows-msvc
;          cargo build --release --target aarch64-pc-windows-msvc

#ifndef AppVersion
  #define AppVersion "0.0.0-dev"
#endif
#define AppName "Sorbi"
#define AppExe "sorbi.exe"

[Setup]
; Never change AppId: Windows uses it to recognise updates of the same app.
AppId={{D6D3EC26-C62E-49C5-A619-2F9F52DFF2CB}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Sorbi contributors
SourceDir=..\..
OutputDir=dist
OutputBaseFilename=sorbi-{#AppVersion}-windows-setup
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible or arm64
ArchitecturesInstallIn64BitMode=x64compatible or arm64
MinVersion=10.0
SetupIconFile=assets\sorbi.ico
UninstallDisplayIcon={app}\sorbi.ico
UninstallDisplayName={#AppName}
CloseApplications=yes
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

; The installer speaks the languages Inno Setup ships with; the app itself speaks eleven.
[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"

[CustomMessages]
es.AutoStart=Abrir Sorbi al iniciar sesión
en.AutoStart=Open Sorbi when you sign in
fr.AutoStart=Ouvrir Sorbi à l'ouverture de session
pt.AutoStart=Abrir o Sorbi ao iniciar a sessão
ru.AutoStart=Открывать Sorbi при входе в систему
de.AutoStart=Sorbi bei der Anmeldung öffnen
ja.AutoStart=サインイン時に Sorbi を開く
es.Options=Opciones:
en.Options=Options:
fr.Options=Options :
pt.Options=Opções:
ru.Options=Параметры:
de.Options=Optionen:
ja.Options=オプション:

[Tasks]
Name: "autostart"; Description: "{cm:AutoStart}"; GroupDescription: "{cm:Options}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "target\x86_64-pc-windows-msvc\release\{#AppExe}"; DestDir: "{app}"; Check: not IsArm64; Flags: ignoreversion
Source: "target\aarch64-pc-windows-msvc\release\{#AppExe}"; DestDir: "{app}"; Check: IsArm64; Flags: ignoreversion
Source: "assets\sorbi.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\sorbi.ico"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\sorbi.ico"; Tasks: desktopicon
Name: "{userstartup}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\sorbi.ico"; Tasks: autostart

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
