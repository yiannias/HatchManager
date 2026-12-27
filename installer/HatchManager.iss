; HatchManager - Inno Setup Script
; Made from Layer Herder's installer (LayerHerder.iss), with the same choices when an
; earlier version is found. Build with scripts/make-installer.ps1.

; What people see. Folders, files, and the registry keep HatchManager.
#define MyAppName "Hatch Manager"
#define MyAppPublisher "CGY"
#define MyAppVersion GetEnv('HM_VERSION')
; The finished HatchManager.bundle, from scripts/make-bundle.ps1.
#define BundleDir GetEnv('HM_BUNDLE')
#define OutDir GetEnv('HM_OUT')

[Setup]
; Also the UpgradeCode in PackageContents.xml. Never change it: Windows finds the installed
; version by it.
AppId={{3E5C45F1-99B8-4A2C-811E-AA68017BE28F}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
; Program Files, as Layer Herder does: AutoCAD trusts only this folder for loading a plug-in by
; itself. It needs an administrator's yes.
DefaultDirName={commonpf64}\Autodesk\ApplicationPlugins\HatchManager.bundle
; AutoCAD finds the plug-in by this folder, so there is nothing to choose.
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousAppDir=no
OutputDir={#OutDir}
OutputBaseFilename=HatchManager_{#StringChange(MyAppVersion, "/", "-")}
SetupIconFile=assets\HatchManager.ico
WizardSmallImageFile=assets\HatchManager_header.png
WizardImageFile=assets\HatchManager_sidebar.png
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\HatchManager.ico
UninstallDisplayName={#MyAppName}
WizardStyle=modern dark
; Never offer to close AutoCAD: a drawing may be open in it. See AskToCloseAutoCAD.
CloseApplications=no
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
; The bundle as it was built and tested, whole.
Source: "{#BundleDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "assets\HatchManager.ico"; DestDir: "{app}"; Flags: ignoreversion

[Registry]
Root: HKLM; Subkey: "Software\HatchManager"; ValueType: string; ValueName: "Version"; ValueData: "{#MyAppVersion}"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\HatchManager"; ValueType: string; ValueName: "InstallPath"; ValueData: "{app}"; Flags: uninsdeletekey

[Code]
#include "HatchManagerShared.iss"

// From Layer Herder's installer: Windows often leaves the window of a program that was
// started through a permission question behind the others.
function SetForegroundWindow(hWnd: LongInt): LongInt;
  external 'SetForegroundWindow@user32.dll stdcall';
function SetWindowPos(hWnd, hWndInsertAfter, X, Y, cx, cy, uFlags: LongInt): LongInt;
  external 'SetWindowPos@user32.dll stdcall';
function GetTickCount(): LongWord;
  external 'GetTickCount@kernel32.dll stdcall';

procedure ForceWindowToFront(H: LongInt);
begin
  SetWindowPos(H, -1, 0, 0, 0, 0, $0002 or $0001);
  SetWindowPos(H, -2, 0, 0, 0, 0, $0002 or $0001);
  SetForegroundWindow(H);
end;

var
  CleanInstall: Boolean;
  AppFolder, BackupRoot: String;
  BackupReady: Boolean;

function IsHatchWindowRunning(): Boolean;
var
  Locator, Service, Found: Variant;
begin
  Result := False;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\cimv2');
    Found := Service.ExecQuery('SELECT ProcessId FROM Win32_Process WHERE Name = "hatch_manager_ui.exe"');
    Result := Found.Count > 0;
  except
    { Not known. A file in use then stops the installation by itself. }
  end;
end;

{ The window closes by itself a moment after AutoCAD does, so it is given ten seconds. }
function AskToCloseHatchWindow(): Boolean;
var
  I: Integer;
begin
  Result := True;
  while IsHatchWindowRunning() do
  begin
    for I := 1 to 20 do
    begin
      Sleep(500);
      if not IsHatchWindowRunning() then Exit;
    end;
    if SuppressibleMsgBox('Hatch Manager is still open. Please close it, then press Retry.',
        mbInformation, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
    begin
      Result := False;
      Exit;
    end;
  end;
end;

{ Shows a 4-button choice when an existing installation is detected.
  Returns mrYes (Update), mrNo (Clean Install), mrIgnore (Uninstall), mrAbort (Cancel), or
  mrCancel, which is what Windows gives when the box is closed with its X. }
function ShowUpdateChoiceDialog(const CurrentVersion: String): Integer;
var
  Form: TSetupForm;
  Lbl: TNewStaticText;
  Captions: array[0..3] of String;
  Results: array[0..3] of Integer;
  Button: TNewButton;
  I, ButtonWidth, ButtonHeight, Gap: Integer;
begin
  { CreateCustomForm is Inno's own factory: TSetupForm.Create(nil) fails at runtime. }
  Form := CreateCustomForm(ScaleX(460), ScaleY(190), True, True);
  try
    Form.Caption := '{#MyAppName} - Existing Installation Found';
    Form.Position := poScreenCenter;
    Form.BorderStyle := bsDialog;

    Lbl := TNewStaticText.Create(Form);
    Lbl.Parent := Form;
    Lbl.Left := ScaleX(16);
    Lbl.Top := ScaleY(16);
    Lbl.Width := Form.ClientWidth - ScaleX(32);
    Lbl.WordWrap := True;
    Lbl.AutoSize := True;
    if CurrentVersion = '' then
      Lbl.Caption := '{#MyAppName} {#MyAppVersion} is ready to install. Another version is installed already.'
    else
      Lbl.Caption := '{#MyAppName} {#MyAppVersion} is ready to install. You have version ' + CurrentVersion + '.';
    Lbl.Caption := Lbl.Caption + #13#10#13#10 +
      'Update replaces the program files. Clean Install empties the whole program folder first. ' +
      'Either way, your saved patterns and settings are kept.';

    ButtonWidth := ScaleX(96);
    ButtonHeight := ScaleY(23);
    Gap := ScaleX(8);
    Captions[0] := '&Update';        Results[0] := mrYes;
    Captions[1] := 'C&lean Install'; Results[1] := mrNo;
    Captions[2] := 'U&ninstall';     Results[2] := mrIgnore;
    Captions[3] := 'Cancel';         Results[3] := mrAbort;
    for I := 0 to 3 do
    begin
      Button := TNewButton.Create(Form);
      Button.Parent := Form;
      Button.Caption := Captions[I];
      Button.Width := ButtonWidth;
      Button.Height := ButtonHeight;
      Button.Left := ScaleX(16) + I * (ButtonWidth + Gap);
      Button.Top := Form.ClientHeight - ButtonHeight - ScaleY(16);
      Button.ModalResult := Results[I];
      if I = 0 then Form.ActiveControl := Button;
      Button.Cancel := I = 3;
    end;
    ForceWindowToFront(Form.Handle);
    Result := Form.ShowModal;
  finally
    Form.Free;
  end;
end;

{ Asks until AutoCAD is closed. It holds the files open, and only the person at the
  screen knows what is in it, so setup never closes it. }
function AskToCloseAutoCAD(): Boolean;
begin
  Result := True;
  while IsAutoCADRunning() do
    if SuppressibleMsgBox('AutoCAD is open. Please save your drawings and close it, then press Retry.',
        mbInformation, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
    begin
      Result := False;
      Exit;
    end;
end;

{ An installation of this setup, or a bundle folder that was copied in by hand. }
function FindExistingInstall(var Version: String): Boolean;
var
  Bundle: String;
begin
  Bundle := ExpandConstant('{commonpf64}\Autodesk\ApplicationPlugins\HatchManager.bundle');
  Version := BundleVersion(Bundle);
  Result := DirExists(Bundle);
end;

{ Runs the installed uninstaller. A copy that was put in by hand has none, so its
  folder is removed here, after a question. }
procedure RemoveExisting();
var
  Bundle, Uninstaller: String;
  ResultCode: Integer;
begin
  Bundle := ExpandConstant('{commonpf64}\Autodesk\ApplicationPlugins\HatchManager.bundle');
  Uninstaller := Bundle + '\unins000.exe';
  if FileExists(Uninstaller) then
    Exec(Uninstaller, '', '', SW_SHOWNORMAL, ewWaitUntilTerminated, ResultCode)
  else if SuppressibleMsgBox('Remove {#MyAppName}? Your saved patterns are kept.', mbConfirmation, MB_YESNO, IDNO) = IDYES then
  begin
    DelTree(Bundle, True, True, True);
    if DirExists(Bundle) then
      SuppressibleMsgBox('Some files could not be removed from' + #13#10 + Bundle, mbError, MB_OK, IDOK)
    else
      TakeOffSupportPaths();
  end;
end;

function InitializeSetup(): Boolean;
var
  Version: String;
begin
  Result := AskToCloseAutoCAD() and AskToCloseHatchWindow();
  CleanInstall := False;
  BackupReady := False;
  { Without a screen to ask on, an update is what was meant. }
  if not Result or WizardSilent() or not FindExistingInstall(Version) then Exit;
  case ShowUpdateChoiceDialog(Version) of
    mrYes: ;
    mrNo: CleanInstall := True;
    mrIgnore:
      begin
        RemoveExisting();
        Result := False;
      end;
  else
    Result := False;
  end;
end;

{ AutoCAD may have been started again while the wizard was open. The installed files are kept
  aside until the new ones are in place. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if IsAutoCADRunning() or IsHatchWindowRunning() then
  begin
    Result := 'AutoCAD or Hatch Manager is open. Close it, then run setup again. Nothing was changed.';
    Exit;
  end;
  { Whole folders are moved and deleted, so never anywhere but here, whatever /DIR= says. }
  AppFolder := ExpandConstant('{commonpf64}\Autodesk\ApplicationPlugins\HatchManager.bundle');
  if CompareText(RemoveBackslashUnlessRoot(ExpandConstant('{app}')), AppFolder) <> 0 then
  begin
    Result := '{#MyAppName} can only be installed in' + #13#10 + AppFolder + #13#10#13#10 + 'Nothing was changed.';
    Exit;
  end;
  if not DirExists(AppFolder) then Exit;
  { Beside ApplicationPlugins, not in it, so AutoCAD never loads the old copy. }
  BackupRoot := ExpandConstant('{commonpf64}\Autodesk\HatchManager.old.') + IntToStr(GetTickCount());
  BackupReady := MoveAside(AppFolder, BackupRoot, CleanInstall);
  if not BackupReady and DirExists(BackupRoot) then
    Result := 'Some installed files were moved and could not be put back. They are in' + #13#10 + BackupRoot + #13#10#13#10 +
      'Close every program that may use them, and run setup again.'
  else if not BackupReady then
    Result := 'The installed files could not be moved aside. Close every program that may use them, ' +
      'and run setup again. Nothing was changed.';
end;

procedure InitializeWizard;
var
  Page: TWizardPage;
  Lbl: TNewStaticText;
  Img: TBitmapImage;
begin
  { The picture is cramped in the top bar, so it shows on the About page instead. }
  WizardForm.WizardSmallBitmapImage.Visible := False;
  Page := CreateCustomPage(wpWelcome, 'About {#MyAppName}', 'A hatch pattern editor for AutoCAD.');

  Lbl := TNewStaticText.Create(Page);
  Lbl.Parent := Page.Surface;
  Lbl.Top := ScaleY(8);
  Lbl.Width := Page.Surface.Width;
  Lbl.WordWrap := True;
  Lbl.AutoSize := True;
  Lbl.Font.Size := 10;
  Lbl.Caption := 'Draw a pattern, and use it to hatch. In AutoCAD, type HATCHMANAGER, or use the Toolkit menu, or the Toolkit panel on the Add-ins tab.' + #13#10#13#10 +
    'For AutoCAD 2021 to 2027. It has been tested in AutoCAD 2027.' + #13#10#13#10 +
    'AutoCAD finds your saved patterns through its support path, so one folder is added to it: ' +
    ExpandConstant('{userappdata}\HatchManager\patterns') + '. Uninstalling takes it out again.';

  Img := TBitmapImage.Create(Page);
  Img.Parent := Page.Surface;
  Img.Bitmap := WizardForm.WizardSmallBitmapImage.Bitmap;
  Img.Stretch := True;
  Img.Top := Lbl.Top + Lbl.Height + ScaleY(12);
  Img.Height := Page.Surface.Height - Img.Top - ScaleY(4);
  if Img.Height > ScaleY(130) then Img.Height := ScaleY(130);
  Img.Width := Img.Height;
  Img.Left := (Page.Surface.Width - Img.Width) div 2;

  WizardForm.BringToFront;
  ForceWindowToFront(WizardForm.Handle);
end;

{ From Layer Herder's installer: with APPAUTOLOAD at 0, AutoCAD loads no plug-in by itself,
  and says nothing about it. }
procedure WarnIfAutoloadDisabled;
var
  Profiles: TStringList;
  Value: String;
  I: Integer;
begin
  Profiles := AutoCADProfiles();
  try
    for I := 0 to Profiles.Count - 1 do
      if RegQueryStringValue(HKCU, Profiles[I] + '\Variables', 'APPAUTOLOAD', Value) and (Value = '0') then
      begin
        SuppressibleMsgBox('{#MyAppName} is installed, but an AutoCAD profile (' + ExtractFileName(Profiles[I]) +
          ') does not load plug-ins at startup.' + #13#10#13#10 +
          'In AutoCAD, type APPAUTOLOAD and set it back to 14, the default.', mbInformation, MB_OK, IDOK);
        Exit;
      end;
  finally
    Profiles.Free;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then Exit;
  { After a copy error, "skip this file" still ends here. The earlier version then comes back. }
  if not BundleComplete(AppFolder) then
  begin
    if BackupReady then
      SuppressibleMsgBox('Some files could not be copied, so the earlier version is put back when setup closes. ' +
        'Run setup again.', mbError, MB_OK, IDOK)
    else
      SuppressibleMsgBox('Some files could not be copied. Run setup again.', mbError, MB_OK, IDOK);
    Exit;
  end;
  if BackupReady then DelTree(BackupRoot, True, True, True);
  BackupReady := False;
  WarnIfAutoloadDisabled;
end;

{ Setup was canceled or stopped after the old files were moved. }
procedure DeinitializeSetup();
begin
  if BackupReady and not PutBack(AppFolder, BackupRoot) then
    SuppressibleMsgBox('{#MyAppName} was not installed, and the earlier version could not be put back. ' +
      'Run setup again. The earlier files are in' + #13#10 + BackupRoot, mbError, MB_OK, IDOK);
end;

function InitializeUninstall(): Boolean;
begin
  Result := AskToCloseAutoCAD() and AskToCloseHatchWindow();
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Folder: String;
begin
  if CurUninstallStep <> usPostUninstall then Exit;
  TakeOffSupportPaths();
  Folder := ExpandConstant('{userappdata}\HatchManager');
  { The safe answer is the default one, also without a screen. }
  if DirExists(Folder) and (SuppressibleMsgBox('Also delete your saved patterns and their backups?' + #13#10#13#10 + Folder + #13#10#13#10 +
      'This cannot be undone. Choose No to keep them.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then
    DelTree(Folder, True, True, True);
end;
