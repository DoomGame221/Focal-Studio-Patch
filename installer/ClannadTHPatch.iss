; =====================================================================
;  Clannad Thai Patch V10.5 - Inno Setup Installer Script
;  (เวอร์ชันภาษาไทยเต็มรูปแบบ พร้อมหน้าข้อตกลงก่อนติดตั้ง และภาพประกอบ)
; =====================================================================
;  วิธีใช้:
;   1) วางไฟล์ .iss นี้ไว้ในโฟลเดอร์เดียวกับที่แตก zip ออกมา ให้โครงสร้างเป็น
;        <โฟลเดอร์นี้>\ClannadTHPatch.iss
;        <โฟลเดอร์นี้>\License.txt
;        <โฟลเดอร์นี้>\PatchConfig.ini
;        <โฟลเดอร์นี้>\dsound.dll
;        <โฟลเดอร์นี้>\thai_pua_mapping.json
;        <โฟลเดอร์นี้>\vn\...
;        <โฟลเดอร์นี้>\Images\CLANNAD-LOGO-2.bmp
;        <โฟลเดอร์นี้>\Images\WizardSmallImage.bmp
;        <โฟลเดอร์นี้>\Images\InstallerIcon.ico  <-- (วางไฟล์ไอคอน .ico ของคุณตรงนี้)
;      (คือให้ .iss อยู่ระดับเดียวกับไฟล์/โฟลเดอร์ที่อยู่ในไฟล์ zip ที่แตกออกมา)
;   2) เปิดไฟล์นี้ด้วยโปรแกรม Inno Setup Compiler (ISCC) แล้วกด Compile (F9)
;   3) จะได้ไฟล์ติดตั้ง .exe ออกมาในโฟลเดอร์ Output
; =====================================================================

#define MyAppName "Clannad Thai Patch"
#define MyAppVersion "10.5"
#define MyAppPublisher "Focal Studio"
#define MyAppAuthor "Focalors Tsubasa"
#define SteamAppID "324160"
#define GameExeName "SiglusEngine_Steam.exe"

[Setup]
AppId={{E4985919-3794-45AF-B206-3F1857C5FC6E}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppCopyright=Copyright (C) 2026 {#MyAppPublisher} - {#MyAppAuthor}
; Windows shows this on the setup .exe's Properties > Details tab. It needs the
; four-part x.x.x.x form, which MyAppVersion ("10.5") is not, so it is spelled out.
VersionInfoVersion=10.5.0.0
VersionInfoProductVersion=10.5.0.0
VersionInfoProductName={#MyAppName}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppName} V{#MyAppVersion} Setup
VersionInfoCopyright=Copyright (C) 2026 {#MyAppPublisher} - {#MyAppAuthor}
; ไฟล์ทั้งหมดในแพตช์นี้เป็นไฟล์ใหม่ ไม่ทับไฟล์เกมต้นฉบับ จึงสามารถถอนการติดตั้งได้ตามปกติ
Uninstallable=yes
UninstallDisplayIcon={app}\{#GameExeName}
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
; ใช้ภาษาไทยเป็นภาษาเดียวของตัวติดตั้ง (ข้อความปุ่ม/หัวข้อ/คำอธิบายแปลไว้ทั้งหมดด้านล่าง)
Name: "thai"; MessagesFile: "compiler:Default.isl"

[Files]
; ===== เนื้อหาแพตช์ทั้งหมดเป็นไฟล์ใหม่ ไม่ทับไฟล์เกมเดิม จึงวางเพิ่มเข้าไปในโฟลเดอร์เกมได้เลย =====
; Excludes กัน "Source-code" ทุกที่ที่อาจติดมาในโฟลเดอร์ vn (ไม่ว่าจะซ้อนอยู่ระดับไหนก็ตาม)
Source: "vn\*"; DestDir: "{app}\vn"; Flags: recursesubdirs createallsubdirs ignoreversion; Excludes: "Source-code\*;Source-code;\Source-code\*"
Source: "dsound.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "thai_pua_mapping.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "PatchConfig.ini"; DestDir: "{app}"; Flags: ignoreversion

[Code]

// พยายามหาโฟลเดอร์ติดตั้ง Clannad จาก Steam registry โดยอัตโนมัติ
function GetClannadDir(Param: String): String;
var
  SteamPath: String;
  GuessPath: String;
begin
  Result := '';

  // ลองอ่านตำแหน่งติดตั้งของเกมโดยตรงจาก Steam App Manifest key ก่อน (แม่นยำที่สุด)
  if RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Valve\Steam\Apps\{#SteamAppID}', 'InstallLocation', Result) then
  begin
    if Result <> '' then Exit;
  end;
  if RegQueryStringValue(HKLM, 'SOFTWARE\Valve\Steam\Apps\{#SteamAppID}', 'InstallLocation', Result) then
  begin
    if Result <> '' then Exit;
  end;

  // เผื่อไว้: เดาจาก Steam library หลัก (ใช้ได้เฉพาะกรณีติดตั้งไว้ที่ library หลัก)
  if RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Valve\Steam', 'InstallPath', SteamPath) or
     RegQueryStringValue(HKLM, 'SOFTWARE\Valve\Steam', 'InstallPath', SteamPath) then
  begin
    GuessPath := SteamPath + '\steamapps\common\CLANNAD';
    if FileExists(GuessPath + '\{#GameExeName}') then
    begin
      Result := GuessPath;
      Exit;
    end;
  end;

  // หาไม่เจอเลยจริง ๆ ให้ลองเดาตำแหน่งมาตรฐานของ Steam ไว้เป็นค่าเริ่มต้น
  // (ผู้ใช้ยังสามารถกด Browse เพื่อเลือกโฟลเดอร์จริงเองได้เสมอ)
  Result := ExpandConstant('{autopf}') + '\Steam\steamapps\common\CLANNAD';
end;

// ตรวจสอบว่าโฟลเดอร์ที่เลือก คือโฟลเดอร์เกม Clannad จริง ๆ (มี exe ของเกมอยู่)
function IsValidClannadDir(Dir: String): Boolean;
begin
  Result := FileExists(AddBackslash(Dir) + '{#GameExeName}');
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