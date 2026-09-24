# installer/ — การสร้างตัวติดตั้ง Clannad Thai Patch

เอกสารนี้สำหรับ **คนที่สร้างตัวติดตั้ง** ไม่ใช่สำหรับผู้เล่น
ถ้าคุณเป็นผู้เล่นที่ต้องการติดตั้งแพตช์ ให้ดู [`../docs/INSTALL_THAI.txt`](../docs/INSTALL_THAI.txt)

*(English version below — [jump](#english))*

ไฟล์สคริปต์: `ClannadTHPatch.iss` · เวอร์ชันปัจจุบัน: **V10.1**

---

## 1. สิ่งที่ต้องมี

- [Inno Setup 6](https://jrsoftware.org/isdl.php) (ฟรี)
- พื้นที่ว่างบนดิสก์ประมาณ **2 GB** (ไฟล์ต้นทาง 780 MB บวกตัวติดตั้งที่ได้)

## 2. โครงสร้างไฟล์ก่อน compile

ไฟล์ `.iss` อ่านทุกอย่างจากโฟลเดอร์เดียวกับตัวมันเอง

```
installer/
  ClannadTHPatch.iss          ← สคริปต์ (อยู่ใน git)
  License.txt                 ← ข้อตกลงที่แสดงตอนติดตั้ง (อยู่ใน git)
  PatchConfig.ini             ← ค่าตั้งต้นที่ dsound.dll อ่าน (อยู่ใน git)
  README.md                   ← ไฟล์นี้ (อยู่ใน git)
  Images/
    InstallerIcon.ico         ← ไอคอนของ .exe (อยู่ใน git)
    CLANNAD-LOGO-2.bmp        ← ภาพใหญ่ฝั่งซ้าย 164×314 (อยู่ใน git)
    WizardSmallImage.bmp      ← โลโก้เล็กมุมขวาบน 55×58 (อยู่ใน git)

  dsound.dll                  ← ✱ ต้องเตรียมเอง
  thai_pua_mapping.json       ← ✱ ต้องเตรียมเอง
  vn/
    data/
      Seen.txt                ← ✱
      Gameexe.ini             ← ✱
      g00/                    ← ✱ ภาพแปลไทย 407 ไฟล์ ~766 MB
    Font/
      DFRule71.ttf            ← ✱
  Output/                     ← ✱ ผลลัพธ์ สร้างเองโดย Inno Setup
```

✱ = `.gitignore` กันไว้ เพราะเป็นไฟล์ผลลัพธ์หรือไฟล์ขนาดใหญ่ ต้องเตรียมมาวางเองก่อน compile ทุกครั้ง

> ⚠️ `PatchConfig.ini` เคยถูกลบออกจาก git เพราะดูเหมือนไฟล์ทิ้งได้ ผลคือทั้งการ build ในเครื่องและ release workflow บน GitHub พังทั้งคู่ ไฟล์นี้ต้องอยู่ใน git เสมอ

## 3. เตรียมไฟล์ที่มีเครื่องหมาย ✱

### 3.1 ไฟล์แพตช์หลัก

**ทางที่ 1 — ใช้ของที่ GitHub build ให้ (แนะนำ เพราะตรงกับที่ปล่อยจริง)**

ดาวน์โหลด zip จากหน้า Releases แล้วแตกออกมา จะได้ `vn/data/`, `vn/Font/`, `dsound.dll`, `PatchConfig.ini`, `thai_pua_mapping.json` พร้อมใช้ วางลงในโฟลเดอร์ `installer/` ได้เลย

**ทางที่ 2 — build เองในเครื่อง**

```bash
cd Rust-Tool
cargo build --release
cp target/release/clannad-thai-tool-rs.exe ../
cd ..
./clannad-thai-tool-rs.exe --github
```

แล้วคัดลอกตามนี้

| จาก | ไปที่ |
|---|---|
| `Seen.txt` | `installer/vn/data/Seen.txt` |
| `Gameexe.ini` | `installer/vn/data/Gameexe.ini` |
| `DFRule71.ttf` | `installer/vn/Font/DFRule71.ttf` |
| `Dsound-dll/dsound_new.dll` | `installer/dsound.dll` *(เปลี่ยนชื่อด้วย)* |
| `Rust-Tool/thai_pua_mapping.json` | `installer/thai_pua_mapping.json` |

### 3.2 ภาพแปลไทย (`vn/data/g00/`)

ชุดนี้ไม่อยู่ใน git เพราะมีขนาด 766 MB คัดลอกมาจากที่เก็บของคุณเอง หรือจากโฟลเดอร์เกมที่ติดตั้งแพตช์ไว้แล้ว

```
<โฟลเดอร์เกม>/vn/data/g00/  →  installer/vn/data/g00/
```

## 4. วิธี compile

```
"C:\Program Files (x86)\Inno Setup 6\ISCC.exe" ClannadTHPatch.iss
```

หรือเปิด `ClannadTHPatch.iss` ด้วย Inno Setup Compiler แล้วกด **F9**

ผลลัพธ์: `installer/Output/ClannadTHPatch_V10.1_Setup.exe` (~40 MB)

ใช้การบีบอัดแบบ `lzma2/max` กับ `SolidCompression` การ compile ครั้งหนึ่งใช้เวลาประมาณ **1 นาที**

> ⚠️ **Inno Setup ไม่ build ซ้ำให้เอง** ถ้าคุณ build `Seen.txt` หรือฟอนต์ใหม่ ต้อง compile `.iss` ใหม่ด้วย ไม่งั้นตัวติดตั้งจะยังแจกของเก่า เทียบเวลาแก้ไขของ `Output/*.exe` กับไฟล์ทุกไฟล์ใน payload ก่อนปล่อยเสมอ

## 5. เปลี่ยนเลขเวอร์ชัน

แก้สองบรรทัดนี้ใน `ClannadTHPatch.iss`

```
#define MyAppVersion "10.1"
VersionInfoVersion=10.1.0.0
```

`MyAppVersion` ถูกนำไปใช้ต่อทั้งชื่อไฟล์ผลลัพธ์ ข้อความหน้า Welcome และหน้า Finished โดยอัตโนมัติ
ส่วน `VersionInfoVersion` ต้องเป็นรูปแบบสี่ท่อน `x.x.x.x` เพราะ Windows เอาไปแสดงในหน้า Properties ของ `.exe`

(ควรแก้คอมเมนต์บนสุดของไฟล์ให้ตรงกันด้วย)

## 6. ตัวติดตั้งทำอะไรบ้าง

- หาโฟลเดอร์เกมเองจาก Steam registry (App ID **324160**) ถ้าหาไม่เจอจะเดาตำแหน่งมาตรฐานให้ และกด Browse เองได้
- ตรวจว่าโฟลเดอร์ที่เลือกมี `SiglusEngine_Steam.exe` จริง ถ้าไม่มีจะไม่ยอมให้กดถัดไป
- คัดลอกลงโฟลเดอร์เกม 4 รายการ

  ```
  vn/                    (ทั้งโฟลเดอร์)
  dsound.dll
  thai_pua_mapping.json
  PatchConfig.ini
  ```

- ถอนการติดตั้งได้ตามปกติ

ทั้งสี่รายการเป็นไฟล์ใหม่ทั้งหมด เกมต้นฉบับไม่มีไฟล์ชื่อเหล่านี้ จึงไม่มีการเขียนทับไฟล์เกมเดิม

## 7. ปัญหาที่พบบ่อย

| อาการ | สาเหตุ |
|---|---|
| `Cannot open file ... vn\*` | ยังเตรียมโฟลเดอร์ `vn` ตามข้อ 3 ไม่ครบ |
| `Cannot open file ... PatchConfig.ini` | ไฟล์หายไปจาก repo — ดูคำเตือนข้อ 2 |
| `Cannot open file ... Images\InstallerIcon.ico` | compile จากโฟลเดอร์ผิด ต้อง compile จากโฟลเดอร์ที่ `.iss` อยู่ |
| ติดตั้งแล้วตัวอักษรในเกมเล็กผิดปกติ | ขาด `vn/data/Gameexe.ini` ไฟล์นี้เก็บค่าขนาดและระยะห่างตัวอักษรที่ต้องใช้คู่กับฟอนต์ ถ้าขาดจะเล็กกว่าที่ควรราว 27% |
| ตัวอักษรขึ้นเป็นกรอบสี่เหลี่ยมว่าง | ขาด `vn/Font/DFRule71.ttf` หรือ `dsound.dll` |
| ติดตั้งแล้วยังเป็นเนื้อหาเก่า | ลืม compile `.iss` ใหม่หลัง build — ดูคำเตือนข้อ 4 |

---

<a name="english"></a>

# installer/ — Building the Clannad Thai Patch setup

This document is for **whoever builds the installer**, not for players. Players should read [`../docs/INSTALL_THAI.txt`](../docs/INSTALL_THAI.txt).

Script: `ClannadTHPatch.iss` · Current version: **V10.1**

## 1. Requirements

- [Inno Setup 6](https://jrsoftware.org/isdl.php) (free)
- About **2 GB** of free disk space (780 MB of sources plus the setup it produces)

## 2. Layout before compiling

The `.iss` reads everything relative to its own folder. Files marked ✱ are gitignored build outputs or bulk assets and must be staged by hand before every compile — see the tree in the Thai section above.

> ⚠️ `PatchConfig.ini` was once deleted from git because it looked disposable. That broke both the local installer build and the GitHub release workflow, which reads it behind a required-file gate. It must stay tracked.

## 3. Staging the ✱ files

**Option 1 — use what GitHub built** (recommended; it is exactly what ships). Download the release zip, unpack it, and drop `vn/`, `dsound.dll`, `PatchConfig.ini` and `thai_pua_mapping.json` into `installer/`.

**Option 2 — build locally:**

```bash
cd Rust-Tool && cargo build --release && cp target/release/clannad-thai-tool-rs.exe ../ && cd ..
./clannad-thai-tool-rs.exe --github
```

then copy `Seen.txt` → `installer/vn/data/`, `Gameexe.ini` → `installer/vn/data/`, `DFRule71.ttf` → `installer/vn/Font/`, `Dsound-dll/dsound_new.dll` → `installer/dsound.dll` (renamed), and `Rust-Tool/thai_pua_mapping.json` → `installer/`.

The translated artwork in `vn/data/g00/` (407 files, ~766 MB) is not in git. Copy it from your own store, or from a game folder that already has the patch installed.

## 4. Compiling

```
"C:\Program Files (x86)\Inno Setup 6\ISCC.exe" ClannadTHPatch.iss
```

or open the script in Inno Setup Compiler and press **F9**. The result is `installer/Output/ClannadTHPatch_V10.1_Setup.exe`, about 40 MB, and takes roughly a minute at `lzma2/max` with solid compression.

> ⚠️ **Inno Setup does not rebuild itself.** If you rebuild `Seen.txt` or the font, recompile the `.iss` too, or the setup will still ship the old payload. Compare the mtime of `Output/*.exe` against every payload file before releasing.

## 5. Changing the version

Edit two lines in `ClannadTHPatch.iss`:

```
#define MyAppVersion "10.1"
VersionInfoVersion=10.1.0.0
```

`MyAppVersion` feeds the output filename and the Welcome and Finished pages. `VersionInfoVersion` must be the four-part `x.x.x.x` form — Windows shows it on the `.exe`'s Properties tab.

## 6. What the installer does

- Finds the game folder from the Steam registry (App ID **324160**), falls back to the standard location, and lets the user Browse
- Refuses to continue unless the chosen folder really contains `SiglusEngine_Steam.exe`
- Copies four things in: the whole `vn/` folder, `dsound.dll`, `thai_pua_mapping.json` and `PatchConfig.ini`
- Uninstalls cleanly

All four are new files. The stock game has nothing by those names, so no original file is ever overwritten.

## 7. Troubleshooting

| Symptom | Cause |
|---|---|
| `Cannot open file ... vn\*` | The `vn` tree is not fully staged (section 3) |
| `Cannot open file ... PatchConfig.ini` | The file is missing from the repo — see the warning in section 2 |
| `Cannot open file ... Images\InstallerIcon.ico` | Compiling from the wrong directory; compile from the folder holding the `.iss` |
| Text in-game is far too small | `vn/data/Gameexe.ini` is missing. It carries the glyph size and spacing the font needs; without it text renders about 27% too small |
| Text shows as empty boxes | `vn/Font/DFRule71.ttf` or `dsound.dll` is missing |
| Installed patch shows old content | The `.iss` was not recompiled after the build — see the warning in section 4 |

---

The Thai font is built from **Sainaka Bold** under the SIL Open Font License 1.1. See [`../Rust-Tool/FONT-LICENSE-Sainaka.txt`](../Rust-Tool/FONT-LICENSE-Sainaka.txt).
