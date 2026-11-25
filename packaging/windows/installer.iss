; NexOS Browser installer for Windows (Inno Setup 6). Installs for the
; current user only (no administrator rights needed), with a Start menu
; entry, an optional desktop icon, and an uninstaller that can keep or
; delete the browsing data.

#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{6E0B8C1E-4E7B-4C4C-9B1F-0B5A1D9C2E71}
AppName=NexOS Browser
AppVersion={#Version}
AppPublisher=BrainIQ
AppPublisherURL=https://brainiq.tech
AppComments=Designed and developed by Aqedion
DefaultDirName={localappdata}\Programs\NexOS Browser
DefaultGroupName=NexOS Browser
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=NexOS-Browser-Setup-{#Version}
SetupIconFile={#Icon}
UninstallDisplayIcon={app}\nexos-browser.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
LicenseFile={#Source}\LICENSE.txt

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{group}\NexOS Browser"; Filename: "{app}\nexos-browser.exe"
Name: "{userdesktop}\NexOS Browser"; Filename: "{app}\nexos-browser.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop icon"; Flags: unchecked

[Run]
Filename: "{app}\nexos-browser.exe"; Description: "Open NexOS Browser"; Flags: nowait postinstall skipifsilent

[Registry]
; A web browser Windows can offer as the default (Settings → Default apps):
; the person chooses it there; the browser's button opens that page.
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser"; ValueType: string; ValueData: "NexOS Browser"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "NexOS Browser"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A private browser with built-in ad blocking and on-device AI, by BrainIQ"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\nexos-browser.exe,0"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "NexOSBrowserURL"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "NexOSBrowserURL"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "NexOSBrowserHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "NexOSBrowserHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\DefaultIcon"; ValueType: string; ValueData: "{app}\nexos-browser.exe,0"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\NexOS Browser\shell\open\command"; ValueType: string; ValueData: """{app}\nexos-browser.exe"""
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "NexOS Browser"; ValueData: "Software\Clients\StartMenuInternet\NexOS Browser\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\NexOSBrowserURL"; ValueType: string; ValueData: "NexOS Browser link"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\NexOSBrowserURL"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\NexOSBrowserURL\DefaultIcon"; ValueType: string; ValueData: "{app}\nexos-browser.exe,0"
Root: HKCU; Subkey: "Software\Classes\NexOSBrowserURL\shell\open\command"; ValueType: string; ValueData: """{app}\nexos-browser.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\NexOSBrowserHTML"; ValueType: string; ValueData: "NexOS Browser HTML document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\NexOSBrowserHTML\DefaultIcon"; ValueType: string; ValueData: "{app}\nexos-browser.exe,0"
Root: HKCU; Subkey: "Software\Classes\NexOSBrowserHTML\shell\open\command"; ValueType: string; ValueData: """{app}\nexos-browser.exe"" ""%1"""

[UninstallRun]

[Code]
// Asks whether to delete the browsing data (history, bookmarks, passwords).
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var Data: String;
begin
  if CurUninstallStep = usPostUninstall then begin
    Data := ExpandConstant('{localappdata}\NexOS Browser');
    if DirExists(Data) then
      if MsgBox('Also delete your NexOS Browser data (history, bookmarks, saved passwords, settings)?',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(Data, True, True, True);
  end;
end;
