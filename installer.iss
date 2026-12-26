[Setup]
AppName=Burst
#define BurstVersion "2.0.1"
AppVersion={#BurstVersion}
AppVerName=Burst {#BurstVersion}
VersionInfoVersion={#BurstVersion}.0
AppPublisher=SidhartSami
AppPublisherURL=https://github.com/SidhartSami/Burst
AppSupportURL=https://github.com/SidhartSami/Burst/issues
AppUpdatesURL=https://github.com/SidhartSami/Burst/releases
DefaultDirName={localappdata}\Programs\Burst
DefaultGroupName=Burst
SetupIconFile=assets\logo.ico
UninstallDisplayIcon={app}\Burst.exe
Compression=lzma2
SolidCompression=yes
OutputDir=Output
OutputBaseFilename=Burst_{#BurstVersion}_Windows_x64_Setup
PrivilegesRequired=lowest
ChangesEnvironment=yes
UsedUserAreasWarning=no
WizardStyle=modern
DisableWelcomePage=no

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

#ifdef RuneUI
[InstallDelete]
Type: files; Name: "{app}\frontend\dist\index.html"
Type: files; Name: "{app}\frontend\dist\logo.png"
Type: files; Name: "{app}\frontend\dist\assets\index-*.js"
Type: files; Name: "{app}\frontend\dist\assets\index-*.css"
Type: dirifempty; Name: "{app}\frontend\dist\assets"
Type: dirifempty; Name: "{app}\frontend\dist"
Type: dirifempty; Name: "{app}\frontend"
Type: files; Name: "{app}\WebView2Loader.dll"
#endif

[Files]
#ifdef RuneUI
Source: "assets\fonts\*-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "assets\Lucide-LICENSE.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
#endif
Source: "target\release\burst-desktop.exe"; DestName: "Burst.exe"; DestDir: "{app}"; Flags: ignoreversion
#ifndef RuneUI
#ifdef WebView2Loader
Source: "{#WebView2Loader}"; DestName: "WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
#endif
Source: "frontend\dist\*"; DestDir: "{app}\frontend\dist"; Flags: ignoreversion recursesubdirs
#endif
Source: "vendor\librqbit\LICENSE"; DestDir: "{app}"; DestName: "librqbit-LICENSE.txt"; Flags: ignoreversion
Source: "complete.wav"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\logo.png"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\logo.ico"; DestDir: "{app}"; Flags: ignoreversion
; Native messaging host
Source: "target\release\native_host.exe";          DestDir: "{app}"; Flags: ignoreversion
Source: "assets\com.burst.download.manager.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\com.burst.download.manager.firefox.json"; DestDir: "{app}"; Flags: ignoreversion

[Registry]
; -- Chrome Native Messaging Host --
Root: HKCU; Subkey: "Software\Google\Chrome\NativeMessagingHosts\com.burst.download.manager"; ValueType: string; ValueData: "{app}\com.burst.download.manager.json"; Flags: uninsdeletekey

; -- Edge Native Messaging Host --
Root: HKCU; Subkey: "Software\Microsoft\Edge\NativeMessagingHosts\com.burst.download.manager"; ValueType: string; ValueData: "{app}\com.burst.download.manager.json"; Flags: uninsdeletekey

; -- Firefox/Zen Native Messaging Host (HKCU) --
Root: HKCU; Subkey: "Software\Mozilla\NativeMessagingHosts\com.burst.download.manager"; ValueType: string; ValueData: "{app}\com.burst.download.manager.firefox.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Zen\NativeMessagingHosts\com.burst.download.manager"; ValueType: string; ValueData: "{app}\com.burst.download.manager.firefox.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Wow6432Node\Mozilla\NativeMessagingHosts\com.burst.download.manager"; ValueType: string; ValueData: "{app}\com.burst.download.manager.firefox.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Wow6432Node\Zen\NativeMessagingHosts\com.burst.download.manager"; ValueType: string; ValueData: "{app}\com.burst.download.manager.firefox.json"; Flags: uninsdeletekey


; -- Magnet Protocol Handler --
Root: HKCU; Subkey: "Software\Classes\magnet"; ValueType: string; ValueData: "URL:Magnet Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\magnet"; ValueName: "URL Protocol"; ValueType: string; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\magnet\DefaultIcon"; ValueType: string; ValueData: "{app}\Burst.exe,0"
Root: HKCU; Subkey: "Software\Classes\magnet\shell\open\command"; ValueType: string; ValueData: """{app}\Burst.exe"" ""%1"""

; -- App Paths Registry --
Root: HKCU; Subkey: "SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\Burst.exe"; ValueType: string; ValueData: "{app}\Burst.exe"; Flags: uninsdeletekey

; -- Add to System PATH --
Root: HKCU; Subkey: "Environment"; ValueName: "Path"; ValueType: expandsz; ValueData: "{olddata};{app}"; Check: NeedsAddPath(ExpandConstant('{app}'))

; -- HKCU Autostart on Boot --
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Burst"; ValueData: """{app}\Burst.exe"" --minimized"; Flags: uninsdeletevalue


[Icons]
Name: "{group}\Burst"; Filename: "{app}\Burst.exe"; AppUserModelID: "Burst.DownloadManager"
Name: "{userdesktop}\Burst"; Filename: "{app}\Burst.exe"; AppUserModelID: "Burst.DownloadManager"; Tasks: desktopicon

[Run]
Filename: "{app}\Burst.exe"; Description: "{cm:LaunchProgram,Burst}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallDelete]
Type: files; Name: "{app}\burst-cli.bat"

[Code]
function EscapeJsonPath(Path: String): String;
begin
  StringChange(Path, '\', '\\');
  Result := Path;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ManifestContent: String;
  ManifestPath: String;
  FirefoxManifestContent: String;
  FirefoxManifestPath: String;
  EscapedPath: String;
begin
  if CurStep = ssPostInstall then
  begin
    ManifestPath := ExpandConstant('{app}\com.burst.download.manager.json');
    FirefoxManifestPath := ExpandConstant('{app}\com.burst.download.manager.firefox.json');
    EscapedPath := EscapeJsonPath(ExpandConstant('{app}\native_host.exe'));
    
    ManifestContent := 
      '{' + #13#10 +
      '  "name": "com.burst.download.manager",' + #13#10 +
      '  "description": "Burst Download Manager Native Messaging Host",' + #13#10 +
      '  "path": "' + EscapedPath + '",' + #13#10 +
      '  "type": "stdio",' + #13#10 +
      '  "allowed_origins": [' + #13#10 +
      '    "chrome-extension://dgikbcilhfjcdaemdnadnokpmfejhcjb/",' + #13#10 +
      '    "chrome-extension://pblmhjepeacmfphcnaaekefjnipfkcfd/"' + #13#10 +
      '  ],' + #13#10 +
      '  "allowed_extensions": [' + #13#10 +
      '    "burst@sidhartsami.com"' + #13#10 +
      '  ]' + #13#10 +
      '}';
    SaveStringToFile(ManifestPath, ManifestContent, False);

    FirefoxManifestContent :=
      '{' + #13#10 +
      '  "name": "com.burst.download.manager",' + #13#10 +
      '  "description": "Burst Download Manager Native Messaging Host",' + #13#10 +
      '  "path": "' + EscapedPath + '",' + #13#10 +
      '  "type": "stdio",' + #13#10 +
      '  "allowed_extensions": [' + #13#10 +
      '    "burst@sidhartsami.com"' + #13#10 +
      '  ]' + #13#10 +
      '}';
    SaveStringToFile(FirefoxManifestPath, FirefoxManifestContent, False);
    
    // Create burst-cli.bat alias
    // We just pass through all arguments (%*) without adding an extra 'pip' 
    // to keep it simple and robust.
    SaveStringToFile(ExpandConstant('{app}\burst-cli.bat'), '@echo off' + #13#10 + '"' + ExpandConstant('{app}\Burst.exe') + '" %*', False);
  end;
end;

function NeedsAddPath(Param: string): boolean;
var
  OrigPath: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', OrigPath) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Uppercase(Param) + ';', ';' + Uppercase(OrigPath) + ';') = 0;
end;

procedure RemovePath(PathToRemove: string);
var
  Paths: string;
  P: Integer;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Paths) then
  begin
    Log('PATH not found');
  end
  else
  begin
    P := Pos(';' + Uppercase(PathToRemove) + ';', ';' + Uppercase(Paths) + ';');
    if P > 0 then
    begin
      if (P > 1) and (P + Length(PathToRemove) > Length(Paths)) then P := P - 1;
      Delete(Paths, P, Length(PathToRemove) + 1);
      RegWriteStringValue(HKCU, 'Environment', 'Path', Paths);
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    RemovePath(ExpandConstant('{app}'));
  end;
end;
