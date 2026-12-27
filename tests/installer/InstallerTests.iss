; Runs the installer's own rules, and installs nothing: it stops before any window, with
; what it found in the file that /RESULT= names. Run it with tests/installer/run.ps1.
#define OutDir GetEnv('HM_OUT')
[Setup]
AppName=HatchManager installer tests
AppVersion=1
CreateAppDir=no
Uninstallable=no
PrivilegesRequired=lowest
OutputDir={#OutDir}
OutputBaseFilename=installer-tests

[Code]
#include "..\..\installer\HatchManagerShared.iss"

var
  Report: String;

procedure Check(const What, Got, Wanted: String);
begin
  if Got = Wanted then
    Report := Report + 'ok   ' + What + #13#10
  else
    Report := Report + 'FAIL ' + What + ': got [' + Got + '], wanted [' + Wanted + ']' + #13#10;
end;

{ What is in a made-up bundle: the version, the program, and a file of no version's. }
function Seen(const App: String): String;
begin
  Result := BundleVersion(App);
  if FileExists(App + '\Contents\new.dll') then Result := Result + ' new';
  if FileExists(App + '\Contents\old.dll') then Result := Result + ' old';
  if FileExists(App + '\stray.txt') then Result := Result + ' stray';
end;

procedure Put(const App, Version, Dll: String);
begin
  ForceDirectories(App + '\Contents');
  SaveStringToFile(App + '\PackageContents.xml', '<ApplicationPackage SchemaVersion="1.0" AppVersion="' + Version + '" Name="x">', False);
  SaveStringToFile(App + '\Contents\' + Dll, 'x', False);
end;

{ Moves the old files aside and back, in setup's own temporary folder. }
procedure CheckMoves(Whole: Boolean; const Kind: String);
var
  App, Backup: String;
  Held: TFileStream;
begin
  App := ExpandConstant('{tmp}\' + Kind + '\HatchManager.bundle');
  Backup := ExpandConstant('{tmp}\' + Kind + '\old');
  Put(App, '0.1.0', 'old.dll');
  SaveStringToFile(App + '\stray.txt', 'x', False);

  Held := TFileStream.Create(App + '\Contents\old.dll', fmOpenRead or fmShareDenyWrite);
  try
    if MoveAside(App, Backup, Whole) then Check(Kind + ': a file in use stops it', 'moved', 'not moved');
  finally
    Held.Free;
  end;
  Check(Kind + ': a file in use leaves everything', Seen(App), '0.1.0 old stray');
  if DirExists(Backup) then Check(Kind + ': and no backup', 'a folder', 'none');

  if not MoveAside(App, Backup, Whole) then Check(Kind + ': moves', 'not moved', 'moved');
  if Whole then Check(Kind + ': nothing left', Seen(App), '')
  else Check(Kind + ': only the plug-in moves', Seen(App), ' stray');

  Put(App, '0.2.0', 'new.dll');
  if not PutBack(App, Backup) then Check(Kind + ': goes back', 'no', 'yes');
  Check(Kind + ': the old version is back, whole', Seen(App), '0.1.0 old stray');
  if DirExists(Backup) then Check(Kind + ': no backup is left', 'a folder', 'none');
end;

procedure CheckComplete();
var
  App: String;
  I: Integer;
begin
  App := ExpandConstant('{tmp}\complete');
  Put(App, '0.2.0', 'x.dll');
  for I := 24 to 26 do
  begin
    if BundleComplete(App) then Check('a bundle with files missing', 'complete', 'not');
    ForceDirectories(App + '\Contents\R' + IntToStr(I));
    SaveStringToFile(App + '\Contents\R' + IntToStr(I) + '\HatchManager.dll', 'x', False);
    SaveStringToFile(App + '\Contents\R' + IntToStr(I) + '\hatch_manager_ui.exe', 'x', False);
  end;
  if BundleComplete(App) then Check('a bundle without the hatch library', 'complete', 'not');
  ForceDirectories(App + '\Contents\Library');
  SaveStringToFile(App + '\Contents\Library\Hatch Library Notes.txt', 'x', False);
  SaveStringToFile(App + '\Contents\Library\index.json', 'x', False);
  SaveStringToFile(App + '\Contents\Library\BRICK-MOD-RUN.pat', 'x', False);
  if BundleComplete(App) then Check('a whole bundle', 'complete', 'complete') else Check('a whole bundle', 'not', 'complete');
end;

function InitializeSetup(): Boolean;
var
  Ours, Value: String;
  Profiles: TStringList;
  I, Lists: Integer;
  HasPercent: Boolean;
begin
  Ours := 'C:\Users\x\AppData\Roaming\HatchManager\patterns';
  Check('the last entry goes', WithoutFolder('C:\A;D:\B b;' + Ours, Ours), 'C:\A;D:\B b');
  Check('the first entry goes', WithoutFolder(Ours + ';C:\A', Ours), 'C:\A');
  Check('one in the middle goes', WithoutFolder('C:\A;' + Ours + ';%AppData%\B;', Ours), 'C:\A;%AppData%\B;');
  Check('any case, and a backslash at the end', WithoutFolder('C:\A;' + Uppercase(Ours) + '\;C:\B', Ours), 'C:\A;C:\B');
  Check('twice', WithoutFolder(Ours + ';C:\A;' + Ours, Ours), 'C:\A');
  Check('a longer folder stays', WithoutFolder('C:\A;' + Ours + '2;' + Ours + '\old', Ours), 'C:\A;' + Ours + '2;' + Ours + '\old');
  Check('empty entries and spaces stay as they are', WithoutFolder('C:\A;; C:\B ;', Ours), 'C:\A;; C:\B ;');
  Check('nothing of ours, nothing changed', WithoutFolder('C:\A', Ours), 'C:\A');
  Check('an empty list', WithoutFolder('', Ours), '');
  Check('only ours', WithoutFolder(Ours, Ours), '');
  Check('UserProfile entry goes', WithoutFolder('%UserProfile%\AppData\Roaming\HatchManager\patterns', ExpandConstant('{userappdata}\HatchManager\patterns')), '');
  Check('AppData entry goes', WithoutFolder('%AppData%\HatchManager\patterns', ExpandConstant('{userappdata}\HatchManager\patterns')), '');
  Check('other variable stays as stored', WithoutFolder('%UserProfile%\AppData\Roaming\Elsewhere', ExpandConstant('{userappdata}\HatchManager\patterns')), '%UserProfile%\AppData\Roaming\Elsewhere');
  Check('unknown variable stays as stored', WithoutFolder('%NoSuchName%\x', ExpandConstant('{userappdata}\HatchManager\patterns')), '%NoSuchName%\x');

  CheckMoves(False, 'update');
  CheckMoves(True, 'clean');
  CheckComplete();
  Check('no version without a bundle', BundleVersion('Z:\not there'), '');

  { Reading only, on this computer's own profiles. No folder is named in the report. }
  Profiles := AutoCADProfiles();
  Lists := 0;
  HasPercent := False;
  for I := 0 to Profiles.Count - 1 do
    if RegQueryStringValue(HKCU, Profiles[I] + '\General', 'ACAD', Value) then
    begin
      Lists := Lists + 1;
      if Pos('%', Value) > 0 then HasPercent := True;
      if WithoutFolder(Value, 'Z:\not there') = Value then
        Report := Report + 'ok   a support path without the target stays unchanged' + #13#10
      else
        Report := Report + 'FAIL a support path without the target changed' + #13#10;
    end;
  Report := Report + 'info ' + IntToStr(Profiles.Count) + ' profiles, ' + IntToStr(Lists) + ' with a support path' + #13#10;
  if HasPercent then Report := Report + 'info a percent sign is present in a support path value' + #13#10
  else Report := Report + 'info no percent sign is present in support path values' + #13#10;
  Profiles.Free;
  if IsAutoCADRunning() then
    Report := Report + 'info AutoCAD is open' + #13#10
  else
    Report := Report + 'info AutoCAD is not open' + #13#10;
  SaveStringToFile(ExpandConstant('{param:RESULT}'), Report, False);
  Result := False;
end;
