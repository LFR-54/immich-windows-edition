#ifndef Release
  ; The version number is written in one place only.
  #define ReleaseFile FileOpen(SourcePath + "release.txt")
  #define Release Trim(FileRead(ReleaseFile))
  #expr FileClose(ReleaseFile)
#endif
#ifndef Style
  #define Style "dynamic"
#endif
; Up to 4.0.1.6, the program had another name, and Windows still knows it by this key.
#ifdef TrialBuild
  #define Product "Immich Windows Edition Essai"
  #define FormerKey "Vitrine.Essai.15477944"
#else
  #define Product "Immich Windows Edition"
  #define FormerKey "Vitrine.500575bb-6c8c-4368-a1df-2ab9e5593d47"
#endif
#define Program "ImmichWindowsEdition"
#define CurrentVersion "Software\Microsoft\Windows\CurrentVersion"
#define Run CurrentVersion + "\Run"
#define Approved CurrentVersion + "\Explorer\StartupApproved\Run"
#define Former CurrentVersion + "\Uninstall\" + FormerKey + "_is1"

#ifndef SourceRelease
  #define SourceRelease Release
#endif
; Image shown in light and in dark. With only one style, Inno reads the first.
#if Style == "dark"
  #define Back "images\dark.png"
  #define BackColor "#202020"
#else
  #define Back "images\light.png"
  #define BackColor "#ffffff"
#endif
[Setup]
#ifdef Capture
  #ifndef TrialBuild
    #error Capture requires TrialBuild
  #endif
Uninstallable=no
UsePreviousAppDir=no
#endif
AppId={#Product}
AppName={#Product}
AppVersion={#Release}
AppVerName={#Product} {#Release}
DefaultDirName={autopf}\{#Product}
DefaultGroupName={#Product}
; Everything is chosen on one page, made in the code.
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
; Inno 7.1.1 passes this restriction to the unelevated app it starts.
; PostgreSQL needs the account's private junctions for non-ASCII names.
; setup.mjs rejects junctions in the paths being installed or removed.
RedirectionGuard=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
WizardStyle=modern {#Style} windows11 hidebevels
; 720 x 450 at a scale of 100 %, as the images are drawn.
WizardSizePercent=145,125
WizardKeepAspectRatio=no
SetupIconFile=..\host\assets\app.ico
WizardBackColor={#BackColor}
WizardBackColorDynamicDark=#202020
WizardBackImageFile={#Back}
WizardBackImageFileDynamicDark=images\dark.png
WizardImageFile=
WizardSmallImageFile=
UninstallDisplayIcon={app}\{#Program}.exe
CloseApplications=no
RestartApplications=no
OutputDir={#Output}
OutputBaseFilename={#StringChange(Product, " ", "-")}-{#Release}-x64
#ifdef Draft
Compression=none
#else
Compression=lzma2/fast
#endif
SolidCompression=yes
LZMANumBlockThreads=1
LZMAUseSeparateProcess=no
UsePreviousLanguage=yes
SetupLogging=no
; No file association: this is how File Explorer reads the icons again, otherwise it keeps the old ones.
ChangesAssociations=yes
UninstallFilesDir={app}\setup
; Asked by our own window.
ShowLanguageDialog=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Messages]
SetupWindowTitle=%1
fr.ButtonBrowse=Parcourir…
en.ButtonBrowse=Browse…
fr.WizardPreparing=Installation
en.WizardPreparing=Installing
fr.PreparingDesc=Version {#Release}
en.PreparingDesc=Version {#Release}
fr.WizardInstalling=Installation
en.WizardInstalling=Installing
fr.InstallingLabel=Version {#Release}
en.InstallingLabel=Version {#Release}
fr.StatusExtractFiles=Copie des fichiers…
en.StatusExtractFiles=Copying files…

[CustomMessages]
fr.Choose=Choisissez votre langue
en.Choose=Choose your language
fr.New=Installation
en.New=Setup
fr.NewDetails=Comptez 2 Go pour le programme et 3 Go pour les données.
en.NewDetails=Allow 2 GB for the application and 3 GB for the data.
fr.Update=Mise à jour
en.Update=Update
fr.UpdateDetails=De la version %1 à la version %2.
en.UpdateDetails=From version %1 to version %2.
fr.Repair=Réparation
en.Repair=Repair
fr.RepairDetails=La version %1 est déjà installée. Les fichiers du programme seront réinstallés.
en.RepairDetails=Version %1 is already installed. The application files will be reinstalled.
fr.Data=Dossier des données
en.Data=Data folder
fr.DataHint=Photos envoyées, aperçus, base de données et sauvegardes.
en.DataHint=Uploaded photos, previews, database and backups.
fr.Program=Dossier du programme
en.Program=Application folder
fr.Renamed=Les dossiers « Vitrine » prennent le nom du programme.
en.Renamed=The “Vitrine” folders take the name of the application.
fr.Startup=Démarrer avec Windows
en.Startup=Start with Windows
fr.Desktop=Créer un raccourci sur le bureau
en.Desktop=Create a desktop shortcut
fr.License=Licence AGPL-3.0
en.License=AGPL-3.0 license
fr.InstallIt=&Installer
en.InstallIt=&Install
fr.UpdateIt=&Mettre à jour
en.UpdateIt=&Update
fr.RepairIt=&Réparer
en.RepairIt=&Repair
fr.Ready=Installation terminée
en.Ready=Setup complete
fr.ReadyDetails=Immich Windows Edition s’ouvre. Son icône reste près de l’horloge.
en.ReadyDetails=Immich Windows Edition is opening. Its icon stays near the clock.
fr.Updated=Mise à jour installée
en.Updated=Update installed
fr.UpdatedDetails=La version {#Release} démarre. Si elle échoue, la version précédente revient avec vos données.
en.UpdatedDetails=Version {#Release} is starting. If it fails, the previous version comes back with your data.
fr.Repaired=Réparation terminée
en.Repaired=Repair complete
fr.RepairedDetails=Immich Windows Edition redémarre.
en.RepairedDetails=Immich Windows Edition is restarting.
fr.DriveError=Choisissez deux dossiers séparés, chacun sur un disque local fixe NTFS. Les lecteurs réseau, les volumes virtuels et les jonctions ne conviennent pas.
en.DriveError=Choose two separate folders, each on a fixed local NTFS disk. Network drives, virtual volumes and junctions are unsupported.
fr.SpaceError=Espace insuffisant. Prévoyez 2 Go pour le programme et 3 Go pour les données.
en.SpaceError=Insufficient space. Allow 2 GB for the application and 3 GB for the data.
fr.Refused=Une version plus récente est déjà installée. Gardez cette version pour protéger votre photothèque.
en.Refused=A newer version is installed. Keep it to protect your library.
fr.Busy={#Product} est encore en cours d’exécution. Quittez le programme, puis réessayez.
en.Busy={#Product} is still running. Quit it and try again.
fr.Held=Impossible de renommer un dossier « Vitrine » : il est ouvert ailleurs. Fermez l’Explorateur de fichiers et les fichiers ouverts dans ce dossier, puis réessayez.%n%n%1%n%2
en.Held=Cannot rename a “Vitrine” folder: it is open elsewhere. Close File Explorer and any file opened from this folder, then try again.%n%n%1%n%2
fr.Invalid=Impossible de vérifier l’installation. Vérifiez le dossier du programme et le fichier install.json.
en.Invalid=Could not validate this installation. Check the application folder and install.json.
fr.StartFailed={#Product} est installé, mais Windows n’a pas pu le démarrer. Ouvrez-le depuis le menu Démarrer. Erreur %1.
en.StartFailed={#Product} is installed, but Windows could not start it. Open it from the Start menu. Error %1.
fr.RemoveData=Supprimer aussi le dossier des données de ce PC ?%n%nIl contient les photos envoyées, y compris celles qui attendent de partir ailleurs, la base de données et les sauvegardes. Les fichiers rangés dans un autre dossier restent en place.%n%nPar défaut, tout est conservé.
en.RemoveData=Also delete the data folder of this computer?%n%nIt holds the uploaded photos, including those still waiting to be sent elsewhere, the database and the backups. Files stored in another folder stay in place.%n%nEverything is kept by default.
fr.Confirm=Supprimer définitivement ce dossier et tout son contenu ?%n%n%1%n%2 Mio%n%nCette opération est irréversible.
en.Confirm=Permanently delete this folder and all its contents?%n%n%1%n%2 MiB%n%nThis cannot be undone.
fr.Kept=Le dossier des données a été conservé par précaution. Vérifiez son contenu avant toute suppression manuelle.
en.Kept=The data folder was kept for safety. Review its contents before deleting anything manually.
fr.Partial=Suppression incomplète. Vérifiez ce qui reste dans ce dossier :%n%n%1
en.Partial=Deletion incomplete. Check what is left in this folder:%n%n%1

[InstallDelete]
Type: filesandordirs; Name: "{app}\licences"; Check: ReplacingFiles
#if FileExists(Bundle + "\panel\" + Program + "Panel.exe")
Type: filesandordirs; Name: "{app}\panel"; Check: ReplacingFiles
#endif
#if FileExists(Bundle + "\guide\index.html")
Type: filesandordirs; Name: "{app}\guide"; Check: ReplacingFiles
#endif

[Files]
Source: "{#Bundle}\versions\{#SourceRelease}\node\node.exe"; Flags: dontcopy solidbreak
Source: "setup.mjs"; Flags: dontcopy
Source: "images\logo.png"; Flags: dontcopy
Source: "{#Bundle}\licences\AGPL-3.0.txt"; Flags: dontcopy
; Placed before everything else, removed by "commit": its presence is that of an interrupted copy.
Source: "copying.txt"; DestDir: "{app}\setup"; Flags: ignoreversion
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
Name: "{autodesktop}\{#Product}"; Filename: "{app}\{#Program}.exe"; Check: OnDesktop

[Registry]
Root: HKCU; Subkey: "{#Run}"; ValueType: string; ValueName: "{#Product}"; ValueData: """{app}\{#Program}.exe"" --background"; Check: AtStartup; Flags: uninsdeletevalue
Root: HKCU; Subkey: "{#Run}"; ValueType: none; ValueName: "{#Product}"; Check: not AtStartup; Flags: deletevalue
; Checked, it starts, even if it was turned off before in Task Manager.
Root: HKCU; Subkey: "{#Approved}"; ValueType: none; ValueName: "{#Product}"; Flags: deletevalue dontcreatekey

#endif
[UninstallDelete]
Type: files; Name: "{app}\{#Program}.exe"
Type: files; Name: "{app}\install.json"
Type: files; Name: "{app}\{#Program}.new"
; The version from before came with another installer.
Type: filesandordirs; Name: "{app}\versions"
Type: dirifempty; Name: "{app}\setup"
Type: dirifempty; Name: "{app}"

[Code]
var
  Existing: Boolean;
  Options: TWizardPage;
  DataEdit, AppEdit: TNewPathEdit;
  Startup, Desktop: TNewCheckBox;
  License: TNewLinkLabel;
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
function CreateProcess(Name, Line: String; Process, Thread, Inherit, Flags, Variables: Cardinal; Folder: String;
  Startup, Info: String): Boolean;
  external 'CreateProcessW@kernel32.dll stdcall setuponly';

// What the wizard proposes is what is: the user may have turned off the start or deleted the shortcut since. Without
// interaction, nothing changes.
function AtStartup: Boolean;
begin
  Result := Startup.Checked;
end;

function OnDesktop: Boolean;
begin
  Result := Desktop.Checked;
end;

// Task Manager keeps the registration and turns it off elsewhere: an odd first byte.
function StartsWithWindows: Boolean;
var
  Approval: AnsiString;
begin
  Result := RegValueExists(HKCU, '{#Run}', '{#Product}');
  if Result and RegQueryBinaryValue(HKCU, '{#Approved}', '{#Product}', Approval) and (Length(Approval) > 0) then
    Result := (Ord(Approval[1]) and 1) = 0;
end;

// State of a box: what /TASKS= asks, otherwise what is already there, otherwise the usual choice.
function Initially(Name: String; Present, Usual: Boolean): Boolean;
var
  Asked: String;
begin
  Asked := ExpandConstant('{param:TASKS|?}');
  if Asked <> '?' then Result := Pos(',' + Name + ',', ',' + Lowercase(Asked) + ',') > 0
  else if Existing then Result := Present
  else Result := Usual;
end;

function Launcher: String;
begin
  Result := AppDir + '\{#Program}.exe';
end;

// The settings are only written once changed: a library is recognized by its database.
function IsLibrary(Path: String): Boolean;
begin
  Result := FileExists(Path + '\db\PG_VERSION');
end;

// A library kept after an uninstall can have the old name.
function DefaultData: String;
var
  Older: String;
begin
  Result := ExpandConstant('{localappdata}\{#Product}');
  Older := ExpandConstant('{localappdata}\Vitrine');
  if IsLibrary(Older) and not IsLibrary(Result) then Result := Older;
end;

// Installation made under the old key. Its folder may already have its new name, after a wizard that was cut.
function FormerFolder(var Folder: String): Boolean;
var
  Renamed: String;
begin
  Result := RegQueryStringValue(HKCU, '{#Former}', 'Inno Setup: App Path', Folder);
  if not Result then Exit;
  Renamed := ExtractFileDir(Folder) + '\Immich Windows Edition';
  if not FileExists(Folder + '\install.json') and FileExists(Renamed + '\install.json') then Folder := Renamed;
  Result := FileExists(Folder + '\install.json');
end;

// Removes the old registration from the list of installed programs, once the new one is in place.
procedure ForgetFormer;
var
  Folder: String;
begin
  if not RegQueryStringValue(HKCU, '{#Former}', 'Inno Setup: App Path', Folder) then Exit;
  if FileExists(Folder + '\install.json') and (CompareText(Folder, AppDir) <> 0) then Exit;
  RegDeleteKeyIncludingSubkeys(HKCU, '{#Former}');
end;

// PrepareToInstall has checked the old installation and waited for the end of the panel.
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
  Args, Spoken: String;
begin
  SetEnvironment('NODE_OPTIONS', '');
  SetEnvironment('NODE_PATH', '');
  SetEnvironment('NODE_COMPILE_CACHE', '');
  Args := Quote(Helper) + ' ' + Action + ' ' + Quote(AppDir) + ' ' + Quote(Path)
    + ' {#Release} ' + Quote(Reply);
  // The application speaks the language chosen in the first window. Without interaction, it keeps its own.
  if (Action = 'commit') and not WizardSilent then Spoken := ActiveLanguage;
  if Spoken <> '' then Args := Args + ' ' + Spoken;
  Result := Exec(Node, Args, ExtractFileDir(Node), SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

// Without a program, nothing runs any more: it must be possible to repair or remove a damaged installation.
function Host(Command: String): Boolean;
var
  Code: Integer;
begin
  Result := not FileExists(Launcher) or Exec(Launcher, Command + ' --data ' + Quote(DataDir), AppDir,
    SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

// The trial has no window.
function StartProgram(var Code: Integer): Boolean;
begin
#ifdef TrialBuild
  Result := Exec(Launcher, 'serve', AppDir, SW_HIDE, ewNoWait, Code);
#else
  Result := Exec(Launcher, '', AppDir, SW_SHOWNORMAL, ewNoWait, Code);
#endif
end;

// The window of this installation: its files are about to be replaced, and its folder perhaps renamed.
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
      if CompareText(Path, AppDir + '\panel\{#Program}Panel.exe') = 0 then
        Log('Panel closed: ' + IntToStr(Panel.Terminate()));
    end;
  except
    Log('Panel: ' + GetExceptionMessage);
  end;
end;

// Answers of setup.mjs: the data folder, a size, then what depends on the action.
function Ask(Action: String; var Answers: TArrayOfString): Integer;
begin
  DeleteFile(Reply);
  Result := 11;
  if not Invoke(Action, DataDir, Result) then Exit;
  if not LoadStringsFromFile(Reply, Answers) or (GetArrayLength(Answers) < 2) then begin
    Result := 11;
    Exit;
  end;
  DataDir := Answers[0];
  Result := 0;
end;

function Problem(Code: Integer): String;
begin
  case Code of
    10: Result := CustomMessage('Refused');
    13: Result := CustomMessage('DriveError');
    14: Result := FmtMessage(CustomMessage('Held'), [AppDir, DataDir]);
    else Result := CustomMessage('Invalid');
  end;
end;

// Language

const
  Display = 'Segoe UI Variable Display Semib';

function LanguageButton(Form: TSetupForm; Caption, Name: String; Index: Integer): TNewButton;
begin
  Result := TNewButton.Create(Form);
  Result.Parent := Form;
  Result.Width := (Form.ClientWidth - ScaleX(24 + 12 + 24)) div 2;
  Result.Height := ScaleY(40);
  Result.Left := ScaleX(24) + Index * (Result.Width + ScaleX(12));
  Result.Top := Form.ClientHeight - ScaleY(24) - Result.Height;
  Result.Caption := Caption;
  Result.ModalResult := 100 + Index;
  Result.Cursor := crHand;
  Result.Default := ActiveLanguage = Name;
  if Result.Default then Form.ActiveControl := Result;
end;

procedure Heading(Form: TSetupForm; Language: String; Top: Integer);
var
  Text: TNewStaticText;
begin
  Text := TNewStaticText.Create(Form);
  Text.Parent := Form;
  Text.AutoSize := False;
  Text.Alignment := taCenter;
  Text.Caption := Language;
  Text.Font.Name := Display;
  Text.Font.Size := 13;
  Text.SetBounds(0, Top, Form.ClientWidth, ScaleY(24));
end;

// Language picked in the first window, or nothing if it was closed.
function PickLanguage: String;
var
  Form: TSetupForm;
  Logo: TBitmapImage;
begin
  Form := CreateCustomForm(400, 264, True, True);
  try
    Form.Caption := '{#Product}';
    ExtractTemporaryFile('logo.png');
    Logo := TBitmapImage.Create(Form);
    Logo.Parent := Form;
    Logo.Stretch := True;
    Logo.BackColor := clNone;
    Logo.PngImage.LoadFromFile(ExpandConstant('{tmp}\logo.png'));
    Logo.SetBounds((Form.ClientWidth - ScaleX(72)) div 2, ScaleY(28), ScaleX(72), ScaleX(72));
    Heading(Form, ExpandConstant('{cm:Choose}'), ScaleY(120));
    LanguageButton(Form, 'Français', 'fr', 0);
    LanguageButton(Form, 'English', 'en', 1);
    case Form.ShowModal of
      100: Result := 'fr';
      101: Result := 'en';
    end;
  finally
    Form.Free;
  end;
end;

// Opens this wizard again. Exec refuses to, so as not to open it endlessly: here, /LANG ends it.
procedure OpenAgain(Language: String);
var
  Wizard, Line, Arg, Startup, Info: String;
  Index: Integer;
begin
  Wizard := ExpandConstant('{srcexe}');
  Line := Quote(Wizard) + ' /LANG=' + Language;
  for Index := 1 to ParamCount do begin
    Arg := ParamStr(Index);
    if Pos('/SL5=', Uppercase(Arg)) <> 1 then Line := Line + ' ' + Quote(Arg);
  end;
  // STARTUPINFO of a 32-bit process: its size, 68 bytes, then zeros.
  Startup := Chr(68) + StringOfChar(#0, 33);
  Info := StringOfChar(#0, 8);
  if not CreateProcess(Wizard, Line, 0, 0, 0, 0, 0, ExtractFileDir(Wizard), Startup, Info) then
    MsgBox(SysErrorMessage(DLLGetLastError), mbError, MB_OK);
end;

// Inno reads its texts before this code: another language means opening the wizard again.
function InitializeSetup: Boolean;
var
  Language: String;
begin
  Result := True;
  if WizardSilent or (ExpandConstant('{param:LANG|}') <> '') then Exit;
  Language := PickLanguage;
  Result := Language = ActiveLanguage;
  if not Result and (Language <> '') then OpenAgain(Language);
end;

// Pages

// Measures of the images, drawn for a window of 720 x 450.
function X(Value: Integer): Integer;
begin
  Result := WizardForm.ClientWidth * Value div 720;
end;

function Y(Value: Integer): Integer;
begin
  Result := WizardForm.ClientHeight * Value div 450;
end;

function Label_(Parent: TWinControl; Caption: String; Left, Top, Width: Integer): TNewStaticText;
begin
  Result := TNewStaticText.Create(Parent);
  Result.Parent := Parent;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.Caption := Caption;
  Result.SetBounds(Left, Top, Width, ScaleY(18));
  Result.AdjustHeight;
end;

// The card of the image stays on the left of every page, with the name and the version.
procedure Arrange;
var
  Side, Wide: Integer;
  Name: TNewStaticText;
begin
  Side := X(252);
  Wide := WizardForm.ClientWidth - Side;
  Name := Label_(WizardForm, 'Immich'#13#10'Windows Edition', X(36), Y(112), X(180));
  Name.Font.Name := Display;
  Name.Font.Size := 14;
  Name.AdjustHeight;
  Label_(WizardForm, 'Version {#Release}', X(36), Name.Top + Name.Height + ScaleY(6), X(180));

  // The buttons end with the text above them, and with the card beside them.
  WizardForm.CancelButton.Left := WizardForm.ClientWidth - X(28) - WizardForm.CancelButton.Width;
  WizardForm.CancelButton.Top := Y(438) - WizardForm.CancelButton.Height;
  WizardForm.NextButton.Left := WizardForm.CancelButton.Left - ScaleX(8) - WizardForm.NextButton.Width;
  WizardForm.NextButton.Top := WizardForm.CancelButton.Top;
  WizardForm.BackButton.Left := WizardForm.NextButton.Left - ScaleX(8) - WizardForm.BackButton.Width;
  WizardForm.BackButton.Top := WizardForm.CancelButton.Top;

  WizardForm.OuterNotebook.SetBounds(Side, 0, Wide, WizardForm.NextButton.Top - ScaleY(16));
  WizardForm.MainPanel.SetBounds(0, 0, Wide, ScaleY(96));
  WizardForm.PageNameLabel.AutoSize := False;
  WizardForm.PageNameLabel.Font.Name := Display;
  WizardForm.PageNameLabel.Font.Size := 18;
  WizardForm.PageNameLabel.SetBounds(0, Y(32), Wide - X(28), ScaleY(34));
  WizardForm.PageDescriptionLabel.SetBounds(0, Y(32) + ScaleY(38), Wide - X(28), ScaleY(20));
  WizardForm.InnerNotebook.SetBounds(0, ScaleY(112), Wide - X(28), WizardForm.OuterNotebook.Height - ScaleY(112));

  WizardForm.StatusLabel.SetBounds(0, 0, WizardForm.InnerNotebook.Width, ScaleY(18));
  WizardForm.ProgressGauge.SetBounds(0, ScaleY(28), WizardForm.InnerNotebook.Width, ScaleY(8));
  // Thousands of names going by help nobody.
  WizardForm.FilenameLabel.Visible := False;

  WizardForm.PreparingErrorBitmapImage.Visible := False;
  WizardForm.PreparingLabel.SetBounds(0, 0, WizardForm.InnerNotebook.Width, ScaleY(120));

  WizardForm.FinishedHeadingLabel.Font.Name := Display;
  WizardForm.FinishedHeadingLabel.Font.Size := 18;
  WizardForm.FinishedHeadingLabel.Font.Style := [];
  WizardForm.FinishedHeadingLabel.SetBounds(0, Y(32), Wide - X(28), ScaleY(34));
  WizardForm.FinishedLabel.SetBounds(0, Y(32) + ScaleY(38), Wide - X(28), ScaleY(60));
end;

procedure Browse(Sender: TObject);
var
  Edit: TNewPathEdit;
  Folder: String;
begin
  Edit := DataEdit;
  if TNewButton(Sender).Tag = 1 then Edit := AppEdit;
  Folder := Edit.Text;
  if BrowseForFolder('', Folder, True) then Edit.Text := Folder;
end;

// One folder: its name, its path and a button, or its path alone once installed.
function FolderRow(Caption, Value: String; Index, Top: Integer): TNewPathEdit;
var
  Button: TNewButton;
  Title: TNewStaticText;
begin
  Title := Label_(Options.Surface, Caption, 0, Top, Options.SurfaceWidth);
  Result := TNewPathEdit.Create(Options);
  Result.Parent := Options.Surface;
  Result.Text := Value;
  Result.SetBounds(0, Title.Top + Title.Height + ScaleY(4), Options.SurfaceWidth, ScaleY(24));
  Result.Enabled := not Existing;
  Title.FocusControl := Result;
  if Existing then Exit;
  Button := TNewButton.Create(Options);
  Button.Parent := Options.Surface;
  Button.Caption := SetupMessage(msgButtonBrowse);
  Button.Tag := Index;
  Button.Cursor := crHand;
  Button.OnClick := @Browse;
  Button.Width := WizardForm.NextButton.Width;
  Button.Height := Result.Height + 2;
  Button.Left := Options.SurfaceWidth - Button.Width;
  Button.Top := Result.Top - 1;
  Result.Width := Button.Left - ScaleX(8);
end;

function Box(Caption: String; Top: Integer; Checked: Boolean): TNewCheckBox;
begin
  Result := TNewCheckBox.Create(Options);
  Result.Parent := Options.Surface;
  Result.Caption := Caption;
  Result.SetBounds(0, Top, Options.SurfaceWidth, ScaleY(22));
  Result.Checked := Checked;
  Result.Cursor := crHand;
end;

procedure ReadLicense(Sender: TObject; const Link: String; LinkType: TSysLinkType);
var
  Code: Integer;
begin
  ExtractTemporaryFile('AGPL-3.0.txt');
  ShellExec('open', ExpandConstant('{tmp}\AGPL-3.0.txt'), '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure InitializeWizard;
var
  Title, Details, AppShown, DataShown: String;
  Answers: TArrayOfString;
  Row: TNewStaticText;
begin
  ExtractTemporaryFile('node.exe');
  ExtractTemporaryFile('setup.mjs');
  Node := ExpandConstant('{tmp}\node.exe');
  Helper := ExpandConstant('{tmp}\setup.mjs');
  Reply := ExpandConstant('{tmp}\state.txt');
  AppDir := WizardDirValue;
  Existing := FileExists(AppDir + '\install.json');
  if not Existing and (ExpandConstant('{param:DIR|}') = '') then begin
    Existing := FormerFolder(AppDir);
    if not Existing then AppDir := WizardDirValue;
  end;
  DataDir := ExpandConstant('{param:DATA|}');
  if DataDir = '' then DataDir := DefaultData;

  Title := CustomMessage('New');
  Details := CustomMessage('NewDetails');
  AppShown := AppDir;
  DataShown := DataDir;
  if Existing then begin
    Title := CustomMessage('Update');
    Details := '';
    if Ask('inspect', Answers) = 0 then begin
      AppShown := Answers[2];
      DataShown := Answers[3];
      Details := FmtMessage(CustomMessage('UpdateDetails'), [Answers[4], '{#Release}']);
      if Answers[4] = '{#Release}' then begin
        Title := CustomMessage('Repair');
        Details := FmtMessage(CustomMessage('RepairDetails'), ['{#Release}']);
      end;
    end;
  end;

  Arrange;
  Options := CreateCustomPage(wpWelcome, Title, Details);
  DataEdit := FolderRow(CustomMessage('Data'), DataShown, 0, 0);
  Row := Label_(Options.Surface, CustomMessage('DataHint'), 0, DataEdit.Top + DataEdit.Height + ScaleY(4), Options.SurfaceWidth);
  AppEdit := FolderRow(CustomMessage('Program'), AppShown, 1, Row.Top + Row.Height + ScaleY(16));
  if (AppShown <> AppDir) or (DataShown <> DataDir) then
    Label_(Options.Surface, CustomMessage('Renamed'), 0, AppEdit.Top + AppEdit.Height + ScaleY(4), Options.SurfaceWidth);
  Startup := Box(CustomMessage('Startup'), AppEdit.Top + AppEdit.Height + ScaleY(30),
    Initially('startup', StartsWithWindows, True));
  Desktop := Box(CustomMessage('Desktop'), Startup.Top + Startup.Height + ScaleY(4),
    Initially('desktopicon', FileExists(ExpandConstant('{autodesktop}\{#Product}.lnk')), False));

  License := TNewLinkLabel.Create(WizardForm);
  License.Parent := WizardForm;
  License.Caption := '<a>' + CustomMessage('License') + '</a>';
  License.Cursor := crHand;
  License.OnLinkClick := @ReadLicense;
  License.Left := X(252);
  License.Top := WizardForm.NextButton.Top + (WizardForm.NextButton.Height - License.Height) div 2;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  License.Visible := CurPageID = Options.ID;
  if CurPageID = Options.ID then begin
    if Options.Caption = CustomMessage('Update') then WizardForm.NextButton.Caption := CustomMessage('UpdateIt')
    else if Options.Caption = CustomMessage('Repair') then WizardForm.NextButton.Caption := CustomMessage('RepairIt')
    else WizardForm.NextButton.Caption := CustomMessage('InstallIt');
  end else if CurPageID = wpFinished then begin
    WizardForm.NextButton.Left := WizardForm.CancelButton.Left + WizardForm.CancelButton.Width - WizardForm.NextButton.Width;
    if Options.Caption = CustomMessage('Repair') then begin
      WizardForm.FinishedHeadingLabel.Caption := CustomMessage('Repaired');
      WizardForm.FinishedLabel.Caption := CustomMessage('RepairedDetails');
    end else if Existing then begin
      WizardForm.FinishedHeadingLabel.Caption := CustomMessage('Updated');
      WizardForm.FinishedLabel.Caption := CustomMessage('UpdatedDetails');
    end else begin
      WizardForm.FinishedHeadingLabel.Caption := CustomMessage('Ready');
      WizardForm.FinishedLabel.Caption := CustomMessage('ReadyDetails');
    end;
  end;
end;

// An installation stays where it is, even if its folders are about to be renamed.
function Validate: String;
var
  Free, Total, Required: Int64;
begin
  Result := CustomMessage('DriveError');
  if not Existing then begin
    DataDir := RemoveBackslashUnlessRoot(Trim(DataEdit.Text));
    AppDir := RemoveBackslashUnlessRoot(Trim(AppEdit.Text));
  end;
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
  if CurPageID = Options.ID then begin
    Error := Validate;
    Result := Error = '';
    if not Result then SuppressibleMsgBox(Error, mbError, MB_OK, IDOK);
  end;
end;

// What it returns is shown by the wizard, in a page or in a message without interaction.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  Answers: TArrayOfString;
  Shortcut: String;
begin
#ifdef TrialBuild
  Log(Format('Trial language=%s startup=%d desktop=%d', [ActiveLanguage, Ord(Startup.Checked), Ord(Desktop.Checked)]));
#endif
  Result := Validate;
  if Result <> '' then Exit;
  Code := Ask('check', Answers);
  if Code <> 0 then begin Result := Problem(Code); Exit; end;
  if not DiskOK(DataDir) then begin Result := CustomMessage('DriveError'); Exit; end;
#ifdef TrialBuild
  if (GetEnv('IWE_TRIAL_APP') <> '') and (CompareText(Answers[2], GetEnv('IWE_TRIAL_APP')) <> 0) then begin
    Result := 'Unexpected trial folder';
    Exit;
  end;
#endif
  if Existing then begin
    ClosePanel;
    if not Host('quit') then begin Result := CustomMessage('Busy'); Exit; end;
  end;
  Code := Ask('adopt', Answers);
  if Code <> 0 then begin
    Result := Problem(Code);
    // It was running: it opens again as it was.
    StartProgram(Code);
    Exit;
  end;
  AppDir := Answers[2];
  WizardForm.DirEdit.Text := AppDir;
  // The uninstaller of the old registration, which goes with it.
  if RegKeyExists(HKCU, '{#Former}') then DelTree(AppDir + '\setup\unins*', False, True, False);
  Shortcut := ExpandConstant('{autodesktop}\{#Product}.lnk');
  if Existing and not Desktop.Checked and FileExists(Shortcut) then DeleteFile(Shortcut);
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
  if not StartProgram(Code) then RaiseException(FmtMessage(CustomMessage('StartFailed'), [IntToStr(Code)]));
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
  Answers: TArrayOfString;
begin
  Result := False;
  AppDir := ExpandConstant('{app}');
  Node := FindRuntime;
  Helper := AppDir + '\setup\setup.mjs';
  Reply := ExpandConstant('{tmp}\state.txt');
  if (Node = '') or (Ask('locate', Answers) <> 0) then begin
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
  Answers: TArrayOfString;
  Size: String;
  Code: Integer;
begin
  if Step <> usUninstall then Exit;
  RegDeleteValue(HKCU, '{#Approved}', '{#Product}');
  if UninstallSilent then Exit;
  if MsgBox(CustomMessage('RemoveData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then Exit;
  if Ask('size', Answers) <> 0 then begin
    MsgBox(CustomMessage('Kept'), mbInformation, MB_OK);
    Exit;
  end;
  Size := IntToStr((StrToInt64Def(Answers[1], 0) + 1048575) div 1048576);
  if MsgBox(FmtMessage(CustomMessage('Confirm'), [DataDir, Size]), mbConfirmation,
    MB_YESNO or MB_DEFBUTTON2) <> IDYES then Exit;
  if not Invoke('remove', DataDir, Code) then MsgBox(FmtMessage(CustomMessage('Partial'), [DataDir]), mbInformation, MB_OK);
end;
