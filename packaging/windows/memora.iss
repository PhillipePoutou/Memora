; Installateur Windows de Memora (Inno Setup 6), pour le compte courant seulement.
; Définitions attendues : Version, Source (dossier de Memora.exe et LICENCES.txt), Sortie.
[Setup]
; Identité de l'application : ne jamais la changer, les mises à niveau en dépendent.
AppId={{FFEE6B0F-CB56-48AE-BF43-7E4DBE8197C7}
AppName=Memora
AppVersion={#Version}
AppVerName=Memora {#Version}
AppPublisher=Projet Memora
AppPublisherURL=https://github.com/PhillipePoutou/Memora
; Surtout pas {localappdata}\Memora : c'est le dossier des données de l'élève.
DefaultDirName={localappdata}\Programs\Memora
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
CloseApplications=yes
SetupIconFile=..\icons\memora.ico
UninstallDisplayIcon={app}\Memora.exe
OutputDir={#Sortie}
OutputBaseFilename=memora-{#Version}-windows-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Files]
Source: "{#Source}\Memora.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\LICENCES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; L'identifiant est celui des notifications (desktop/src/reminders/system.rs).
Name: "{userprograms}\Memora"; Filename: "{app}\Memora.exe"; AppUserModelID: "io.github.phillipepoutou.memora"

[Run]
Filename: "{app}\Memora.exe"; Description: "Ouvrir Memora"; Flags: nowait postinstall skipifsilent
