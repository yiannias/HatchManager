// What setup and its test (tests/installer) share. Pascal Script, included in [Code].

{ Dest is by value: setup hands over the address of its characters, which Windows fills in. }
function ExpandEnvironmentStringsW(Source, Dest: String; Size: LongWord): LongWord;
  external 'ExpandEnvironmentStringsW@kernel32.dll stdcall';

{ `Value` with its variables, such as %UserProfile%, replaced. AutoCAD stores folders with them. }
function Expanded(const Value: String): String;
var
  Buffer: String;
  Needed: LongWord;
begin
  Result := Value;
  if Pos('%', Value) = 0 then Exit;
  Needed := ExpandEnvironmentStringsW(Value, '', 0);
  if Needed = 0 then Exit;
  SetLength(Buffer, Needed);
  if ExpandEnvironmentStringsW(Value, Buffer, Needed) <> Needed then Exit;
  Result := Copy(Buffer, 1, Needed - 1);
end;

{ The AppVersion that a bundle's PackageContents.xml names, or nothing. }
function BundleVersion(const App: String): String;
var
  Text: AnsiString;
  Rest: String;
  P: Integer;
begin
  Result := '';
  if not LoadStringFromFile(App + '\PackageContents.xml', Text) then Exit;
  Rest := String(Text);
  P := Pos('AppVersion="', Rest);
  if P = 0 then Exit;
  Rest := Copy(Rest, P + 12, 40);
  P := Pos('"', Rest);
  if P > 1 then Result := Copy(Rest, 1, P - 1);
end;

{ Whether the bundle has what every supported AutoCAD needs, as scripts/make-installer.ps1 checks. }
function BundleComplete(const App: String): Boolean;
var
  I: Integer;
  Era: String;
begin
  Result := FileExists(App + '\PackageContents.xml') and
    FileExists(App + '\Contents\Library\Hatch Library Notes.txt') and
    FileExists(App + '\Contents\Library\index.json') and
    FileExists(App + '\Contents\Library\BRICK-MOD-RUN.pat');
  for I := 24 to 26 do
  begin
    Era := App + '\Contents\R' + IntToStr(I) + '\';
    Result := Result and FileExists(Era + 'HatchManager.dll') and FileExists(Era + 'hatch_manager_ui.exe');
  end;
end;

{ Puts back what MoveAside moved, over whatever a stopped setup left. False when something could
  not go back: it is then still in Backup. }
function PutBack(const App, Backup: String): Boolean;
begin
  Result := True;
  if DirExists(Backup + '\Whole') then
  begin
    DelTree(App, True, True, True);
    Result := RenameFile(Backup + '\Whole', App);
  end;
  if DirExists(Backup + '\Contents') then
  begin
    DelTree(App + '\Contents', True, True, True);
    ForceDirectories(App);
    Result := RenameFile(Backup + '\Contents', App + '\Contents');
  end;
  if FileExists(Backup + '\PackageContents.xml') then
  begin
    DeleteFile(App + '\PackageContents.xml');
    ForceDirectories(App);
    Result := RenameFile(Backup + '\PackageContents.xml', App + '\PackageContents.xml') and Result;
  end;
  RemoveDir(Backup);
end;

{ Moves the installed files to Backup, all of them or only the plug-in's own. Moving a folder is
  all or nothing: a file in use stops it. False when it did not work:
  Backup is then gone again, unless something could not go back. }
function MoveAside(const App, Backup: String; Whole: Boolean): Boolean;
begin
  Result := ForceDirectories(Backup);
  if not Result then Exit;
  if Whole then
    Result := RenameFile(App, Backup + '\Whole')
  else
  begin
    if DirExists(App + '\Contents') then
      Result := RenameFile(App + '\Contents', Backup + '\Contents');
    if Result and FileExists(App + '\PackageContents.xml') then
      Result := RenameFile(App + '\PackageContents.xml', Backup + '\PackageContents.xml');
  end;
  if not Result then PutBack(App, Backup);
end;

{ `Value`, a list with ';' between folders, without `Folder`. Every other entry stays as it is,
  character for character. Variables expand for comparison only. The plug-in's own rule: any case,
  and no matter whether there is a backslash at the end. }
function WithoutFolder(const Value, Folder: String): String;
var
  Rest, Entry, Wanted: String;
  P: Integer;
  First: Boolean;
begin
  Result := '';
  First := True;
  Wanted := Lowercase(RemoveBackslashUnlessRoot(Trim(Expanded(Folder))));
  Rest := Value;
  repeat
    P := Pos(';', Rest);
    if P = 0 then
      Entry := Rest
    else
      Entry := Copy(Rest, 1, P - 1);
    if Lowercase(RemoveBackslashUnlessRoot(Trim(Expanded(Entry)))) <> Wanted then
    begin
      if not First then Result := Result + ';';
      Result := Result + Entry;
      First := False;
    end;
    if P > 0 then Rest := Copy(Rest, P + 1, Length(Rest));
  until P = 0;
end;

{ The registry key of every AutoCAD profile of this user. The caller frees the list. }
function AutoCADProfiles(): TStringList;
var
  Series, Products, Names: TArrayOfString;
  I, J, K: Integer;
  Base: String;
begin
  Result := TStringList.Create;
  Base := 'Software\Autodesk\AutoCAD';
  if not RegGetSubkeyNames(HKCU, Base, Series) then Exit;
  for I := 0 to GetArrayLength(Series) - 1 do
    if RegGetSubkeyNames(HKCU, Base + '\' + Series[I], Products) then
      for J := 0 to GetArrayLength(Products) - 1 do
        if RegGetSubkeyNames(HKCU, Base + '\' + Series[I] + '\' + Products[J] + '\Profiles', Names) then
          for K := 0 to GetArrayLength(Names) - 1 do
            Result.Add(Base + '\' + Series[I] + '\' + Products[J] + '\Profiles\' + Names[K]);
end;

{ Takes the plug-in's own two folders, and nothing else, off AutoCAD's support path in every profile.
  AutoCAD must be closed: it writes its own list back when it closes. }
procedure TakeOffSupportPaths();
var
  Profiles: TStringList;
  Value, Kept, Folder, Shipped: String;
  I: Integer;
begin
  Folder := ExpandConstant('{userappdata}\HatchManager\patterns');
  { AutoCAD adds this one by itself, for as long as it runs. A profile may have kept it. }
  Shipped := ExpandConstant('{commonpf64}\Autodesk\ApplicationPlugins\HatchManager.bundle\Contents\Library');
  Profiles := AutoCADProfiles();
  try
    for I := 0 to Profiles.Count - 1 do
      if RegQueryStringValue(HKCU, Profiles[I] + '\General', 'ACAD', Value) then
      begin
        Kept := WithoutFolder(WithoutFolder(Value, Folder), Shipped);
        { This keeps the value's type: AutoCAD uses an expandable string. Never leave it empty. }
        if (Kept <> Value) and (Trim(Kept) <> '') then
          RegWriteStringValue(HKCU, Profiles[I] + '\General', 'ACAD', Kept);
      end;
  finally
    Profiles.Free;
  end;
end;

function IsAutoCADRunning(): Boolean;
var
  Locator, Service, Found: Variant;
begin
  Result := False;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\cimv2');
    Found := Service.ExecQuery('SELECT ProcessId FROM Win32_Process WHERE Name = "acad.exe"');
    Result := Found.Count > 0;
  except
    { Not known. A file in use then stops the installation by itself. }
  end;
end;
