<div align="center">

# 🌸 CLANNAD Steam HD — Thai Translation & Native Toolchain Lab (v9.7)

[![Rust](https://img.shields.io/badge/Language-Rust%202021-orange.svg)](https://www.rust-lang.org/)
[![Target](https://img.shields.io/badge/Game-CLANNAD%20Steam%20HD-blue.svg)](https://store.steampowered.com/app/324160/CLANNAD/)
[![Engine](https://img.shields.io/badge/Engine-RealLive%20/%20Siglus-green.svg)](https://key.visualarts.gr.jp/)
[![Status](https://img.shields.io/badge/Status-v9.7%20Active%20Translation-brightgreen.svg)]()
[![CI/CD](https://img.shields.io/badge/CI%2FCD-GitHub%20Actions%20Ready-success.svg)]()
[![License](https://img.shields.io/badge/License-MIT-purple.svg)](LICENSE)

*ชุดเครื่องมือประสิทธิภาพสูงภาษา Rust สำหรับการแปล คอมไพล์บทสนทนา ประกอบฟอนต์เวกเตอร์ภาษาไทย และระบบอัตโนมัติสำหรับเกม **CLANNAD (Steam HD Edition)***

[ภาพรวม](#-ภาพรวมของโปรเจกต์) •
[สถิติและความคืบหน้า](#-สถิติและความคืบหน้าการแปล) •
[สถาปัตยกรรมและฟีเจอร์ v9.7](#-สถาปัตยกรรมและฟีเจอร์ใหม่-v97) •
[กฎความปลอดภัยและการจัดการไฟล์](#-กฎความปลอดภัยและการจัดการไฟล์-5-rules) •
[การติดตั้งและการใช้งาน](#-การติดตั้งและการใช้งาน-cli--gui-launcher) •
[ระบบ GitHub Actions CI/CD](#-ระบบ-github-actions-cicd---github) •
[คู่มืองานแปลและการตั้งชื่อตัวละคร](#-คู่มือและมาตรฐานงานแปล) •
[การแก้ไขบั๊กสำคัญ](#-การแก้ไขบั๊กสำคัญ-resolved-issues)

---

</div>

## 📖 ภาพรวมของโปรเจกต์ (Overview)

โปรเจกต์ **Clannad-TH-Patch** ถูกพัฒนาขึ้นเพื่อแก้ปัญหาและยกระดับกระบวนการแปลภาษาไทยสำหรับเกม Visual Novel ในตำนานอย่าง **CLANNAD (Steam HD)** โดยมีหัวใจหลักคือ **`clannad-thai-tool-rs`** ซึ่งเป็นเครื่องมือ CLI / Double-Click GUI Launcher ภาษา Rust ที่ทำงานได้อย่างรวดเร็ว แม่นยำ ปลอดภัยจากปัญหา Bytecode เสียหาย และรองรับการจัดการฟอนต์ TrueType อัตโนมัติ

### 🌟 คุณสมบัติเด่น (Key Features):
* ⚡ **Rust-Powered Native Compilation:** คอมไพล์ไฟล์สคริปต์ `.utf` / `.org` และแพ็กเข้า `Seen.txt` ได้โดยตรงอย่างรวดเร็ว
* 🛡️ **Anti-Corruption Byte-Patching:** ระบบคำนวณ Unique Placeholder ป้องกันการแพตช์ซ้ำซ้อนหรือทับ Opcode คำสั่งของเอนจินเกม (แก้ไขปัญหาเกมค้าง / Text เละ 100%)
* 🔤 **Automated Vector TTF Font Patcher:** ระบบสร้างและประกอบฟอนต์ภาษาไทย PUA (Private Use Area) ครบ **1,157 คลัสเตอร์** ลงใน `DFRule71.ttf` (หรือ `DFRule71-Patch.ttf`) อัตโนมัติด้วย HarfBuzz Vector Pipeline
* 🔒 **System Subroutine Hard Guard:** ระบบคุ้มครองและล็อกไบนารีแอนิเมชันระดับต่ำ เช่น `SEEN0001` (Giant Swing) ไม่ให้ถูกคอมไพเลอร์เขียนทับ
* 🎯 **Smart `vn/` Directory Routing:** ตรวจจับโครงสร้างม็อด `CLANNAD/vn/` อัตโนมัติ ส่งไฟล์ไปยัง `vn/data/Seen.txt` และ `vn/Font/DFRule71.ttf` โดยตรง ไม่รกโฟลเดอร์โปรเจกต์
* 🛡️ **Zero-Pollution Safety Net:** ถือไฟล์ `CLANNAD/Seen.txt` เป็น Read-Only Master Template ห้ามเขียนทับ และไม่สร้างไฟล์ `.bak` ในโฟลเดอร์เกม
* 🤖 **GitHub Actions CI/CD Workflow Ready:** คำสั่ง `--github` สำหรับการบิลด์อัตโนมัติบน Cloud Pipeline โดยไม่ต้องพึ่งพาโฟลเดอร์เกมในเครื่อง
* 🎨 **Interactive Color Menu:** รองรับการดับเบิลคลิกเปิดไฟล์ `.exe` พร้อมระบบสี ANSI Highlight สดใสเข้าใจง่าย

---

## 📊 สถิติและความคืบหน้าการแปล (Translation Progress)

| หมวดหมู่ | จำนวนที่ทำเสร็จ | จำนวนทั้งหมดในเกม | สัดส่วนความคืบหน้า |
| :--- | :---: | :---: | :---: |
| 📁 **จำนวนไฟล์ฉาก (Scenes)** | **17** ฉากเสร็จสมบูรณ์ *(+1 ฉากเตรียมการ)* | 199 ฉาก | **8.54%** |
| 📝 **บทสนทนาภาษาไทย (Dialogue Lines)** | **5,372** บรรทัด | ~106,200 บรรทัด | **5.06%** |
| 🔤 **คลัสเตอร์ตัวอักษร PUA ในฟอนต์** | **1,157** คลัสเตอร์ | ครอบคลุมทั้งเกม | **100%** |

### 📜 รายชื่อฉากที่พร้อมใช้งานในเวอร์ชันนี้ (17 Scenes):
<details>
<summary><b>คลิกเพื่อดูรายชื่อฉากทั้งหมด</b></summary>

| Scene ID | จำนวนบรรทัด | รายละเอียดเนื้อหา / รูท |
| :--- | :---: | :--- |
| `SEEN0414` | 279 | รูทหลักโรงเรียน / นางิสะ (14 เมษายน — พบกันครั้งแรกที่เนินเขาซากุระ) |
| `SEEN0415` | 942 | รูทหลักโรงเรียน / นางิสะ (15 เมษายน) |
| `SEEN0416` | 773 | รูทหลักโรงเรียน / นางิสะ (16 เมษายน — มุกมาเจสติก 12 & แผนไถเงิน 10 เยน) |
| `SEEN0417` | 635 | รูทหลักโรงเรียน / นางิสะ (17 เมษายน) |
| `SEEN0420` | 81 | รูทหลักโรงเรียน / นางิสะ (20 เมษายน) |
| `SEEN1002` | 78 | แกล้งฟูโกะ #2 (มุกน้ำผลไม้ / ห้องน้ำชาย) |
| `SEEN1008` | 84 | แกล้งฟูโกะ #3 (มุกสลับแก้มสุโนะฮาระ) |
| `SEEN1417` | 141 | รูทฟูโกะ (พบกันที่ทางเดิน + ได้รับปลาดาวแกะสลัก) |
| `SEEN1422` | 75 | รูทฟูโกะ (บทสนทนาเรื่องการแกะสลักไม้) |
| `SEEN1512` | 70 | รูทฟูโกะ (โทรประสานงานเรื่องสถานที่แต่งงานคุณโคโกะ) |
| `SEEN2416` | 335 | รูทฟุจิบายาชิ (เคียว & เรียว) |
| `SEEN2417` | 345 | รูทฟุจิบายาชิ (ฉากดูดวงไพ่และอาหารกลางวัน) |
| `SEEN3416` | 274 | รูทฟุจิบายาชิ (16 เมษายน — วีรกรรมยายแก่เก็บเหรียญ 500 เยน & สายตาสงสารของเคียว) |
| `SEEN3504` | 89 | รูทฟุจิบายาชิ (โทโมยะไปซื้อจี้อัญมณีให้แฟนที่ย่านการค้า) |
| `SEEN4800` | 45 | รูทโคโตมิ (ช่วงงานฉลอง) |
| `SEEN5419` | 52 | รูทโทโมโยะ |
| `SEEN6416` | 602 | รูทนางิสะ (ฉากมื้อค่ำร้านเบเกอรี่ฟุรุคาวะ & มุกตั้งชื่อขนมปังของอากิโอะ) |

</details>

---

## 🛠️ สถาปัตยกรรมและฟีเจอร์ใหม่ (v9.7)

```mermaid
graph TD
    A[UTF/decompiled_go/SEENxxxx.utf] -->|1. Segment & Decompose Sara Am| B[clannad-thai-tool-rs]
    M[thai_pua_mapping.json 1,157 Clusters] -->|PUA UTF-16 Mapping| B
    B -->|2. Auto-Sync Mapping| S[CLANNAD/thai_pua_mapping.json for dsound.dll]
    B -->|3. Generate Temp Shift-JIS & Anti-Collision Placeholders| C[rlc2026.exe]
    C -->|4. Compile Bytecode| D[Temporary TXT.rl]
    D -->|5. Safe Byte-Patch Gaiji 0x8140..0xFCFC| E[Byte-Patched Clean TXT]
    E -->|6. Pack into Archive| F[kprl16.exe]
    F -->|7. Direct Smart Routing| G[CLANNAD/vn/data/Seen.txt]
    H[migmix-1m-regular.ttf + tahoma.ttf] -->|8. Vector Glyph Patcher| I[CLANNAD/vn/Font/DFRule71.ttf]
```

### 1. ระบบควบคุมความปลอดภัยและการจัดการไฟล์ (5 Core Safety Rules)
1. **Rule 1 — Zero Pollution:** ไม่สร้างไฟล์ขยะ `.bak` ในโฟลเดอร์เกม โดยย้ายไปเก็บที่ `%TEMP%\clannad_seen_backups\`
2. **Rule 2 — Immutable Master:** ถือไฟล์ `CLANNAD/Seen.txt` เป็นแม่แบบอ่านอย่างเดียว (Read-Only) เสมอ และล็อกห้ามเขียนทับเด็ดขาด
3. **Rule 3 — Protected Game Root:** ห้ามวางไฟล์ฟอนต์ `DFRule71.ttf` หรือ `migmix-1m-regular.ttf` ใน Root ของเกม ป้องกันความสับสนของเอนจิน
4. **Rule 4 — Mapping Synchronization:** ซิงก์ `thai_pua_mapping.json` เข้าโฟลเดอร์เกมอัตโนมัติเพื่อให้ `dsound.dll` นำไปแปลงตัวอักษร Real-time
5. **Rule 5 — Smart `vn/` Routing:** เมื่อตรวจพบโฟลเดอร์ `CLANNAD/vn/` จะส่งไฟล์ไปยัง `vn/data/Seen.txt` และ `vn/Font/DFRule71.ttf` โดยตรง

---

## 🚀 การติดตั้งและการใช้งาน (CLI & GUI Launcher)

### 1. การดับเบิลคลิกเปิดใช้งาน (Interactive Menu)
สามารถดับเบิลคลิกที่ไฟล์ **`clannad-thai-tool-rs.exe`** ได้โดยตรง เพื่อเข้าสู่หน้าจอเมนูควบคุม:
```text
========================================
 CLANNAD Thai Patch Tool - Interactive Menu
========================================
  1) Compile ALL Thai scenes (compile-all)
  2) Compile ONE scene
  3) Update / patch the Thai font
  4) Full Rebuild (Update Font + Compile All)
  5) Check mapping coverage (stats)
  6) Encode text (Thai -> PUA)
  7) Decode text (PUA -> Thai)
  8) Show file-handling rules
  9) Exit
Select option (1-9):
```

---

### 2. คำสั่งหลักผ่าน Command Line (CLI Commands)

#### 🌐 คอมไพล์ทุกฉากภาษาไทย (Compile All)
```powershell
.\clannad-thai-tool-rs.exe compile-all
```
*(ระบบจะรีเซ็ตฐาน `Seen.txt` จากแม่แบบ Original และสแกนคลัสเตอร์อัตโนมัติ)*

#### 🎮 คอมไพล์เฉพาะฉากที่ระบุ (Compile Scene)
```powershell
.\clannad-thai-tool-rs.exe compile SEEN6416
```

#### 🔤 สร้างและอัปเดตฟอนต์ภาษาไทย (Update Font)
```powershell
.\clannad-thai-tool-rs.exe update-font --font-in "Rust-Tool/migmix-1m-regular.ttf" --thai-font "C:/Windows/Fonts/tahoma.ttf"
```

---

## 🤖 ระบบ GitHub Actions CI/CD (`--github`)

เพื่อรองรับการบิลด์แพตช์อัตโนมัติบน GitHub Actions Workflow โดยไม่ต้องติดตั้งเกมลงใน Runner Server ตัวแอปมีโหมด **`--github`**:
```powershell
.\clannad-thai-tool-rs.exe --github
```
### การทำงานของโหมด `--github`:
1. ตรวจสอบไฟล์ `Seen.txt`, `DFRule71.ttf` (หรือ `migmix-1m-regular.ttf`), `thai_pua_mapping.json` และเครื่องมือคอมไพเลอร์ในโฟลเดอร์โปรเจกต์
2. ทำการสร้างฟอนต์แพตช์ `DFRule71-Patch.ttf` (1,157 คลัสเตอร์ PUA)
3. ทำการคอมไพล์ทุกฉากภาษาไทยลงใน `Seen.txt`
4. ทำการ Verify ความสมบูรณ์ของ Container และส่งคืน Exit Code `0` หากสำเร็จ หรือ `1` หากมีข้อผิดพลาด

ตัวอย่าง GitHub Actions Workflow Step:
```yaml
- name: Build Clannad Thai Patch Artifacts
  run: |
    cargo build --release --manifest-path Rust-Tool/Cargo.toml
    cp Rust-Tool/target/release/clannad-thai-tool-rs.exe ./
    ./clannad-thai-tool-rs.exe --github
```

---

## 📝 คู่มือและมาตรฐานงานแปล (Translation Guidelines)

### การจัดการแท็กแทรกชื่อตัวละครแบบไดนามิก (Player Name Subroutines)
ในฉากที่มีการแทรกชื่อตัวเอก เช่น `SEEN6416` (ฉากตั้งชื่อขนมปัง) เอนจินจะเรียกใช้ `farcall (9820, 41)` เพื่อดึงชื่อผู้เล่นมาแทรกระหว่างบรรทัด:
```text
<0358> \{早苗}ว่าแต่... น้ายังไม่เคยถามชื่อของเธอเลยนะจ๊ะ
<0359> \{古河}เขาชื่อคุณ 
<0360> ค่ะ 
<0361> \ 
<0362> ค่ะ
<0363> \{秋生}เหอะ ชื่อจืดชืดเป็นบ้า
<0364> \{秋生}เปลี่ยนชื่อเป็น 
<0365> \ กาแล็กซี่ ดีกว่า ฟังดูยิ่งใหญ่ระดับจักรวาลเลยใช่มั้ยล่ะ?
```
> **ข้อควรระวัง:** ห้ามรวมบรรทัดที่มีการเว้นวรรคชื่อเข้าด้วยกันเป็นบรรทัดเดียว เพราะจะทำให้ RealLive VM อ่าน Pointer ผิดตำแหน่งและเกิดบั๊กตัวอักษร `"i"` หรือเกมค้าง

---

## 🐛 การแก้ไขบั๊กสำคัญ (Resolved Issues)

1. **บั๊กตัวอักษร `"i"` และเกมค้างในฉากตั้งชื่อ (SEEN6416 Name Interpolation Bug):**
   * **สาเหตุ:** การแปลรวมบรรทัดชื่อและการอ่าน Pointer 4-byte ในเอนจิน Shift-JIS
   * **การแก้ไข:** ปรับโครงสร้าง 661 บรรทัดของ `SEEN6416.utf` ให้ตรงกับ Steam Edition 1 ต่อ 1 และคงตำแหน่ง Tag ผู้พูดและช่องว่างของชื่อไว้อย่างสมบูรณ์
2. **บั๊กไฟล์ขยะ `.bak` ตกค้างในโฟลเดอร์เกม:**
   * ลบการสร้างไฟล์ `.pristine-original.bak` ในโฟลเดอร์เกม และใช้แม่แบบ `CLANNAD/Seen.txt` เป็น Reference โดยตรง
3. **บั๊กตัวอักษร `&` และ HTML Entity Leak:**
   * สแกนและเพิ่มคลัสเตอร์ PUA ครบ 1,157 คลัสเตอร์ พร้อมระบบกรองเครื่องหมายวรรคตอนอัตโนมัติ
4. **บั๊กแอนิเมชัน Giant Swing ค้าง (`SEEN0001`):**
   * ล็อกไบนารีระบบ 9,920 ไบต์แท้ ไม่ให้คอมไพเลอร์ภายนอกเขียนทับ

---

## 🤝 ร่วมสนับสนุนและเครดิต (Credits & Acknowledgments)

* **Original Game:** [VisualArts / Key](https://key.visualarts.gr.jp/)
* **Engine Tools:** `rldev-go` / `kprl` / `rlc` by Haeleth & contributors
* **Thai Localization & Native Toolchain:** Clannad Thai Translation Team & Focal-Studio

---

<div align="center">
<i>"คุณชอบโรงเรียนนี้ไหมคะ ..."</i> 🌸
</div>
