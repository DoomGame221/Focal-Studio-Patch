; =====================================================================
;  Clannad Thai Patch V10.7 - Inno Setup Installer Script
;  (เวอร์ชันภาษาไทยเต็มรูปแบบ พร้อมหน้าข้อตกลงก่อนติดตั้ง และภาพประกอบ)
; =====================================================================
;  รองรับทั้งการ compile จากใน repo (Clannad-Experimental-Lab\installer\)
;  และการวางไฟล์แพตช์ไว้ระดับเดียวกับ .iss แบบ standalone:
;    - dsound.dll            <- ..\Dsound-dll\dsound_new.dll (หรือ dsound.dll)
;    - thai_pua_mapping.json <- ..\thai_pua_mapping.json (หรือ thai_pua_mapping.json)
;    - vn\data\Gameexe.ini   <- ..\Gameexe.ini (หรือ vn\data\Gameexe.ini)
;    - vn\data\Seen.txt      <- vn\data\Seen.txt (หรือ ..\Seen.txt)
;    - vn\Font\DFRule71.ttf  <- vn\Font\DFRule71.ttf (หรือ ..\DFRule71.ttf)
;    - PatchConfig.ini, License.txt, vn\data\g00\*, Images\* (ในโฟลเดอร์นี้)
;  วิธีใช้:
;    เปิดไฟล์นี้ด้วย Inno Setup 6 / 7 (ISCC.exe) แล้วกด Compile (F9)
;    จะได้ไฟล์ติดตั้ง .exe ออกมาในโฟลเดอร์ Output
; =====================================================================

#define MyAppName "Clannad Thai Patch"
#define MyAppVersion "10.7"
#define MyAppVersionFull "10.7.0.0"
#define MyAppPublisher "Focal Studio"
#define MyAppAuthor "Focalors Tsubasa"
#define SteamAppID "324160"
#define GameExeName "SiglusEngine_Steam.exe"

; อ้างอิงตำแหน่งไฟล์เทียบกับโฟลเดอร์ของสคริปต์ (SourcePath) เพื่อ compile ได้จากทุก cwd
#define ScriptDir AddBackslash(SourcePath)

#if FileExists(ScriptDir + "..\Dsound-dll\dsound_new.dll")
  #define SrcDsound "..\Dsound-dll\dsound_new.dll"
#elif FileExists(ScriptDir + "dsound.dll")
  #define SrcDsound "dsound.dll"
#else
  #error "Missing dsound.dll (checked ..\Dsound-dll\dsound_new.dll and dsound.dll)"
#endif

#if FileExists(ScriptDir + "..\thai_pua_mapping.json")
  #define SrcPuaMap "..\thai_pua_mapping.json"
#elif FileExists(ScriptDir + "thai_pua_mapping.json")
  #define SrcPuaMap "thai_pua_mapping.json"
#else
  #error "Missing thai_pua_mapping.json (checked ..\thai_pua_mapping.json and thai_pua_mapping.json)"
#endif

#if FileExists(ScriptDir + "..\Gameexe.ini")
  #define SrcGameexe "..\Gameexe.ini"
  #define UseRootGameexe 1
#elif FileExists(ScriptDir + "vn\data\Gameexe.ini")
  #define SrcGameexe "vn\data\Gameexe.ini"
  #define UseRootGameexe 0
#else
  #error "Missing Gameexe.ini (checked ..\Gameexe.ini and vn\data\Gameexe.ini)"
#endif

#if FileExists(ScriptDir + "vn\data\Seen.txt")
  #define SrcSeen "vn\data\Seen.txt"
  #define UseRootSeen 0
#elif FileExists(ScriptDir + "..\Seen.txt")
  #define SrcSeen "..\Seen.txt"
  #define UseRootSeen 1
#else
  #error "Missing Seen.txt (checked vn\data\Seen.txt and ..\Seen.txt)"
#endif

#if FileExists(ScriptDir + "vn\Font\DFRule71.ttf")
  #define SrcFont "vn\Font\DFRule71.ttf"
  #define UseRootFont 0
#elif FileExists(ScriptDir + "..\DFRule71.ttf")
  #define SrcFont "..\DFRule71.ttf"
  #define UseRootFont 1
#else
  #error "Missing DFRule71.ttf (checked vn\Font\DFRule71.ttf and ..\DFRule71.ttf)"
#endif

#pragma message "Resolved dsound.dll            <- " + SrcDsound
#pragma message "Resolved thai_pua_mapping.json <- " + SrcPuaMap
#pragma message "Resolved Gameexe.ini           <- " + SrcGameexe
#pragma message "Resolved Seen.txt              <- " + SrcSeen
#pragma message "Resolved DFRule71.ttf          <- " + SrcFont

[Setup]
AppId={{E4985919-3794-45AF-B206-3F1857C5FC6E}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppCopyright=Copyright (C) 2026 {#MyAppPublisher} - {#MyAppAuthor}
; Windows shows this on the setup .exe's Properties > Details tab. It needs the
; four-part x.x.x.x form, which MyAppVersion ("10.7") is not, so it is spelled out.
VersionInfoVersion={#MyAppVersionFull}
VersionInfoProductVersion={#MyAppVersionFull}
VersionInfoProductName={#MyAppName}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppName} V{#MyAppVersion} Setup
VersionInfoCopyright=Copyright (C) 2026 {#MyAppPublisher} - {#MyAppAuthor}
; ไฟล์ทั้งหมดในแพตช์นี้เป็นไฟล์ใหม่ ไม่ทับไฟล์เกมต้นฉบับ จึงสามารถถอนการติดตั้งได้ตามปกติ
Uninstallable=yes
UninstallDisplayName={#MyAppName} V{#MyAppVersion}
UninstallDisplayIcon={app}\{#GameExeName}
CloseApplications=yes
CloseApplicationsFilter=*.exe,*.dll
RestartApplications=no
DisableProgramGroupPage=yes
; ---- เปิดหน้า Main (Welcome Page) เพื่อให้แสดงหน้าแรกและภาพประกอบ ----
DisableWelcomePage=no
DefaultDirName={code:GetClannadDir}
DisableDirPage=no
DirExistsWarning=no
UsePreviousAppDir=no
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequiredOverridesAllowed=dialog
PrivilegesRequired=lowest
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
OutputDir=Output
OutputBaseFilename=ClannadTHPatch_V{#MyAppVersion}_Setup

; ---- ไอคอนภายนอกของตัวแอปติดตั้ง .exe (แก้ปัญหาไอคอนแอปไม่แสดงผล) ----
SetupIconFile=Images\InstallerIcon.ico

; ---- หน้าข้อตกลงก่อนติดตั้ง (แสดงก่อนหน้าเลือกโฟลเดอร์ปลายทาง) ----
LicenseFile=License.txt
; ---- ภาพประกอบหน้า Wizard ----
; ภาพใหญ่ฝั่งซ้าย (แสดงในหน้า Welcome / License / เลือกโฟลเดอร์ / Finished) ขนาด 164x314
WizardImageFile=Images\CLANNAD-LOGO-2.bmp
; โลโก้เล็กมุมขวาบน (แสดงในหน้าที่ไม่ใช่ Welcome/Finished) ขนาด 55x58
WizardSmallImageFile=Images\WizardSmallImage.bmp

[Languages]
; ใช้ไฟล์ภาษาไทยของ Inno Setup (ถ้ามี) และ override ข้อความหลักด้วยชุดภาษาไทยด้านล่าง
#if FileExists(AddBackslash(CompilerPath) + "Languages\Thai.isl")
Name: "thai"; MessagesFile: "compiler:Languages\Thai.isl"
#else
Name: "thai"; MessagesFile: "compiler:Default.isl"
#endif

[Files]
; ===== เนื้อหาแพตช์ทั้งหมดเป็นไฟล์ใหม่ ไม่ทับไฟล์เกมเดิม จึงวางเพิ่มเข้าไปในโฟลเดอร์เกมได้เลย =====
; Excludes กัน "Source-code", ไฟล์สำรอง, log และ config ของเครื่องมือ build ที่อาจติดมาใน vn
#if UseRootGameexe == 1
Source: "vn\*"; DestDir: "{app}\vn"; Flags: recursesubdirs createallsubdirs ignoreversion; Excludes: "Source-code\*;Source-code;\Source-code\*;*.bak;*.bak-*;*.log;clannad_tool_config.json;data\Gameexe.ini"
Source: "{#SrcGameexe}"; DestDir: "{app}\vn\data"; DestName: "Gameexe.ini"; Flags: ignoreversion
#else
Source: "vn\*"; DestDir: "{app}\vn"; Flags: recursesubdirs createallsubdirs ignoreversion; Excludes: "Source-code\*;Source-code;\Source-code\*;*.bak;*.bak-*;*.log;clannad_tool_config.json"
#endif
#if UseRootSeen == 1
Source: "{#SrcSeen}"; DestDir: "{app}\vn\data"; DestName: "Seen.txt"; Flags: ignoreversion
#endif
#if UseRootFont == 1
Source: "{#SrcFont}"; DestDir: "{app}\vn\Font"; DestName: "DFRule71.ttf"; Flags: ignoreversion
#endif
Source: "{#SrcDsound}"; DestDir: "{app}"; DestName: "dsound.dll"; Flags: ignoreversion
Source: "{#SrcPuaMap}"; DestDir: "{app}"; DestName: "thai_pua_mapping.json"; Flags: ignoreversion
Source: "PatchConfig.ini"; DestDir: "{app}"; Flags: ignoreversion

[UninstallDelete]
; ลบเฉพาะไฟล์ log ที่ dsound.dll อาจสร้างขึ้นตอนเปิด VerboseFileLog (ไม่แตะไฟล์เกมหรือเซฟ)
Type: files; Name: "{app}\ThaiPatch_debug.log"

[Code]

// ตรวจสอบว่าโฟลเดอร์ที่เลือก คือโฟลเดอร์เกม Clannad จริง ๆ (มี exe ของเกมอยู่)
function IsValidClannadDir(Dir: String): Boolean;
begin
  Result := (Dir <> '') and FileExists(AddBackslash(Dir) + '{#GameExeName}');
end;

function NormalizeSteamPath(Raw: String): String;
begin
  Result := Trim(Raw);
  StringChangeEx(Result, '\\', '\', True);
  StringChangeEx(Result, '/', '\', True);
end;

// อ่าน libraryfolders.vdf เพื่อหาโฟลเดอร์เกมใน Steam Library อื่น (เช่น D:\SteamLibrary)
function FindClannadInLibraryFoldersVdf(VdfPath: String): String;
var
  Lines: TArrayOfString;
  I, QuotePos: Integer;
  Line, Rest, LibPath, Candidate: String;
begin
  Result := '';
  if not FileExists(VdfPath) then Exit;
  if not LoadStringsFromFile(VdfPath, Lines) then Exit;

  for I := 0 to GetArrayLength(Lines) - 1 do
  begin
    Line := Trim(Lines[I]);
    if Copy(Line, 1, 6) = '"path"' then
    begin
      Rest := Trim(Copy(Line, 7, Length(Line) - 6));
      if (Length(Rest) >= 2) and (Rest[1] = '"') then
      begin
        Delete(Rest, 1, 1);
        QuotePos := Pos('"', Rest);
        if QuotePos > 1 then
        begin
          LibPath := NormalizeSteamPath(Copy(Rest, 1, QuotePos - 1));
          if LibPath <> '' then
          begin
            Candidate := AddBackslash(LibPath) + 'steamapps\common\CLANNAD';
            if IsValidClannadDir(Candidate) then
            begin
              Result := Candidate;
              Exit;
            end;
          end;
        end;
      end;
    end;
  end;
end;

// พยายามหาโฟลเดอร์ติดตั้ง Clannad จาก Steam registry และ libraryfolders.vdf โดยอัตโนมัติ
function GetClannadDir(Param: String): String;
var
  SteamPath, Candidate: String;
begin
  Result := '';

  // 1) ลองอ่านจาก Windows Uninstall key ของ Steam App (แม่นยำที่สุด)
  if IsWin64 then
  begin
    if RegQueryStringValue(HKLM64, 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Steam App {#SteamAppID}', 'InstallLocation', Candidate) then
    begin
      Candidate := NormalizeSteamPath(Candidate);
      if IsValidClannadDir(Candidate) then
      begin
        Result := Candidate;
        Exit;
      end;
    end;
  end;
  if RegQueryStringValue(HKLM32, 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Steam App {#SteamAppID}', 'InstallLocation', Candidate) then
  begin
    Candidate := NormalizeSteamPath(Candidate);
    if IsValidClannadDir(Candidate) then
    begin
      Result := Candidate;
      Exit;
    end;
  end;

  // 2) สำรอง: คีย์เดิมของ Steam Apps
  if RegQueryStringValue(HKLM32, 'SOFTWARE\Valve\Steam\Apps\{#SteamAppID}', 'InstallLocation', Candidate) then
  begin
    Candidate := NormalizeSteamPath(Candidate);
    if IsValidClannadDir(Candidate) then
    begin
      Result := Candidate;
      Exit;
    end;
  end;
  if IsWin64 then
  begin
    if RegQueryStringValue(HKLM64, 'SOFTWARE\Valve\Steam\Apps\{#SteamAppID}', 'InstallLocation', Candidate) then
    begin
      Candidate := NormalizeSteamPath(Candidate);
      if IsValidClannadDir(Candidate) then
      begin
        Result := Candidate;
        Exit;
      end;
    end;
  end;

  // 3) หา base path ของ Steam แล้วตรวจทั้ง library หลัก และ libraryfolders.vdf
  if RegQueryStringValue(HKCU, 'Software\Valve\Steam', 'SteamPath', SteamPath) then
  begin
    SteamPath := NormalizeSteamPath(SteamPath);
    if SteamPath <> '' then
    begin
      Candidate := AddBackslash(SteamPath) + 'steamapps\common\CLANNAD';
      if IsValidClannadDir(Candidate) then
      begin
        Result := Candidate;
        Exit;
      end;
      Candidate := FindClannadInLibraryFoldersVdf(AddBackslash(SteamPath) + 'steamapps\libraryfolders.vdf');
      if Candidate <> '' then
      begin
        Result := Candidate;
        Exit;
      end;
    end;
  end;

  if RegQueryStringValue(HKLM32, 'SOFTWARE\Valve\Steam', 'InstallPath', SteamPath) or
     (IsWin64 and RegQueryStringValue(HKLM64, 'SOFTWARE\Valve\Steam', 'InstallPath', SteamPath)) then
  begin
    SteamPath := NormalizeSteamPath(SteamPath);
    if SteamPath <> '' then
    begin
      Candidate := AddBackslash(SteamPath) + 'steamapps\common\CLANNAD';
      if IsValidClannadDir(Candidate) then
      begin
        Result := Candidate;
        Exit;
      end;
      Candidate := FindClannadInLibraryFoldersVdf(AddBackslash(SteamPath) + 'steamapps\libraryfolders.vdf');
      if Candidate <> '' then
      begin
        Result := Candidate;
        Exit;
      end;
    end;
  end;

  // 4) หาไม่เจอจริง ๆ ให้ใช้ตำแหน่งมาตรฐานของ Steam (32-bit Program Files)
  Result := ExpandConstant('{commonpf32}') + '\Steam\steamapps\common\CLANNAD';
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpSelectDir then
  begin
    if not IsValidClannadDir(WizardDirValue) then
    begin
      Result := False;
      MsgBox(
        'ไม่พบไฟล์เกม Clannad ({#GameExeName}) ในโฟลเดอร์ที่เลือก' + #13#10 +
        'กรุณาเลือกโฟลเดอร์ที่ติดตั้งเกม Clannad จริง (โฟลเดอร์ที่มีไฟล์ {#GameExeName} อยู่)',
        mbError, MB_OK);
    end;
  end;
end;

[Messages]
; =====================================================================
;  ข้อความภาษาไทยสำหรับหน้าจอหลักของตัวติดตั้ง (override จาก Default.isl ภาษาอังกฤษ)
; =====================================================================
thai.SetupAppTitle=ตัวติดตั้ง
thai.SetupWindowTitle=ตัวติดตั้ง - %1
thai.ExitSetupTitle=ออกจากการติดตั้ง
thai.ExitSetupMessage=การติดตั้งยังไม่เสร็จสมบูรณ์ ถ้าคุณออกตอนนี้โปรแกรมจะไม่ถูกติดตั้ง%n%nคุณสามารถเปิดตัวติดตั้งนี้อีกครั้งภายหลังเพื่อทำการติดตั้งให้เสร็จสมบูรณ์%n%nต้องการออกจากการติดตั้งหรือไม่?

; *** ปุ่มต่าง ๆ
thai.ButtonBack=< &ย้อนกลับ
thai.ButtonNext=&ถัดไป >
thai.ButtonInstall=&ติดตั้ง
thai.ButtonOK=ตกลง
thai.ButtonCancel=ยกเลิก
thai.ButtonFinish=เ&สร็จสิ้น
thai.ButtonBrowse=เ&ลือก...
thai.ButtonWizardBrowse=เ&ลือก...
thai.ButtonNewFolder=สร้างโฟลเดอร์ใหม่

; *** หน้า Welcome (เพิ่มชื่อผู้แปล และ กลุ่ม)
thai.WelcomeLabel1=ยินดีต้อนรับสู่ตัวติดตั้ง%n[name]
thai.WelcomeLabel2=โปรแกรมนี้จะติดตั้งแพตช์แปลไทยเวอร์ชัน {#MyAppVersion} ลงในเกม Clannad ที่คุณมีอยู่แล้ว%n%nผู้แปล / ผู้จัดทำ: {#MyAppAuthor} (กลุ่ม {#MyAppPublisher})%n%nไฟล์ในแพตช์นี้เป็นไฟล์ใหม่ทั้งหมด จะไม่เขียนทับไฟล์เกมต้นฉบับ%n%nกรุณาปิดเกม Clannad ก่อนดำเนินการต่อ

; *** หน้าข้อตกลงการใช้งาน (License)
thai.WizardLicense=ข้อตกลงการใช้งาน
thai.LicenseLabel=กรุณาอ่านข้อมูลสำคัญต่อไปนี้ก่อนดำเนินการติดตั้ง
thai.LicenseLabel3=กรุณาอ่านข้อตกลงการใช้งานต่อไปนี้ คุณต้องยอมรับเงื่อนไขของข้อตกลงนี้ก่อนจึงจะดำเนินการติดตั้งต่อได้
thai.LicenseAccepted=ฉัน&ยอมรับข้อตกลง
thai.LicenseNotAccepted=ฉัน&ไม่ยอมรับข้อตกลง

; *** หน้าเลือกโฟลเดอร์ปลายทาง
thai.WizardSelectDir=เลือกโฟลเดอร์เกม Clannad
thai.SelectDirDesc=จะติดตั้งแพตช์ลงในโฟลเดอร์เกม Clannad ของคุณที่ใด?
thai.SelectDirLabel3=ตัวติดตั้งจะวางไฟล์แพตช์ลงในโฟลเดอร์ด้านล่าง กรุณาเลือกโฟลเดอร์ที่ติดตั้งเกม Clannad ไว้ (โฟลเดอร์ที่มีไฟล์ {#GameExeName})
thai.SelectDirBrowseLabel=หากต้องการเปลี่ยนโฟลเดอร์ ให้กดปุ่ม เลือก...
thai.DiskSpaceMBLabel=การติดตั้งต้องการเนื้อที่ว่างอย่างน้อย [mb] MB
thai.DirDoesntExistTitle=ไม่พบโฟลเดอร์
thai.DirDoesntExist=โฟลเดอร์:%n%n%1%n%nยังไม่มีอยู่ ต้องการสร้างโฟลเดอร์นี้หรือไม่?

; *** หน้าพร้อมติดตั้ง
thai.WizardReady=พร้อมที่จะติดตั้ง
thai.ReadyLabel1=ตัวติดตั้งพร้อมที่จะเริ่มติดตั้ง [name] ลงในเครื่องคอมพิวเตอร์ของคุณแล้ว
thai.ReadyLabel2a=คลิกปุ่ม ติดตั้ง เพื่อดำเนินการติดตั้งต่อ หรือคลิกปุ่ม ย้อนกลับ เพื่อตรวจสอบหรือเปลี่ยนแปลงการตั้งค่า
thai.ReadyLabel2b=คลิกปุ่ม ติดตั้ง เพื่อดำเนินการติดตั้งต่อ
thai.ReadyMemoDir=โฟลเดอร์ปลายทาง:

; *** หน้ากำลังติดตั้ง
thai.WizardInstalling=กำลังติดตั้ง
thai.InstallingLabel=กรุณารอสักครู่ ขณะนี้กำลังติดตั้ง [name] ลงในเครื่องคอมพิวเตอร์ของคุณ

; *** หน้าติดตั้งเสร็จสมบูรณ์
thai.FinishedHeadingLabel=ติดตั้งแพตช์เสร็จสมบูรณ์
thai.FinishedLabelNoIcons=แพตช์ภาษาไทยสำหรับ Clannad เวอร์ชัน {#MyAppVersion} ถูกติดตั้งเรียบร้อยแล้ว โดย {#MyAppPublisher}
thai.FinishedLabel=แพตช์ภาษาไทยสำหรับ Clannad เวอร์ชัน {#MyAppVersion} ถูกติดตั้งเรียบร้อยแล้ว โดย {#MyAppPublisher}%n%nสามารถเปิดเกมได้ตามปกติผ่าน Steam
thai.ClickFinish=คลิกปุ่ม เสร็จสิ้น เพื่อออกจากตัวติดตั้ง

; *** สถานะระหว่างติดตั้ง
thai.StatusExtractFiles=กำลังคัดลอกไฟล์...
thai.StatusCreateDirs=กำลังสร้างโฟลเดอร์...
thai.StatusSavingUninstall=กำลังบันทึกข้อมูลสำหรับถอนการติดตั้ง...
thai.StatusRollback=กำลังยกเลิกการเปลี่ยนแปลงทั้งหมด...

; *** ข้อความตอนถอนการติดตั้ง
thai.UninstallAppTitle=ถอนการติดตั้ง
thai.UninstallAppFullTitle=ถอนการติดตั้ง %1
thai.ConfirmUninstall=ต้องการถอนการติดตั้ง %1 และองค์ประกอบทั้งหมดหรือไม่?
thai.UninstallStatusLabel=กรุณารอสักครู่ ขณะนี้กำลังถอนการติดตั้ง %1 ออกจากเครื่องคอมพิวเตอร์
thai.UninstalledAll=%1 ถูกถอนการติดตั้งออกจากเครื่องคอมพิวเตอร์ของคุณเรียบร้อยแล้ว
thai.OnlyAdminCanUninstall=คุณต้องเข้าสู่ระบบด้วยสิทธิ์ผู้ดูแลระบบ (Administrator) จึงจะสามารถถอนการติดตั้งโปรแกรมนี้ได้