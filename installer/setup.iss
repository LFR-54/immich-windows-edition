#ifndef Release
  ; Le numéro de la version ne s'écrit qu'à un endroit.
  #define ReleaseFile FileOpen(SourcePath + "release.txt")
  #define Release Trim(FileRead(ReleaseFile))
  #expr FileClose(ReleaseFile)
#endif
#ifndef Style
  #define Style "dynamic"
#endif
; Jusqu'à la 4.0.1.3, le programme s'appelait autrement. L'identifiant ne change pas : c'est par lui que Windows
; reconnaît une installation à mettre à jour.
#ifdef TrialBuild
  #define Product "Immich Windows Edition Essai"
  #define Former "Vitrine Essai"
  #define Identifier "Vitrine.Essai.15477944"
#else
  #define Product "Immich Windows Edition"
  #define Former "Vitrine"
  #define Identifier "Vitrine.500575bb-6c8c-4368-a1df-2ab9e5593d47"
#endif
#define Program "ImmichWindowsEdition"
#define Run "Software\Microsoft\Windows\CurrentVersion\Run"
#define Uninstall "Software\Microsoft\Windows\CurrentVersion\Uninstall\" + Identifier + "_is1"
#define Approved "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

#ifndef SourceRelease
  #define SourceRelease Release
#endif
[Setup]
#ifdef Capture
  #ifndef TrialBuild
    #error Capture requires TrialBuild
  #endif
Uninstallable=no
UsePreviousAppDir=no
#endif
AppId={#Identifier}
AppName={#Product}
AppVersion={#Release}
AppVerName={#Product} {#Release}
DefaultDirName={autopf}\{#Product}
DefaultGroupName={#Product}
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
DisableWelcomePage=yes
PrivilegesRequired=lowest
; Inno 7.1.1 passes this restriction to the unelevated app it starts.
; PostgreSQL needs the account's private junctions for non-ASCII names.
; setup.mjs rejects junctions in the paths being installed or removed.
RedirectionGuard=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
WizardStyle=modern {#Style} windows11
WizardSizePercent=115
SetupIconFile=..\host\assets\app.ico
; Le logo d'Immich, sur fond transparent : les mêmes images servent en clair et en sombre.
WizardImageFile=images\grande.png
WizardImageFileDynamicDark=images\grande.png
WizardSmallImageFile=images\petite.png
WizardSmallImageFileDynamicDark=images\petite.png
UninstallDisplayIcon={app}\{#Program}.exe
LicenseFile={#Bundle}\licences\AGPL-3.0.txt
CloseApplications=no
RestartApplications=no
OutputDir={#Output}
OutputBaseFilename={#StringChange(Product, " ", "-")}-{#Release}-x64
Compression=lzma2/fast
SolidCompression=yes
LZMANumBlockThreads=1
LZMAUseSeparateProcess=no
UsePreviousLanguage=yes
UsePreviousTasks=yes
SetupLogging=no
; Aucune association de fichiers : c'est ainsi que l'Explorateur relit les icônes, sinon il garde les anciennes.
ChangesAssociations=yes
UninstallFilesDir={app}\setup
ShowLanguageDialog=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Messages]
fr.WizardSelectTasks=Options
fr.SelectTasksDesc=Démarrage et raccourci
fr.SelectTasksLabel2=Choisissez les options à activer, puis cliquez sur Suivant.
en.WizardSelectTasks=Options
en.SelectTasksDesc=Startup and shortcut
en.SelectTasksLabel2=Choose your options, then click Next.

[CustomMessages]
fr.Folders=Où conserver votre photothèque ?
en.Folders=Where should your library be stored?
fr.FolderHint=Prévoyez 3 Go pour vos données et 2 Go pour le programme sur un disque local NTFS.
en.FolderHint=Allow 3 GB for data and 2 GB for the application on a local NTFS drive.
fr.FolderDetails=Base de données, aperçus, sauvegardes et fichiers envoyés.
en.FolderDetails=Database, previews, backups and uploaded files.
fr.Data=Dossier des données
en.Data=Data folder
fr.Program=Dossier du programme
en.Program=Application folder
fr.Advanced=Changer le dossier du programme
en.Advanced=Change application folder
fr.Startup=Démarrer avec Windows
en.Startup=Start with Windows
fr.Desktop=Créer un raccourci sur le bureau
en.Desktop=Create a desktop shortcut
fr.DriveError=Choisissez un dossier sur un disque local fixe NTFS. Les lecteurs réseau, les volumes virtuels et les jonctions ne conviennent pas.
en.DriveError=Choose a folder on a fixed local NTFS disk. Network drives, virtual volumes and junctions are unsupported.
fr.SpaceError=Espace insuffisant. Prévoyez 3 Go pour les données et de la place pour la nouvelle version du programme.
en.SpaceError=Insufficient space. Allow 3 GB for data and enough room for the new version.
fr.Refused=Une version plus récente est déjà installée. Gardez cette version pour protéger votre photothèque.
en.Refused=A newer version is installed. Keep it to protect your library.
fr.Busy={#Product} est encore en cours d’exécution. Quittez le programme, puis réessayez.
en.Busy={#Product} is still running. Quit it and try again.
fr.Invalid=Impossible de vérifier l’installation. Vérifiez le dossier du programme et le fichier install.json.
en.Invalid=Could not validate this installation. Check the application folder and install.json.
fr.StartFailed={#Product} est installé, mais Windows n’a pas pu le démarrer. Ouvrez-le depuis le menu Démarrer. Erreur %1.
en.StartFailed={#Product} is installed, but Windows could not start it. Open it from the Start menu. Error %1.
fr.RemoveData=Supprimer aussi la photothèque et les sauvegardes locales ?%n%nPar défaut, tous vos fichiers sont conservés.
en.RemoveData=Also delete your library and local backups?%n%nAll your files are kept by default.
fr.Confirm=Supprimer définitivement ce dossier et tout son contenu ?%n%n%1%n%2 Mio%n%nCette opération est irréversible.
en.Confirm=Permanently delete this folder and all its contents?%n%n%1%n%2 MiB%n%nThis cannot be undone.
fr.Kept=Le dossier des données a été conservé par précaution. Vérifiez son contenu avant toute suppression manuelle.
en.Kept=The data folder was kept for safety. Review its contents before deleting anything manually.

[Tasks]
Name: startup; Description: "{cm:Startup}"
Name: desktopicon; Description: "{cm:Desktop}"; Flags: unchecked

[InstallDelete]
#if FileExists(Bundle + "\panel\" + Program + "Panel.exe")
Type: filesandordirs; Name: "{app}\panel"; Check: ReplacingFiles
#endif
#if FileExists(Bundle + "\guide\index.html")
Type: filesandordirs; Name: "{app}\guide"; Check: ReplacingFiles
#endif

[Files]
Source: "{#Bundle}\versions\{#SourceRelease}\node\node.exe"; Flags: dontcopy solidbreak
Source: "setup.mjs"; Flags: dontcopy
; Posé avant tout le reste, retiré par « commit » : sa présence est celle d'une copie interrompue.
Source: "copie.txt"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "setup.mjs"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "{#Bundle}\{#Program}.exe"; DestDir: "{app}"; DestName: "{#Program}.new"; Flags: ignoreversion
Source: "{#Bundle}\licences\*"; DestDir: "{app}\licences"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#Bundle}\panel\*"; DestDir: "{app}\panel"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#Bundle}\guide\*"; DestDir: "{app}\guide"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#Bundle}\versions\{#SourceRelease}\*"; DestDir: "{app}\versions\{#Release}"; Flags: ignoreversion recursesubdirs createallsubdirs
#ifdef TrialBuild
  #ifdef BrokenBuild
Source: "test-failure.mjs"; DestDir: "{app}\versions\{#Release}\server\windows"; DestName: "launch.mjs"; Flags: ignoreversion
  #endif
#endif

#ifndef Capture
[Icons]
Name: "{autoprograms}\{#Product}"; Filename: "{app}\{#Program}.exe"
Name: "{autodesktop}\{#Product}"; Filename: "{app}\{#Program}.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "{#Run}"; ValueType: string; ValueName: "{#Product}"; ValueData: """{app}\{#Program}.exe"" --background"; Tasks: startup; Check: ApplyStartup; Flags: uninsdeletevalue
Root: HKCU; Subkey: "{#Run}"; ValueType: none; ValueName: "{#Product}"; Tasks: not startup; Check: ApplyStartup; Flags: deletevalue
; Coché ici, il démarre, même désactivé auparavant dans le Gestionnaire des tâches.
Root: HKCU; Subkey: "{#Approved}"; ValueType: none; ValueName: "{#Product}"; Tasks: startup; Check: ApplyStartup; Flags: deletevalue dontcreatekey
Root: HKCU; Subkey: "{#Run}"; ValueType: string; ValueName: "{#Product}"; ValueData: """{app}\{#Program}.exe"" --background"; Check: CarryStartup; Flags: uninsdeletevalue

#endif
[UninstallDelete]
Type: files; Name: "{app}\{#Program}.exe"
Type: files; Name: "{app}\install.json"
Type: files; Name: "{app}\{#Program}.new"
Type: filesandordirs; Name: "{app}\versions\{#Release}\v8"
Type: dirifempty; Name: "{app}\versions\{#Release}"
Type: dirifempty; Name: "{app}\versions"
Type: dirifempty; Name: "{app}\setup"
Type: dirifempty; Name: "{app}"

[Code]
var
  ExistingInstall, FormerInstall, FormerStartup, TasksRead: Boolean;
  Folders: TInputDirWizardPage;
  Advanced: TNewCheckBox;
  DataDir, AppDir, Node, Helper, Reply: String;

function GetDriveType(Path: String): Cardinal;
  external 'GetDriveTypeW@kernel32.dll stdcall';
function QueryDosDevice(Name: String; Buffer: String; Count: Cardinal): Cardinal;
  external 'QueryDosDeviceW@kernel32.dll stdcall';
function GetVolumeInformation(Path: String; Volume: Integer; Size: Cardinal;
  var Serial, MaxLen, Flags: Cardinal; FileSystem: String; Length: Cardinal): Boolean;
  external 'GetVolumeInformationW@kernel32.dll stdcall';
function SetEnvironment(Name, Value: String): Boolean;
  external 'SetEnvironmentVariableW@kernel32.dll stdcall';

// Une mise à jour sans interaction conserve le choix actuel du panneau,
// même si l'option cochée dans le premier assistant était différente.
function ApplyStartup: Boolean;
begin
  Result := not (WizardSilent and ExistingInstall);
end;

// Vrai si l'ancien programme est le nôtre : Windows le montre comme tel, ou notre raccourci du menu Démarrer l'ouvre. Un
// fichier du même nom ne suffit pas, il peut appartenir à l'utilisateur.
function IsFormerInstall: Boolean;
var
  Icon, Shortcut: String;
  Shell, Link: Variant;
begin
  Result := RegQueryStringValue(HKCU, '{#Uninstall}', 'DisplayIcon', Icon) and (CompareText(Icon, AppDir + '\Vitrine.exe') = 0);
  Shortcut := ExpandConstant('{autoprograms}\{#Former}.lnk');
  if Result or not FileExists(Shortcut) then Exit;
  try
    Shell := CreateOleObject('WScript.Shell');
    Link := Shell.CreateShortcut(Shortcut);
    Result := CompareText(Link.TargetPath, AppDir + '\Vitrine.exe') = 0;
  except
    Log(GetExceptionMessage);
  end;
end;

// Retire ce qui porte l'ancien nom, une fois le nouveau programme en place : une copie interrompue laisse ainsi une
// installation qui s'ouvre encore. Le raccourci du menu en dernier, puisqu'il prouve ce qui reste à retirer.
procedure ForgetFormer;
begin
  if not FormerInstall then Exit;
  DelayDeleteFile(AppDir + '\Vitrine.exe', 20);
  RegDeleteValue(HKCU, '{#Run}', '{#Former}');
  RegDeleteValue(HKCU, '{#Approved}', '{#Former}');
  DeleteFile(ExpandConstant('{autodesktop}\{#Former}.lnk'));
  DeleteFile(ExpandConstant('{autoprograms}\{#Former}.lnk'));
end;

// Sans interaction, le démarrage avec Windows reste comme l'utilisateur l'avait laissé.
function CarryStartup: Boolean;
begin
  Result := FormerStartup and not ApplyStartup;
end;

// Le Gestionnaire des tâches garde l'inscription et la désactive ailleurs : un premier octet impair.
function StartsWithWindows(Name: String): Boolean;
var
  Approval: AnsiString;
begin
  Result := RegValueExists(HKCU, '{#Run}', Name);
  if Result and RegQueryBinaryValue(HKCU, '{#Approved}', Name, Approval) and (Length(Approval) > 0) then
    Result := (Ord(Approval[1]) and 1) = 0;
end;

// Les cases montrent ce qui est, et non ce qui fut coché la première fois : l'utilisateur a pu désactiver le démarrage ou
// supprimer le raccourci depuis. Sans interaction, le raccourci suit la même règle.
procedure CurPageChanged(CurPageID: Integer);
var
  Startup, Desktop: String;
begin
  if (CurPageID <> wpSelectTasks) or TasksRead or not ExistingInstall then Exit;
  TasksRead := True;
  if ExpandConstant('{param:TASKS|?}{param:MERGETASKS|?}') <> '??' then Exit;
  Startup := '!startup';
  if StartsWithWindows('{#Product}') or StartsWithWindows('{#Former}') then Startup := 'startup';
  Desktop := '!desktopicon';
  if FileExists(ExpandConstant('{autodesktop}\{#Product}.lnk')) or FileExists(ExpandConstant('{autodesktop}\{#Former}.lnk')) then
    Desktop := 'desktopicon';
  WizardSelectTasks(Startup + ',' + Desktop);
end;

function Launcher: String;
begin
  Result := AppDir + '\{#Program}.exe';
  if FormerInstall and not FileExists(Result) then Result := AppDir + '\Vitrine.exe';
end;

// Les réglages ne s'écrivent qu'une fois changés : c'est à sa base de données qu'une photothèque se reconnaît.
function IsLibrary(Path: String): Boolean;
begin
  Result := FileExists(Path + '\db\PG_VERSION');
end;

// Une photothèque gardée après une désinstallation peut porter l'ancien nom.
function DefaultData: String;
var
  Older: String;
begin
  Result := ExpandConstant('{localappdata}\{#Product}');
  Older := ExpandConstant('{localappdata}\{#Former}');
  if IsLibrary(Older) and not IsLibrary(Result) then Result := Older;
end;

// PrepareToInstall a vérifié l'ancienne installation et attendu la fin du panneau.
function ReplacingFiles: Boolean;
begin
  Result := FileExists(AppDir + '\install.json');
end;

function DiskOK(Path: String): Boolean;
var
  Device, Drive, FS: String;
  Serial, MaxLen, Flags: Cardinal;
begin
  Result := False;
  Drive := ExtractFileDrive(Path);
  if (Length(Drive) <> 2) or (Copy(Path, 3, 1) <> '\') then Exit;
  if GetDriveType(Drive + '\') <> 3 then Exit;
  SetLength(Device, 1024);
  if QueryDosDevice(Drive, Device, 1024) = 0 then Exit;
  if Pos('\device\harddiskvolume', Lowercase(Device)) <> 1 then Exit;
  SetLength(FS, 64);
  if not GetVolumeInformation(Drive + '\', 0, 0, Serial, MaxLen, Flags, FS, 64) then Exit;
  Result := Uppercase(Copy(FS, 1, 5)) = 'NTFS' + #0;
end;

function Quote(Value: String): String;
begin
  Result := '"' + Value + '"';
end;

function Invoke(Action, Path: String; var Code: Integer): Boolean;
var
  Args: String;
begin
  SetEnvironment('NODE_OPTIONS', '');
  SetEnvironment('NODE_PATH', '');
  SetEnvironment('NODE_COMPILE_CACHE', '');
  Args := Quote(Helper) + ' ' + Action + ' ' + Quote(AppDir) + ' ' + Quote(Path)
    + ' {#Release} ' + Quote(Reply);
  Result := Exec(Node, Args, ExtractFileDir(Node), SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

// Sans programme, plus rien ne tourne : une installation abîmée doit pouvoir se réparer ou se retirer.
function Host(Command: String): Boolean;
var
  Code: Integer;
begin
  Result := not FileExists(Launcher) or Exec(Launcher, Command + ' --data ' + Quote(DataDir), AppDir,
    SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

// Jusqu'à la 4.0.1.4, une fenêtre ouverte au mauvais moment retenait le serveur, qui n'entendait plus « quit ».
procedure ClosePanel;
var
  Service, Panels, Panel: Variant;
  Index: Integer;
  Path: String;
begin
  try
    Service := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Service.ConnectServer('.', 'root\cimv2');
    Panels := Service.ExecQuery(
      'SELECT * FROM Win32_Process WHERE ExecutablePath IS NOT NULL AND Name LIKE "%Panel.exe"');
    for Index := 0 to Panels.Count - 1 do begin
      Panel := Panels.ItemIndex(Index);
      Path := Panel.ExecutablePath;
      if (CompareText(Path, AppDir + '\panel\{#Program}Panel.exe') = 0) or
        (CompareText(Path, AppDir + '\panel\VitrinePanel.exe') = 0) then
        Log('Panel closed: ' + IntToStr(Panel.Terminate()));
    end;
  except
    Log('Panel: ' + GetExceptionMessage);
  end;
end;

function ReadState(Action: String; var Size: String): Integer;
var
  State: TArrayOfString;
begin
  DeleteFile(Reply);
  Result := 11;
  if not Invoke(Action, DataDir, Result) then Exit;
  if not LoadStringsFromFile(Reply, State) or (GetArrayLength(State) < 2) then begin
    Result := 11;
    Exit;
  end;
  DataDir := State[0];
  Size := State[1];
  Result := 0;
end;

function Problem(Code: Integer): String;
begin
  case Code of
    10: Result := CustomMessage('Refused');
    13: Result := CustomMessage('DriveError');
    else Result := CustomMessage('Invalid');
  end;
end;

procedure AdvancedClick(Sender: TObject);
begin
  Folders.Edits[1].Visible := Advanced.Checked;
  Folders.Buttons[1].Visible := Advanced.Checked;
end;

procedure InitializeWizard;
var
  Size: String;
begin
  ExtractTemporaryFile('node.exe');
  ExtractTemporaryFile('setup.mjs');
  Node := ExpandConstant('{tmp}\node.exe');
  Helper := ExpandConstant('{tmp}\setup.mjs');
  Reply := ExpandConstant('{tmp}\state.txt');
  AppDir := WizardDirValue;
  ExistingInstall := FileExists(AppDir + '\install.json');
  DataDir := ExpandConstant('{param:DATA|}');
  if DataDir = '' then DataDir := DefaultData;
  Folders := CreateInputDirPage(wpLicense, CustomMessage('Folders'), CustomMessage('FolderHint'),
    CustomMessage('FolderDetails'), False, '');
  Folders.Add(CustomMessage('Data'));
  Folders.Add('');
  Folders.Values[0] := DataDir;
  Folders.Values[1] := AppDir;
  Advanced := TNewCheckBox.Create(Folders);
  Advanced.Parent := Folders.Surface;
  Advanced.Caption := CustomMessage('Advanced');
  Advanced.Left := Folders.Edits[1].Left;
  Advanced.Top := Folders.Edits[0].Top + Folders.Edits[0].Height + ScaleY(16);
  Folders.Edits[1].Top := Advanced.Top + Advanced.Height + ScaleY(6);
  Folders.Buttons[1].Top := Folders.Edits[1].Top - ScaleY(1);
  Advanced.Width := Folders.SurfaceWidth;
  Advanced.OnClick := @AdvancedClick;
  AdvancedClick(Advanced);
  if FileExists(AppDir + '\install.json') and (ReadState('inspect', Size) = 0) then begin
    Folders.Values[0] := DataDir;
    Folders.Edits[0].Enabled := False;
    Folders.Buttons[0].Enabled := False;
    Advanced.Visible := False;
  end;
end;

function Validate: String;
var
  Free, Total, Required: Int64;
begin
  Result := CustomMessage('DriveError');
  DataDir := RemoveBackslashUnlessRoot(Trim(Folders.Values[0]));
  AppDir := RemoveBackslashUnlessRoot(Trim(Folders.Values[1]));
  if not DiskOK(DataDir) or not DiskOK(AppDir) then Exit;
  WizardForm.DirEdit.Text := AppDir;
  Result := CustomMessage('SpaceError');
  Required := Int64(3) * 1024 * 1024 * 1024;
  if CompareText(ExtractFileDrive(DataDir), ExtractFileDrive(AppDir)) = 0 then
    Required := Required + Int64(2) * 1024 * 1024 * 1024;
  if not GetSpaceOnDisk64(ExtractFileDrive(DataDir) + '\', Free, Total) or (Free < Required) then Exit;
  if not GetSpaceOnDisk64(ExtractFileDrive(AppDir) + '\', Free, Total) or (Free < Int64(2) * 1024 * 1024 * 1024) then Exit;
  Result := '';
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Error: String;
begin
  Result := True;
  if CurPageID = Folders.ID then begin
    Error := Validate;
    Result := Error = '';
    if not Result then SuppressibleMsgBox(Error, mbError, MB_OK, IDOK);
  end;
end;

function ReadyToInstall: String;
var
  Code: Integer;
  Size: String;
begin
  Result := Validate;
#ifdef TrialBuild
  if (GetEnv('VITRINE_TRIAL_APP') <> '') and
    (CompareText(AppDir, GetEnv('VITRINE_TRIAL_APP')) <> 0) then begin
    Result := 'Unexpected trial folder';
    Exit;
  end;
  Log('Trial language=' + ActiveLanguage + ' tasks=' + WizardSelectedTasks(False));
#endif
  if Result <> '' then Exit;
  Code := ReadState('check', Size);
  if Code <> 0 then begin Result := Problem(Code); Exit; end;
  if not DiskOK(DataDir) then begin Result := CustomMessage('DriveError'); Exit; end;
  // Lu avant toute copie : l'assistant inscrit ensuite le nouveau programme à la place de l'ancien.
  FormerInstall := FileExists(AppDir + '\install.json') and IsFormerInstall;
  FormerStartup := FormerInstall and StartsWithWindows('{#Former}');
  if not FileExists(AppDir + '\install.json') then Exit;
  ClosePanel;
  if not Host('quit') then Result := CustomMessage('Busy');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := ReadyToInstall;
  if WizardSilent and (Result <> '') then
    SuppressibleMsgBox(Result, mbError, MB_OK, IDOK);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if CurStep <> ssPostInstall then Exit;
  // Inno processes ordinary [Run] entries before ssPostInstall. Only commit
  // can publish {#Program}.new as {#Program}.exe and write the pending version.
  if not Invoke('commit', DataDir, Code) then RaiseException(Problem(Code));
#ifndef Capture
  Log('Commit completed');
  ForgetFormer;
#ifdef TrialBuild
  if not Exec(AppDir + '\{#Program}.exe', 'serve --data ' + Quote(DataDir), AppDir,
    SW_HIDE, ewNoWait, Code) then
#else
  if not Exec(AppDir + '\{#Program}.exe', '', AppDir, SW_SHOWNORMAL, ewNoWait, Code) then
#endif
    RaiseException(FmtMessage(CustomMessage('StartFailed'), [IntToStr(Code)]));
  Log('Launcher started');
#endif
end;

function FindRuntime: String;
var
  Search: TFindRec;
  Path: String;
begin
  Path := AppDir + '\versions\';
  Result := Path + '{#Release}\node\node.exe';
  if FileExists(Result) then Exit;
  if FindFirst(Path + '*', Search) then begin
    try
      repeat
        if (Search.Name <> '.') and (Search.Name <> '..') and ((Search.Attributes and $400) = 0) then begin
          Result := Path + Search.Name + '\node\node.exe';
          if FileExists(Result) then Exit;
        end;
      until not FindNext(Search);
    finally
      FindClose(Search);
    end;
  end;
  Result := '';
end;

function InitializeUninstall: Boolean;
var
  Size: String;
  Code: Integer;
begin
  Result := False;
  AppDir := ExpandConstant('{app}');
  Node := FindRuntime;
  Helper := AppDir + '\setup\setup.mjs';
  Reply := ExpandConstant('{tmp}\state.txt');
  if (Node = '') or (ReadState('locate', Size) <> 0) then begin
    SuppressibleMsgBox(CustomMessage('Invalid'), mbError, MB_OK, IDOK);
    Exit;
  end;
  if not Host('quit') or not Host('cleanup') then begin
    SuppressibleMsgBox(CustomMessage('Busy'), mbError, MB_OK, IDOK);
    Exit;
  end;
  Result := True;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Size: String;
  Code: Integer;
begin
  if Step <> usUninstall then Exit;
  RegDeleteValue(HKCU, '{#Approved}', '{#Product}');
  if UninstallSilent then Exit;
  if MsgBox(CustomMessage('RemoveData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then Exit;
  if ReadState('size', Size) <> 0 then begin
    MsgBox(CustomMessage('Kept'), mbInformation, MB_OK);
    Exit;
  end;
  Size := IntToStr((StrToInt64Def(Size, 0) + 1048575) div 1048576);
  if MsgBox(FmtMessage(CustomMessage('Confirm'), [DataDir, Size]), mbConfirmation,
    MB_YESNO or MB_DEFBUTTON2) <> IDYES then Exit;
  if not Invoke('remove', DataDir, Code) then MsgBox(CustomMessage('Kept'), mbInformation, MB_OK);
end;
