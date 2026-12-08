# installer/ — การสร้างตัวติดตั้ง Clannad Thai Patch

เอกสารนี้สำหรับ **คนที่สร้างตัวติดตั้ง** ไม่ใช่สำหรับผู้เล่น
ถ้าคุณเป็นผู้เล่นที่ต้องการติดตั้งแพตช์ ให้ดู [`../docs/INSTALL_THAI.txt`](../docs/INSTALL_THAI.txt)

*(English version below — [jump](#english))*

ไฟล์สคริปต์: `ClannadTHPatch.iss` · เวอร์ชันปัจจุบัน: **V10.7**

---

## 1. สิ่งที่ต้องมี

- [Inno Setup 6 หรือ 7](https://jrsoftware.org/isdl.php) (ฟรี)
- พื้นที่ว่างบนดิสก์ประมาณ **2 GB** (ไฟล์ต้นทาง ~780 MB บวกตัวติดตั้งที่ได้)

## 2. โครงสร้างไฟล์ก่อน compile

เมื่อ compile จากภายใน `Clannad-Experimental-Lab\installer\` สคริปต์จะดึงไฟล์ล่าสุดจาก repo โดยอัตโนมัติ (และ fallback มาใช้ไฟล์ในโฟลเดอร์ `installer/` หากวางแบบ standalone):

```
Clannad-Experimental-Lab/
  Dsound-dll/dsound_new.dll   ← ★ สคริปต์ดึงเป็น dsound.dll อัตโนมัติ (หรือวาง installer/dsound.dll)
  thai_pua_mapping.json       ← ★ สคริปต์ดึงอัตโนมัติ (หรือวาง installer/thai_pua_mapping.json)
  Gameexe.ini                 ← ★ สคริปต์ดึงเป็น vn/data/Gameexe.ini อัตโนมัติ (หรือวางใน installer/vn/data/)
  installer/
    ClannadTHPatch.iss        ← สคริปต์ (อยู่ใน git)
    License.txt               ← ข้อตกลงที่แสดงตอนติดตั้ง (อยู่ใน git)
    PatchConfig.ini           ← ค่าตั้งต้นที่ dsound.dll อ่าน (อยู่ใน git)
    README.md                 ← ไฟล์นี้ (อยู่ใน git)
    Images/
      InstallerIcon.ico       ← ไอคอนของ .exe (อยู่ใน git)
      CLANNAD-LOGO-2.bmp      ← ภาพใหญ่ฝั่งซ้าย 164×314 (อยู่ใน git)
      WizardSmallImage.bmp    ← โลโก้เล็กมุมขวาบน 55×58 (อยู่ใน git)
    vn/
      data/
        Seen.txt              ← ✱ (หรือ ..\Seen.txt)
        g00/                  ← ✱ ภาพแปลไทย 408 ไฟล์ ~766 MB
      Font/
        DFRule71.ttf          ← ✱ (หรือ ..\DFRule71.ttf)
    Output/                   ← ✱ ผลลัพธ์ สร้างเองโดย Inno Setup
```

✱ = `.gitignore` กันไว้ เพราะเป็นไฟล์ผลลัพธ์หรือไฟล์ขนาดใหญ่ ต้องเตรียมมาวางเองก่อน compile ทุกครั้ง

> ⚠️ `PatchConfig.ini` เคยถูกลบออกจาก git เพราะดูเหมือนไฟล์ทิ้งได้ ผลคือทั้งการ build ในเครื่องและ release workflow บน GitHub พังทั้งคู่ ไฟล์นี้ต้องอยู่ใน git เสมอ

## 3. เตรียมไฟล์ที่มีเครื่องหมาย ✱

### 3.1 ไฟล์แพตช์หลัก

**ทางที่ 1 — ใช้ของที่ GitHub build ให้ (แนะนำ เพราะตรงกับที่ปล่อยจริง)**

ดาวน์โหลด zip จากหน้า Releases แล้วแตกออกมา จะได้ `vn/data/`, `vn/Font/`, `dsound.dll`, `PatchConfig.ini`, `thai_pua_mapping.json` พร้อมใช้ วางลงในโฟลเดอร์ `installer/` ได้เลย

**ทางที่ 2 — build เองในเครื่อง**

```powershell
cd Rust-Tool-Standalone
cargo build --release
Copy-Item target\release\clannad-tool-standalone.exe ..\
cd ..
.\clannad-tool-standalone.exe --github
```

แล้วคัดลอก `Seen.txt` → `installer\vn\data\Seen.txt` และ `DFRule71.ttf` → `installer\vn\Font\DFRule71.ttf` (หรือวางไว้ที่ root ก็ได้ ส่วน `Dsound-dll\dsound_new.dll`, `thai_pua_mapping.json` และ `Gameexe.ini` ตัวสคริปต์ `.iss` จะดึงจาก root ของ repo ให้อัตโนมัติอยู่แล้ว; หากต้องการแพ็กแบบ standalone ให้คัดลอกตามตารางนี้):

| จาก | ไปที่ (กรณี standalone) |
|---|---|
| `Seen.txt` | `installer/vn/data/Seen.txt` |
| `Gameexe.ini` | `installer/vn/data/Gameexe.ini` |
| `DFRule71.ttf` | `installer/vn/Font/DFRule71.ttf` |
| `Dsound-dll/dsound_new.dll` | `installer/dsound.dll` *(เปลี่ยนชื่อด้วย)* |
| `thai_pua_mapping.json` | `installer/thai_pua_mapping.json` |

### 3.2 ภาพแปลไทย (`vn/data/g00/`)

ชุดนี้ไม่อยู่ใน git เพราะมีขนาด 766 MB คัดลอกมาจากที่เก็บของคุณเอง หรือจากโฟลเดอร์เกมที่ติดตั้งแพตช์ไว้แล้ว

```
<โฟลเดอร์เกม>/vn/data/g00/  →  installer/vn/data/g00/
```

## 4. วิธี compile

```powershell
# Inno Setup 7
"C:\Program Files\Inno Setup 7\ISCC.exe" installer\ClannadTHPatch.iss

# หรือ Inno Setup 6
"C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\ClannadTHPatch.iss
```

หรือเปิด `ClannadTHPatch.iss` ด้วย Inno Setup Compiler แล้วกด **F9**

ผลลัพธ์: `installer/Output/ClannadTHPatch_V10.7_Setup.exe` (~40 MB)

ใช้การบีบอัดแบบ `lzma2/max` กับ `SolidCompression` การ compile ครั้งหนึ่งใช้เวลาประมาณ **1 นาที**

> ⚠️ **Inno Setup ไม่ build ซ้ำให้เอง** ถ้าคุณ build `Seen.txt` หรือฟอนต์ใหม่ ต้อง compile `.iss` ใหม่ด้วย ไม่งั้นตัวติดตั้งจะยังแจกของเก่า เทียบเวลาแก้ไขของ `Output/*.exe` กับไฟล์ทุกไฟล์ใน payload ก่อนปล่อยเสมอ

## 5. เปลี่ยนเลขเวอร์ชัน

แก้สองบรรทัดนี้ใน `ClannadTHPatch.iss`

```
#define MyAppVersion "10.7"
#define MyAppVersionFull "10.7.0.0"
```

`MyAppVersion` ถูกนำไปใช้ต่อทั้งชื่อไฟล์ผลลัพธ์ ข้อความหน้า Welcome, หน้า Finished และชื่อใน Uninstall โดยอัตโนมัติ
ส่วน `MyAppVersionFull` ใช้กับ `VersionInfoVersion` / `VersionInfoProductVersion` ซึ่งต้องเป็นรูปแบบสี่ท่อน `x.x.x.x` สำหรับหน้า Properties ของ `.exe` บน Windows

(ควรแก้คอมเมนต์บนสุดของไฟล์ให้ตรงกันด้วย)

## 6. ตัวติดตั้งทำอะไรบ้าง

- หาโฟลเดอร์เกมอัตโนมัติจาก Windows Uninstall key (`Steam App 324160`), Steam Registry และ `libraryfolders.vdf` (รองรับเกมที่ติดตั้งในไดรฟ์/Steam Library อื่น) หากไม่พบจะเดาตำแหน่งมาตรฐานใน Program Files (x86) และกด Browse เองได้
- ตรวจสอบว่าเกม `SiglusEngine_Steam.exe` เปิดค้างอยู่หรือไม่ผ่าน `CloseApplications` ก่อนเขียน `dsound.dll`
- ตรวจว่าโฟลเดอร์ที่เลือกมี `SiglusEngine_Steam.exe` จริง ถ้าไม่มีจะไม่ยอมให้กดถัดไป
- คัดลอกลงโฟลเดอร์เกม 4 รายการ

  ```
  vn/                    (ทั้งโฟลเดอร์ ยกเว้น Source-code/ และไฟล์ *.bak/*.log)
  dsound.dll
  thai_pua_mapping.json
  PatchConfig.ini
  ```

- ถอนการติดตั้งได้ตามปกติ พร้อมลบ `ThaiPatch_debug.log` (ถ้าเคยเปิด log ไว้) โดยไม่แตะไฟล์เกมหรือเซฟ

ทั้งสี่รายการเป็นไฟล์ใหม่ทั้งหมด เกมต้นฉบับไม่มีไฟล์ชื่อเหล่านี้ จึงไม่มีการเขียนทับไฟล์เกมเดิม

## 7. ปัญหาที่พบบ่อย

| อาการ | สาเหตุ |
|---|---|
| `Cannot open file ... vn\*` | ยังเตรียมโฟลเดอร์ `vn` ตามข้อ 3 ไม่ครบ |
| `Missing dsound.dll` / `Missing thai_pua_mapping.json` / `Missing Gameexe.ini` | ไม่พบไฟล์ทั้งใน repo root (`..\`) และใน `installer\` |
| `Cannot open file ... PatchConfig.ini` | ไฟล์หายไปจาก repo — ดูคำเตือนข้อ 2 |
| `Cannot open file ... Images\InstallerIcon.ico` | ไฟล์ใน `installer\Images\` ไม่ครบ |
| ติดตั้งแล้วตัวอักษรในเกมเล็กผิดปกติ | ขาด `vn/data/Gameexe.ini` ไฟล์นี้เก็บค่าขนาดและระยะห่างตัวอักษรที่ต้องใช้คู่กับฟอนต์ ถ้าขาดจะเล็กกว่าที่ควรราว 27% |
| ตัวอักษรขึ้นเป็นกรอบสี่เหลี่ยมว่าง | ขาด `vn/Font/DFRule71.ttf` หรือ `dsound.dll` |
| ติดตั้งแล้วยังเป็นเนื้อหาเก่า | ลืม compile `.iss` ใหม่หลัง build — ดูคำเตือนข้อ 4 |

---

<a name="english"></a>

# installer/ — Building the Clannad Thai Patch setup

This document is for **whoever builds the installer**, not for players. Players should read [`../docs/INSTALL_THAI.txt`](../docs/INSTALL_THAI.txt).

Script: `ClannadTHPatch.iss` · Current version: **V10.7**

## 1. Requirements

- [Inno Setup 6 or 7](https://jrsoftware.org/isdl.php) (free)
- About **2 GB** of free disk space (~780 MB of sources plus the setup it produces)

## 2. Layout before compiling

When compiled inside `Clannad-Experimental-Lab/installer/`, the script automatically resolves `..\Dsound-dll\dsound_new.dll`, `..\thai_pua_mapping.json`, and `..\Gameexe.ini` from the repository root (and falls back to local copies in `installer/` for standalone staging). Bulk/generated outputs (`Seen.txt`, `DFRule71.ttf`, `vn/data/g00/`) must still be present — see the tree in the Thai section above.

> ⚠️ `PatchConfig.ini` was once deleted from git because it looked disposable. That broke both the local installer build and the GitHub release workflow, which reads it behind a required-file gate. It must stay tracked.

## 3. Staging the ✱ files

**Option 1 — use what GitHub built** (recommended; it is exactly what ships). Download the release zip, unpack it, and drop `vn/`, `dsound.dll`, `PatchConfig.ini` and `thai_pua_mapping.json` into `installer/`.

**Option 2 — build locally:**

```powershell
cd Rust-Tool-Standalone
cargo build --release
Copy-Item target\release\clannad-tool-standalone.exe ..\
cd ..
.\clannad-tool-standalone.exe --github
```

`ClannadTHPatch.iss` resolves `..\Dsound-dll\dsound_new.dll`, `..\thai_pua_mapping.json`, `..\Gameexe.ini`, `vn/data/Seen.txt` (or `..\Seen.txt`), and `vn/Font/DFRule71.ttf` (or `..\DFRule71.ttf`) automatically. If staging standalone inside `installer/`, copy `Seen.txt` → `installer/vn/data/`, `Gameexe.ini` → `installer/vn/data/`, `DFRule71.ttf` → `installer/vn/Font/`, `Dsound-dll/dsound_new.dll` → `installer/dsound.dll` (renamed), and `thai_pua_mapping.json` → `installer/`.

The translated artwork in `vn/data/g00/` (408 files, ~766 MB) is not in git. Copy it from your own store, or from a game folder that already has the patch installed.

## 4. Compiling

```powershell
# Inno Setup 7
"C:\Program Files\Inno Setup 7\ISCC.exe" installer\ClannadTHPatch.iss

# Or Inno Setup 6
"C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\ClannadTHPatch.iss
```

or open the script in Inno Setup Compiler and press **F9**. The result is `installer/Output/ClannadTHPatch_V10.7_Setup.exe`, about 40 MB, and takes roughly a minute at `lzma2/max` with solid compression.

> ⚠️ **Inno Setup does not rebuild itself.** If you rebuild `Seen.txt` or the font, recompile the `.iss` too, or the setup will still ship the old payload. Compare the mtime of `Output/*.exe` against every payload file before releasing.

## 5. Changing the version

Edit these two lines in `ClannadTHPatch.iss`:

```
#define MyAppVersion "10.7"
#define MyAppVersionFull "10.7.0.0"
```

`MyAppVersion` feeds the output filename, Welcome/Finished pages, and uninstall display name. `MyAppVersionFull` feeds `VersionInfoVersion` / `VersionInfoProductVersion` (must be four-part `x.x.x.x` for the Windows `.exe` Properties tab).

## 6. What the installer does

- Finds the game folder automatically via the Windows Uninstall key (`Steam App 324160`), Steam registry keys, and `libraryfolders.vdf` (supports secondary Steam library drives), falls back to standard 32-bit Program Files, and lets the user Browse
- Checks for a running `SiglusEngine_Steam.exe` (`CloseApplications=yes`) before overwriting `dsound.dll`
- Refuses to continue unless the chosen folder really contains `SiglusEngine_Steam.exe`
- Copies four things in: the `vn/` folder (excluding `Source-code/`, `*.bak`, `*.log`, `clannad_tool_config.json`), `dsound.dll`, `thai_pua_mapping.json`, and `PatchConfig.ini`
- Uninstalls cleanly (and removes `ThaiPatch_debug.log` if created)

All four are new files. The stock game has nothing by those names, so no original file is ever overwritten.

## 7. Troubleshooting

| Symptom | Cause |
|---|---|
| `Cannot open file ... vn\*` | The `vn` tree is not fully staged (section 3) |
| `Missing dsound.dll` / `thai_pua_mapping.json` / `Gameexe.ini` | File missing from both repo root (`..\`) and `installer\` |
| `Cannot open file ... PatchConfig.ini` | The file is missing from the repo — see the warning in section 2 |
| `Cannot open file ... Images\InstallerIcon.ico` | Image assets in `installer/Images/` are missing |
| Text in-game is far too small | `vn/data/Gameexe.ini` is missing. It carries the glyph size and spacing the font needs; without it text renders about 27% too small |
| Text shows as empty boxes | `vn/Font/DFRule71.ttf` or `dsound.dll` is missing |
| Installed patch shows old content | The `.iss` was not recompiled after the build — see the warning in section 4 |

---

The Thai font (`DFRule71.ttf`) is built by merging **FukoFont-Regular.ttf** (`Fonts/FukoFont-Regular.ttf`) with **migmix-1m-regular.ttf** using `clannad-tool-standalone.exe`.
