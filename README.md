<div align="center">

# 🌸 CLANNAD Steam HD — Thai Translation & Toolchain Lab

[![Rust](https://img.shields.io/badge/Language-Rust%202021-orange.svg)](https://www.rust-lang.org/)
[![Target](https://img.shields.io/badge/Game-CLANNAD%20Steam%20HD-blue.svg)](https://store.steampowered.com/app/324160/CLANNAD/)
[![Engine](https://img.shields.io/badge/Engine-RealLive%20/%20Siglus-green.svg)](https://key.visualarts.gr.jp/)
[![Status](https://img.shields.io/badge/Status-Active%20Translation-brightgreen.svg)]()
[![License](https://img.shields.io/badge/License-MIT-purple.svg)](LICENSE)

*ชุดเครื่องมือประสิทธิภาพสูงภาษา Rust สำหรับการแปล คอมไพล์บทสนทนา และจัดการฟอนต์ภาษาไทยสำหรับเกม **CLANNAD (Steam HD Edition)***

[ภาพรวม](#-ภาพรวมของโปรเจกต์) •
[สถิติและความคืบหน้า](#-สถิติและความคืบหน้าการแปล) •
[สถาปัตยกรรมและฟีเจอร์ใหม่](#-สถาปัตยกรรมและฟีเจอร์ใหม่-latest-innovations) •
[โครงสร้างโปรเจกต์](#-โครงสร้างโปรเจกต์) •
[การติดตั้งและการใช้งาน](#-การติดตั้งและการใช้งาน-cli) •
[คู่มืองานแปล](#-คู่มือและมาตรฐานงานแปล) •
[การแก้ไขบั๊กสำคัญ](#-การแก้ไขบั๊กสำคัญ-resolved-issues)

---

</div>

## 📖 ภาพรวมของโปรเจกต์ (Overview)

โปรเจกต์ **Clannad-Experimental-Lab** ถูกพัฒนาขึ้นเพื่อแก้ปัญหาและยกระดับกระบวนการแปลภาษาไทยสำหรับเกม Visual Novel ในตำนานอย่าง **CLANNAD (Steam HD)** โดยมีหัวใจหลักคือ **`clannad-thai-tool-rs`** ซึ่งเป็นเครื่องมือ CLI ภาษา Rust ที่ทำงานได้อย่างรวดเร็ว แม่นยำ ปลอดภัยจากปัญหา Bytecode เสียหาย และรองรับการจัดการฟอนต์ TrueType อัตโนมัติ

### 🌟 คุณสมบัติเด่น (Key Features):
* ⚡ **Rust-Powered Compilation:** คอมไพล์ไฟล์สคริปต์ `.utf` / `.org` และแพ็กเข้า `Seen.txt` ได้โดยตรงอย่างรวดเร็ว
* 🛡️ **Anti-Corruption Byte-Patching:** ระบบคำนวณ Placeholder ป้องกันการแพตช์ซ้ำซ้อนหรือทับ Opcode คำสั่งของเอนจินเกม (แก้ไขปัญหาเกมค้าง / Text เละ 100%)
* 🚫 **Anti-HTML Entity Leakage Guard:** ระบบกรองรหัส `&#...;` และแปลงเครื่องหมายวรรคตอนอัตโนมัติ (ป้องกันบั๊กตัวอักษร `&` ทำเกมค้าง)
* 🔤 **Automated TTF Font Patcher:** ระบบสร้างและประกอบฟอนต์ภาษาไทย PUA (Private Use Area) ครบ **1,085 คลัสเตอร์** ลงใน `DFRule71-Patch.ttf` อัตโนมัติ
* 🔒 **System Subroutine Hard Guard:** ระบบคุ้มครองและล็อกไบนารีแอนิเมชันระดับต่ำ เช่น `SEEN0001` (Giant Swing) ไม่ให้ถูกคอมไพเลอร์เขียนทับ
* 🔄 **Auto Steam Sync:** ตรวจจับตำแหน่งติดตั้งเกมบน Steam อัตโนมัติ พร้อมซิงก์ไฟล์ `Seen.txt` และฟอนต์เข้าโฟลเดอร์เกมและ `vn/` พร้อมกัน
* 📦 **Dual Workspace Sync:** ซิงก์โค้ดและไบนารีให้ตรงกัน 100% ระหว่างโฟลเดอร์ Root และ `Rust-Tool/`

---

## 📊 สถิติและความคืบหน้าการแปล (Translation Progress)

> *ข้อมูลอัปเดต ณ วันที่ 20 สิงหาคม 2026*

| หมวดหมู่ | จำนวนที่ทำเสร็จ | จำนวนทั้งหมดในเกม | สัดส่วนความคืบหน้า |
| :--- | :---: | :---: | :---: |
| 📁 **จำนวนไฟล์ฉาก (Scenes)** | **28** ฉากเสร็จสมบูรณ์ *(+1 บางส่วน)* | 199 ฉาก | **14.57%** |
| 📝 **บทสนทนาภาษาไทย (Dialogue Lines)** | **5,015** บรรทัด | ~106,200 บรรทัด | **4.72%** |
| 🔤 **คลัสเตอร์ตัวอักษร PUA ในฟอนต์** | **1,085** คลัสเตอร์ | ครอบคลุมทั้งเกม | **100%** |

### 📜 รายชื่อฉากที่แปลเสร็จสมบูรณ์แล้ว (24 Scenes):
<details>
<summary><b>คลิกเพื่อดูรายชื่อฉากทั้งหมด</b></summary>

| Scene ID | จำนวนบรรทัด | รายละเอียดเนื้อหา / รูท |
| :--- | :---: | :--- |
| `SEEN0001` | 11 | บทนำเปิดเกม (ฉากเนินเขาซากุระ) & ซับรูทีนไจแอนต์สวิง (9,920 ไบต์แท้) |
| `SEEN0414` | 291 | รูทหลักโรงเรียน / นางิสะ (14 เมษายน) |
| `SEEN0415` | 988 | รูทหลักโรงเรียน / นางิสะ (15 เมษายน) |
| `SEEN0416` | 811 | รูทหลักโรงเรียน / นางิสะ (16 เมษายน — มุกมาเจสติก 12 & แผนไถเงิน 10 เยน) |
| `SEEN0444` | 49 | รูทหลักโรงเรียน / ซากุระ |
| `SEEN1001` | 31 | แกล้งฟูโกะ #1 (มุกน้ำผลไม้กล่อง) |
| `SEEN1002` | 90 | แกล้งฟูโกะ #2 (มุกน้ำผลไม้ / ห้องน้ำชาย) |
| `SEEN1008` | 90 | แกล้งฟูโกะ #3 (มุกสลับแก้มสุโนะฮาระ) |
| `SEEN1422` | 79 | รูทฟูโกะ (พบกันที่ทางเดิน + ได้รับปลาดาวแกะสลัก) |
| `SEEN1508` | 28 | รูทฟูโกะ (บทเสริม) |
| `SEEN1512` | 73 | รูทฟูโกะ (โทรประสานงานเรื่องสถานที่แต่งงานคุณโคโกะ) |
| `SEEN2507` | 70 | รูทฟุจิบายาชิ (เคียว & เรียว) |
| `SEEN3416` | 296 | รูทฟุจิบายาชิ (16 เมษายน — วีรกรรมยายแก่เก็บเหรียญ 500 เยน & สายตาสงสารของเคียว) |
| `SEEN3504` | 90 | รูทฟุจิบายาชิ (โทโมยะไปซื้อจี้อัญมณีให้แฟนที่ย่านการค้า) |
| `SEEN4427` | 9 | รูทโคโตมิ (ฉากเปิด) |
| `SEEN4800` | 47 | รูทโคโตมิ (ช่วงงานฉลอง) |
| `SEEN4999` | 11 | รูทโคโตมิ (ฉากสรุป) |
| `SEEN5419` | 53 | รูทโทโมโยะ |
| `SEEN6507` | 65 | รูทยูคิเนะ |
| `SEEN6513` | 24 | รูทยูคิเนะ |
| `SEEN9071` | 10 | มินิเกม 64-Hit Combo ของโทโมโยะ |
| `SEEN9074` | 80 | ฉากมุกภาพยนตร์ตัวอย่างล้อเลียนฟูโกะ |
| `SEEN9801` | 31 | ฉากระบบและเครดิต |
| `SEEN9820` | 22 | ปลดล็อก Achievement / สารานุกรมดันโกะ |

</details>

---

## 🛠️ สถาปัตยกรรมและฟีเจอร์ใหม่ (Latest Innovations)

```mermaid
graph TD
    A[UTF/decompiled_go/SEENxxxx.utf] -->|1. Segment & Decompose Sara Am| B[clannad-thai-tool-rs]
    M[thai_pua_mapping.json 1,085 Clusters] -->|PUA UTF-16 Mapping| B
    B -->|2. Generate Temp Shift-JIS & Anti-Collision Placeholders| C[rlc2026.exe]
    C -->|3. Compile Bytecode| D[Temporary TXT.rl]
    D -->|4. Safe Byte-Patch Gaiji 0xF0..0xF7 & Clean HTML Entities| E[Byte-Patched Clean TXT]
    E -->|5. Pack into Archive| F[kprl16.exe]
    F -->|6. Auto Sync Seen.txt & Fonts| G[Steam CLANNAD Installation]
```

### 1. ระบบจัดการสระอำและการแยกคลัสเตอร์ (Sara Am Decomposition)
สระอำ (`ำ`) ในภาษาไทยตามมาตรฐาน Unicode จะถูกแยกออกเป็น **นิคหิต (`ํ`, U+0E4D) + สระอา (`า`, U+0E32)** ทำให้พยัญชนะที่ประสมสระอำ เช่น `ลำ` หรือ `ดำ` จะได้รูปคลัสเตอร์เป็น `ลํ` และ `ดํ` ซึ่งได้รับการเพิ่มเข้าตาราง PUA ครบถ้วนแล้ว

### 2. ตัวป้องกันการรั่วไหลของรหัส HTML (Anti-HTML Entity Leakage)
ในระบบเดิม หากเจอตัวอักษรที่ไม่มีใน Shift-JIS ตัวไลบรารีแปลงข้อความจะแปลงเป็นรหัสตัวเลข HTML เช่น `&#3621;` ซึ่งมีเครื่องหมาย `&` นำหน้า ทำให้เอนจิน RealLive มองว่าเป็น Macro และเกิดอาการค้าง (Freeze) ตัวแอปเวอร์ชันใหม่ได้เพิ่มตัวกรองและแปลงเป็นเครื่องหมายมาตรฐานของ Shift-JIS เสมอ

### 3. ระบบล็อกไบนารีระบบและแอนิเมชัน (System Subroutines Hard Guard)
ไฟล์ฉากระบบ เช่น `SEEN0001` (แอนิเมชัน Giant Swing) มีชุดคำสั่ง Opcode พิเศษที่คอมไพเลอร์ภายนอกไม่รองรับ ตัวแอปจะข้ามการคอมไพล์ไฟล์เหล่านี้โดยอัตโนมัติในคำสั่ง `compile-all` เพื่อรักษาความเสถียรของตัวเกม 100%

---

## 📁 โครงสร้างโปรเจกต์ (Project Structure)

```text
Clannad-Experimental-Lab/
├── src/                          # ซอร์สโค้ดเครื่องมือภาษา Rust (Root Crate)
│   ├── main.rs                   # CLI Dispatcher & Scene Compiler (พร้อมตัวกรองความปลอดภัย)
│   ├── font_patcher.rs           # ระบบวิเคราะห์และ Patch ฟอนต์อัตโนมัติ
│   ├── ttf_glyph_composer.rs     # ประกอบ Glyph สระ/วรรณยุกต์ไทย
│   ├── ttf_builder.rs            # สร้างตาราง OpenType/TrueType
│   └── rlbabel_codegen.rs        # rlBabel VWF Transformer & Trie Dict
├── Rust-Tool/                    # ชุดเครื่องมือ Rust ฉบับสแตนด์อโลน (ซิงก์ตรงกับ Root 100%)
├── UTF/
│   ├── decompiled_go/            # ไฟล์บทพูด (.utf / .org) ที่กำลังพัฒนา
│   └── backup/                   # ไฟล์สำรอง (_ORIGINAL.utf และ _THAI.utf)
├── rldev-tools/                  # เครื่องมือ RealLive คอมไพเลอร์ (kprl, rlc, kfn)
├── fonts/                        # ฟอนต์ต้นฉบับและฟอนต์ที่แพตช์แล้ว
├── thai_pua_mapping.json         # ตารางจับคู่สระ/วรรณยุกต์ไทย -> PUA Unicode (1,085 คลัสเตอร์)
└── Cargo.toml                    # การตั้งค่าโปรเจกต์ Rust
```

---

## 🚀 การติดตั้งและการใช้งาน CLI (Toolchain Usage)

### 1. การคอมไพล์โปรแกรม (Build)
```powershell
cargo build --release
```
*(ไบนารีจะถูกสร้างขึ้นที่ `target/release/clannad-thai-tool-rs.exe` และซิงก์ไปยัง `Rust-Tool/`)*

---

### 2. คำสั่งหลักในการพัฒนา (CLI Commands)

#### 🎮 คอมไพล์บทแปลเฉพาะฉาก (Compile Scene)
คอมไพล์ไฟล์ `.utf` ของฉากที่ระบุ แปลงตัวอักษรไทยเป็น Gaiji PUA และแพ็กเข้า `Seen.txt` ใน Steam ทันที:
```powershell
.\target\release\clannad-thai-tool-rs.exe compile SEEN3416
```

#### 🌐 คอมไพล์ทุกฉากที่มีภาษาไทย (Compile All)
```powershell
.\target\release\clannad-thai-tool-rs.exe compile-all
```
*(ระบบจะข้ามฉากระบบ `SEEN0001` โดยอัตโนมัติเพื่อป้องกันแอนิเมชันเสียหาย)*

#### 🔤 สร้างและอัปเดตฟอนต์ภาษาไทย (Font Patcher)
สแกนข้อความภาษาไทย ประกอบ Glyph ใหม่ทั้ง 1,085 คลัสเตอร์ และบันทึกลงฟอนต์เกม:
```powershell
.\target\release\clannad-thai-tool-rs.exe patch-font
```

#### 🧪 ตรวจสอบความถูกต้องของ Mapping (Test Mapping)
```powershell
.\target\release\clannad-thai-tool-rs.exe test
```

---

## 📝 คู่มือและมาตรฐานงานแปล (Translation Guidelines)

เพื่อให้งานแปลเข้ากันได้กับเอนจิน RealLive 100% และไม่มีข้อผิดพลาดระหว่างเล่นเกม ให้ปฏิบัติตามกฎต่อไปนี้เสมอ:

### 1. กฎการสำรองไฟล์ (Backup Protocol)
ก่อนแก้ไขหรือสร้างไฟล์แปลบทใด ให้บันทึกไฟล์สำรองไว้ใน [`UTF/backup/`](UTF/backup) เสมอ:
1. `SEENxxxx_ORIGINAL.utf` — ไฟล์ต้นฉบับภาษาอังกฤษ/ญี่ปุ่นก่อนแปล
2. `SEENxxxx_THAI.utf` — ไฟล์ที่แปลเป็นภาษาไทยเรียบร้อยแล้ว

### 2. การรักษาแท็กระบบและตัวละคร (Tags & Placeholders)
* **แท็กผู้พูด:** คงแท็กชื่อไว้ตรงตามต้นฉบับ เช่น `\{春原}`, `\{古河}`, `\{杏}`, `\{椋}`, `\{\m{B}}`
* **ตัวแปรชื่อไดนามิก:**
  * `\l{A}` หรือ `\l{1}` : ชื่อของนางิสะ (ฟุรุคาวะ)
  * `farcall (9820, 41)` : ซับรูทีนแทรกนามสกุลตัวเอก (โอคาซากิ)
  * `farcall (9820, 47)` : ซับรูทีนแทรกชื่อตัวเอก (โทโมยะ)
* **คำสั่งจัดรูปแบบข้อความ:** `\size{...}`, `\shake{...}`, `\wait{...}`, `\p`, `\r` ห้ามลบหรือทำเครื่องหมายตกหล่น

---

## 🐛 การแก้ไขบั๊กสำคัญ (Resolved Issues)

1. **บั๊กตัวอักษร `&` และเกมค้าง (HTML Entity Leak):**
   * แก้ไขโดยเพิ่ม 9 คลัสเตอร์ใหม่ลงใน `thai_pua_mapping.json` และเพิ่มตัวกรองป้องกันการแปลงอักขระเป็น `&#...;`
2. **บั๊กแอนิเมชันไจแอนต์สวิงค้าง (Giant Swing Loop Freeze):**
   * แก้ไขโดยกู้คืนไบนารีดั้งเดิม 9,920 ไบต์ของ `SEEN0001` และเพิ่มระบบป้องกันไม่ให้ `compile-all` คอมไพล์ทับ
3. **บั๊ก Mojibake ในแท็กชื่อตัวละคร:**
   * แก้ไขแท็กผู้พูด `\{古Í}` ที่เกิดจากการถอดรหัสผิดพลาดให้กลับมาเป็น `\{古河}` (ฟุรุคาวะ) ถูกต้อง 100%
4. **บั๊กวรรณยุกต์ลอย/สระซ้อน (TrueType Vector Shaping):**
   * ระบบ `ttf_glyph_composer` ปรับตำแหน่งความสูงของวรรณยุกต์ สระบน และสระล่างตามโครงสร้างฟอนต์เวกเตอร์อย่างแม่นยำ

---

## 🤝 ร่วมสนับสนุนและเครดิต (Credits & Acknowledgments)

* **Original Game:** [VisualArts / Key](https://key.visualarts.gr.jp/)
* **Engine Tools:** `rldev-go` / `kprl` / `rlc` by Haeleth & contributors
* **Thai Localization & Toolchain Development:** Clannad Thai Translation Team & Focal-Studio

---

<div align="center">
<i>"คูณชอบโรงเรียนนี้ไหมค่ะ ..."</i> 🌸
</div>
