; Inno Setup script for the Rust preview of Cadent: packaging\cadent.iss with
; the identity changed and as little else as possible. It wraps the directory
; build.ps1 assembles in a per-user installer.
;
; It is a different app to Windows from the Cadent that packaging\cadent.iss
; installs, on purpose, so that the two can sit side by side and neither can
; upgrade, replace or uninstall the other:
;
;   - its own AppId, so Setup never treats one as an earlier version of the
;     other and each has its own entry under Installed apps;
;   - its own folder, {localappdata}\Programs\Cadent Rust;
;   - its own data folder, {localappdata}\Cadent Rust, compiled into the
;     executables (CADENT_DATA_NAME), so it never opens the other's settings,
;     history or models;
;   - its own executable name, CadentRust.exe: packaging\cadent.iss stops
;     Cadent.exe by image name before it installs and when it uninstalls,
;     and image names do not tell upper case from lower;
;   - its own login entry, "Cadent (Rust prototype)", and its own
;     single-instance name, both compiled in.
;
; Unsigned, as packaging\cadent.iss is when no credentials are configured.
; Nothing here is wired into the release, signing or Store workflows.
;
; Compile:  ISCC.exe [/DAppVersion=x.y.z] /DPayload=<dir> /DOutput=<dir> cadent-rust.iss
; Requires: the directory build.ps1 assembles.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Payload
  #error Pass /DPayload=<the directory build.ps1 assembled>
#endif
#ifndef Output
  #define Output Payload + "\..\installer"
#endif

[Setup]
AppId={{8C0B6C1E-5A0D-4F57-9C1B-6E2F3D7A41B2}
AppName=Cadent (Rust preview)
AppVersion={#AppVersion}
AppPublisher=Mike Allison
AppPublisherURL=https://github.com/mikeallisonJS/cadent
DefaultDirName={autopf}\Cadent Rust
DisableProgramGroupPage=yes
; Per-user: {autopf} resolves to {localappdata}\Programs, no admin prompt.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#Output}
OutputBaseFilename=Cadent-Rust-Preview-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile={#SourcePath}\..\..\..\packaging\icons\cadent.ico
UninstallDisplayIcon={app}\CadentRust.exe

[Tasks]
; Off by default; the Settings window toggles the same value.
Name: "autostart"; Description: "Start Cadent (Rust preview) when you sign in"; Flags: unchecked

[Files]
Source: "{#Payload}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
; The id is compiled into the executables too (CADENT_APP_USER_MODEL_ID in
; build.ps1), so that Windows files the tray icon's notifications under this
; shortcut's name and gives them a switch of their own in Settings.
Name: "{autoprograms}\Cadent (Rust preview)"; Filename: "{app}\CadentRust.exe"; \
  AppUserModelID: "MikeAllison.Cadent.RustPreview"

[Registry]
; The value the app itself manages (rust\src\platform\win32\autostart.rs).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; \
  ValueType: string; ValueName: "Cadent (Rust prototype)"; ValueData: """{app}\CadentRust.exe"""; \
  Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\CadentRust.exe"; Description: "Launch Cadent (Rust preview)"; \
  Flags: postinstall nowait skipifsilent

[UninstallRun]
; The tray app holds no visible window, so Restart Manager can't close it —
; stop it outright before removing files. Its speech worker, its windows and
; its cleanup server all end with it; none is named here, because
; llama-server.exe is a name other people's programs have too.
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM CadentRust.exe"; \
  Flags: runhidden; RunOnceId: "KillCadentRust"

[Code]
procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  { Upgrades hit locked files if the preview is running; stop it first. }
  if CurStep = ssInstall then
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM CadentRust.exe', '',
         SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usPostUninstall then
    exit;

  { The Settings window can enable autostart after install, which the
    Tasks-gated uninsdeletevalue wouldn't cover — always clear the Run value. }
  RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run',
                 'Cadent (Rust prototype)');

  { Settings, history and downloaded models live in %LOCALAPPDATA%\Cadent Rust
    and survive uninstall unless the user opts in. Silent uninstalls always
    leave the data. %LOCALAPPDATA%\Cadent is another app's and is never
    touched. }
  if not UninstallSilent then
    if MsgBox('Also delete your Cadent (Rust preview) data (settings, '
              + 'dictation history, downloaded models)?' + #13#10#13#10
              + 'Choose No to keep it for a future install.',
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{localappdata}\Cadent Rust'), True, True, True);
end;
