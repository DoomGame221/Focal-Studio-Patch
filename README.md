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
[โครงสร้างโปรเจกต์](#-โครงสร้างโปรเจกต์) •
[การติดตั้งและการใช้งาน](#-การติดตั้งและการใช้งาน-cli) •
[คู่มืองานแปล](#-คู่มือและมาตรฐานงานแปล) •
[สถาปัตยกรรมทางเทคนิค](#-สถาปัตยกรรมทางเทคนิค)

---

</div>

## 📖 ภาพรวมของโปรเจกต์ (Overview)

โปรเจกต์ **Clannad-Experimental-Lab** ถูกพัฒนาขึ้นเพื่อแก้ปัญหาและยกระดับกระบวนการแปลภาษาไทยสำหรับเกม Visual Novel ในตำนานอย่าง **CLANNAD (Steam HD)** โดยมีหัวใจหลักคือ **`clannad-thai-tool-rs`** ซึ่งเป็นเครื่องมือ CLI ภาษา Rust ที่ทำงานได้อย่างรวดเร็ว แม่นยำ ปลอดภัยจากปัญหา Bytecode เสียหาย และรองรับการจัดการฟอนต์ TrueType อัตโนมัติ

### 🌟 คุณสมบัติเด่น (Key Features):
* ⚡ **Rust-Powered Compilation:** คอมไพล์ไฟล์สคริปต์ `.utf` / `.org` และแพ็กเข้า `Seen.txt` ได้โดยตรงอย่างรวดเร็ว
* 🛡️ **Anti-Corruption Byte-Patching:** ระบบคำนวณ Placeholder ป้องกันการแพตช์ซ้ำซ้อนหรือทับ Opcode คำสั่งของเอนจินเกม (แก้ไขปัญหาเกมค้าง / Text เละ 100%)
* 🔤 **Automated TTF Font Patcher:** ระบบสร้างและประกอบฟอนต์ภาษาไทย PUA (Private Use Area) ลงใน `DFRule71-Patch.ttf` อัตโนมัติ แก้ปัญหาวรรณยุกต์ลอย/จมและสระซ้อน
* 🔄 **Auto Steam Sync:** ตรวจจับตำแหน่งติดตั้งเกมบน Steam อัตโนมัติ พร้อมซิงก์ไฟล์ `Seen.txt` เข้าโฟลเดอร์เกมและ `vn/data/` พร้อมกัน
* 📦 **Safe Backup Workflow:** สำรองไฟล์ `_ORIGINAL.utf` และ `_THAI.utf` ทุกครั้งที่มีการแปลฉากใหม่
* 🧩 **rlBabel VWF Integration:** รองรับเอนจินตัดคำภาษาไทยแบบ Trie Dictionary พร้อมการเว้นวรรคและจัดหน้าแบบ Variable Width Font

---

## 📊 สถิติและความคืบหน้าการแปล (Translation Progress)

> *ข้อมูลอัปเดต ณ วันที่ 20 สิงหาคม 2026*

| หมวดหมู่ | จำนวนที่ทำเสร็จ | จำนวนทั้งหมดในเกม | สัดส่วนความคืบหน้า |
| :--- | :---: | :---: | :---: |
| 📁 **จำนวนไฟล์ฉาก (Scenes)** | **22** ฉากเสร็จสมบูรณ์ *(+1 บางส่วน)* | 199 ฉาก | **11.56%** |
| 📝 **บทสนทนาภาษาไทย (Dialogue Lines)** | **2,142** บรรทัด | ~106,200 บรรทัด | **2.02%** |

### 📜 รายชื่อฉากที่แปลเสร็จสมบูรณ์แล้ว (22 Scenes):
<details>
<summary><b>คลิกเพื่อดูรายชื่อฉากทั้งหมด</b></summary>

| Scene ID | จำนวนบรรทัด | รายละเอียดเนื้อหา / รูท |
| :--- | :---: | :--- |
| `SEEN0001` | 11 | บทนำเปิดเกม (ฉากเนินเขาซากุระ) & ซับรูทีนไจแอนต์สวิง |
| `SEEN0414` | 291 | รูทหลักโรงเรียน / นางิสะ (14 เมษายน) |
| `SEEN0415` | 988 | รูทหลักโรงเรียน / นางิสะ (15 เมษายน) |
| `SEEN0444` | 49 | รูทหลักโรงเรียน / ซากุระ |
| `SEEN1001` | 31 | แกล้งฟูโกะ #1 (มุกน้ำผลไม้กล่อง) |
| `SEEN1002` | 90 | แกล้งฟูโกะ #2 (มุกน้ำผลไม้ / ห้องน้ำชาย) |
| `SEEN1008` | 90 | แกล้งฟูโกะ #3 (มุกสลับแก้มสุโนะฮาระ) |
| `SEEN1422` | 79 | รูทฟูโกะ (พบกันที่ทางเดิน + ได้รับปลาดาวแกะสลัก) |
| `SEEN1508` | 28 | รูทฟูโกะ (บทเสริม) |
| `SEEN1512` | 73 | รูทฟูโกะ (โทรประสานงานเรื่องสถานที่แต่งงานคุณโคโกะ) |
| `SEEN2507` | 70 | รูทฟุจิบายาชิ (เคียว & เรียว) |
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

## 📁 โครงสร้างโปรเจกต์ (Project Structure)

```text
Clannad-Experimental-Lab/
├── src/                          # ซอร์สโค้ดเครื่องมือภาษา Rust
│   ├── main.rs                   # CLI Dispatcher & Scene Compiler
│   ├── font_patcher.rs           # ระบบวิเคราะห์และ Patch ฟอนต์
│   ├── ttf_glyph_composer.rs     # ประกอบ Glyph สระ/วรรณยุกต์
│   ├── ttf_builder.rs            # สร้างตาราง OpenType/TrueType
│   └── rlbabel_codegen.rs        # rlBabel VWF Transformer & Trie Dict
├── UTF/
│   ├── decompiled_go/            # ไฟล์บทพูด (.utf / .org) ที่กำลังพัฒนา
│   └── backup/                   # ไฟล์สำรอง (_ORIGINAL.utf และ _THAI.utf)
├── rldev-tools/                  # เครื่องมือ RealLive คอมไพเลอร์ (kprl, rlc, kfn)
├── fonts/                        # ฟอนต์ต้นฉบับและฟอนต์ที่แพตช์แล้ว
├── thai_pua_mapping.json         # ตารางจับคู่สระ/วรรณยุกต์ไทย -> PUA Unicode
└── Cargo.toml                    # การตั้งค่าโปรเจกต์ Rust
```

---

## 🚀 การติดตั้งและการใช้งาน CLI (Toolchain Usage)

### 1. การคอมไพล์โปรแกรม (Build)
```powershell
cargo build --release
```
*(ไบนารีจะถูกสร้างขึ้นที่ `target/release/clannad-thai-tool-rs.exe`)*

---

### 2. คำสั่งหลักในการพัฒนา (CLI Commands)

#### 🎮 คอมไพล์บทแปลเข้าสู่ตัวเกม (Compile Scene)
คอมไพล์ไฟล์ `.utf` ของฉากที่ระบุ แปลงตัวอักษรไทยเป็น Gaiji PUA และแพ็กเข้า `Seen.txt` ใน Steam ทันที:
```powershell
.\target\release\clannad-thai-tool-rs.exe compile SEEN3504
```

#### 🌐 คอมไพล์ทุกฉากที่มีภาษาไทย (Compile All)
```powershell
.\target\release\clannad-thai-tool-rs.exe compile-all
```

#### 🔤 สร้างและอัปเดตฟอนต์ภาษาไทย (Font Patcher)
สแกนข้อความภาษาไทยในทุกฉาก หาคู่สระ-วรรณยุกต์ที่ยังไม่มีในฟอนต์ ประกอบ Glyph ใหม่ และบันทึกลงฟอนต์เกม:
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
* **แท็กผู้พูด:** คงแท็กชื่อไว้ตรงตามต้นฉบับ เช่น `\{春原}`, `\{古河}`, `\{店員}`, `\{\m{B}}`
* **ตัวแปรชื่อไดนามิก:**
  * `\l{A}` หรือ `\l{1}` : ชื่อของนางิสะ (ฟุรุคาวะ)
  * `farcall (9820, 47)` : ซับรูทีนแทรกชื่อตัวเอก (โอคาซากิ / โทโมยะ) ต้องคงลำดับการตัดประโยคไว้ตามต้นฉบับ
* **คำสั่งจัดรูปแบบข้อความ:** `\size{...}`, `\shake{...}`, `\wait{...}`, `\p`, `\r` ห้ามลบหรือทำเครื่องหมายตกหล่น

---

## ⚙️ สถาปัตยกรรมทางเทคนิค (Technical Architecture)

```mermaid
graph TD
    A[UTF/decompiled_go/SEENxxxx.utf] -->|1. Segment & PUA Encode| B[clannad-thai-tool-rs]
    M[thai_pua_mapping.json] -->|PUA Clusters| B
    B -->|2. Generate Temp Shift-JIS & Placeholders| C[rlc2026.exe]
    C -->|3. Compile Bytecode| D[Temporary TXT.rl]
    D -->|4. Safe Byte-Patch Gaiji 0xF0..0xF7| E[Byte-Patched TXT]
    E -->|5. Pack into Archive| F[kprl16.exe]
    F -->|6. Sync Seen.txt| G[Steam CLANNAD Installation]
```

### การแก้ไขข้อผิดพลาดสำคัญที่ได้รับการพัฒนา (Bug Fixes & Innovations):
1. **Ambiguous Placeholder Guard:** ป้องกันบั๊กการเขียนทับ Byte ผิดตำแหน่งที่เคยทำให้เกมค้าง (เช่น ปัญหา `*กระห&` หรือค้างที่คำสั่ง `farcall`)
2. **TrueType TTF Glyph Composer:** ระบบคำนวณตำแหน่งจุดพิกัด Outline ของสระบน วรรณยุกต์ และสระล่าง ทำให้วรรณยุกต์ไม่ซ้อนทับกันเมื่อแสดงผลบนจอความละเอียดสูง
3. **Genuine Subroutine Preservation:** คุ้มครองฉากระบบ เช่น `SEEN0001` (Giant Swing Animation) ไม่ให้เสียโครงสร้าง Entrypoint ดั้งเดิม

---

## 🤝 ร่วมสนับสนุนและเครดิต (Credits & Acknowledgments)

* **Original Game:** [VisualArts / Key](https://key.visualarts.gr.jp/)
* **Engine Tools:** `rldev-go` / `kprl` / `rlc` by Haeleth & contributors
* **Thai Localization & Toolchain Development:** Clannad Thai Translation Team & Focal-Studio

---

<div align="center">
<i>"ความผูกพันของครอบครัว เมืองแห่งความทรงจำ และปาฏิหาริย์ใต้ต้นซากุระ"</i> 🌸
</div>
