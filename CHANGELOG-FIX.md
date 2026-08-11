# Clannad-TH-Tools — Bug Fix Changelog

แก้ไข 2 ปัญหาที่รายงานมา: กล่อง tofu ใน `preview_DFRuLei-W7.png` และข้อความ `*กระห&`
ที่ทำให้เกมค้าง ทั้งสองปัญหามีสาเหตุที่ต่างกันโดยสิ้นเชิง ไล่ดูด้านล่าง

---

## ปัญหา 1: ตัวอักษร tofu (กล่องว่างๆ) ในฟอนต์

### สาเหตุ (พบ 2 จุดที่ต้องแก้พร้อมกัน)

1. **`build_clusters()` สแกน `Seen.txt` เป็น text ทั้งที่มันคือไฟล์ไบนารี**
   `Seen.txt` คือดัชนีสคริปต์ RealLive ที่คอมไพล์แล้ว (binary ล้วน) แต่ชื่อไฟล์ลงท้ายด้วย
   `.txt` จึงโดนสแกนโดย `open(fp, encoding='utf-8', errors='ignore')` — ไบต์ไบนารีสุ่มๆ
   ถูก decode กลายเป็นอักขระ Unicode ที่บังเอิญตกอยู่ในช่วง Thai block (`฀-๿` =
   U+0E00–U+0E7F) **รวมถึงตำแหน่งที่ Unicode ไม่เคยกำหนดอักขระไว้เลย**
   (U+0E3B–U+0E3E, U+0E5C–U+0E7F) กลายเป็น "cluster ปลอม" ที่ถูกจดไว้ใน
   `thai_pua_mapping.json`

2. **`create_cluster_glyph_hb()` ไม่เช็คว่า HarfBuzz shape เป็น `.notdef`**
   เมื่อฟอนต์ต้นแบบ (เช่น LeelawUI.ttf) ไม่มี glyph จริงสำหรับโค้ดพอยต์ที่ไม่ถูกกำหนด
   HarfBuzz จะ shape เป็น glyph id 0 (`.notdef`) ซึ่ง**มีอยู่จริงในทุกฟอนต์**
   (ปกติวาดเป็นกล่องสี่เหลี่ยม) โค้ดเดิมเช็คแค่ `sub_gname in glyph_set` ซึ่งผ่านเสมอ
   จึงแปะกล่อง tofu ลงในฟอนต์ที่ปล่อยจริงโดยไม่รู้ตัว — นี่คือกล่องที่เห็นใน preview

ตรวจสอบแล้วว่า 24 entries ที่หลุดเข้าไปใน `thai_pua_mapping.json` เดิมตรงกับตำแหน่ง
tofu ทุกตัวในรูป preview พอดี (เช่น `U+0E3D`, `U+0E5E`–`U+0E7F` ฯลฯ)

### แก้ไขแล้ว (`Build-Font/clannad_thai_tool_V2.py`)

- `THAI_RANGE` เปลี่ยนจาก `[฀-๿]` (ทั้ง block) → `[\u0e01-\u0e3a\u0e3f-\u0e5b]`
  (เฉพาะช่วงที่ Unicode กำหนดจริง)
- `build_clusters()` ห้ามสแกน `Seen.txt` / `*.TXT` / `*.TXT.rl` (ไบนารีที่คอมไพล์แล้ว)
  และเปลี่ยนจาก `errors='ignore'` เป็น strict UTF-8 decode (ข้ามไฟล์ที่ decode ไม่ผ่าน
  แทนที่จะยอมสร้างขยะ)
- `create_cluster_glyph_hb()` เพิ่ม guard: ถ้า HarfBuzz shape เป็น `.notdef`
  (codepoint == 0) สำหรับตัวอักษรใดๆ ใน cluster → return `None` (ข้าม ไม่ใช่แปะกล่อง)
- เพิ่ม `font_can_render_cluster()` + `is_garbage_cluster()` — ตรวจสอบ cmap ของฟอนต์
  ต้นแบบก่อนจะให้ PUA slot เลย และ **กรอง entry ขยะที่ค้างอยู่ใน
  `thai_pua_mapping.json` เดิมออกด้วย** (ไม่งั้นถึงแก้โค้ดแล้ว mapping เดิมก็ยังมีขยะอยู่
  เพราะฟังก์ชันเดิม return ไฟล์เดิมตรงๆ โดยไม่ validate ซ้ำ)
- ทั้งสองไฟล์ `thai_pua_mapping.json` (root และ `Build-Font/`) ที่แนบมาถูก sanitize
  แล้ว: ลบ 24 entries ขยะ (1069 → 1045 clusters)

### สิ่งที่ยังต้องทำ (สำคัญ!)

**ไฟล์ฟอนต์ `.ttf` ที่ปล่อยจริง (เช่น `DFRuLei-W7.ttf`) ยังมีกล่อง tofu ฝังอยู่จริงๆ**
เพราะ glyph ถูกวาดและบันทึกลง `.ttf` ไปแล้วตั้งแต่ครั้งก่อน การแก้โค้ด/JSON ไม่ได้แก้
ไฟล์ฟอนต์ที่มีอยู่แล้ว **ต้องรัน `patch-font` ใหม่** (กับฟอนต์ LeelawUI.ttf ต้นแบบจริงของคุณ)
เพื่อ build ฟอนต์ใหม่จาก mapping ที่สะอาดแล้ว ผมตรวจไม่ได้ในนี้เพราะไม่มี
LeelawUI.ttf ในแซนด์บ็อกซ์ (เป็นฟอนต์ลิขสิทธิ์ของ Windows) — แต่ยืนยันด้วยโค้ดจริง
บนข้อมูลโปรเจกต์จริงของคุณแล้วว่า `build_clusters()` ที่แก้ไขแล้วให้ 0 entries ขยะ

---

## ปัญหา 2: `*กระห&` ทำให้เล่นต่อไม่ได้

### สาเหตุ

ขั้นตอน byte-patching ใน `compile_scene()` (ทั้ง Python และ Rust) ใช้
`bin_data.find(ph_bytes)` หา placeholder แล้วแพตช์ตำแหน่ง**แรกที่เจอ**แบบไม่เช็คว่า
ไม่ซ้ำ (unique) เดิม filler byte ของทุก placeholder เป็นค่าคงที่ `\x9a\xfc` ซ้ำๆ กัน
— และ `0x9A` เป็น valid CP932 lead byte เอง ทำให้ลำดับไบต์ของ placeholder หนึ่ง
มีโอกาสไปตรงกับตำแหน่งอื่นในไฟล์ที่คอมไพล์แล้วโดยบังเอิญ (โดยเฉพาะบรรทัดที่มีหลาย
placeholder ติดกัน เช่นบรรทัด `<0211>` ที่มี `\{\m{B}}...กระหาย...`) เมื่อแพตช์ผิด
ตำแหน่ง จะไปทับ opcode ของ RealLive ที่ไม่เกี่ยวข้องกัน ทำให้ bytecode เสีย
เอนจินจึงอ่าน opcode ผิดจนค้าง/แสดงขยะ (ตัว `*` กับ `&` คือเศษไบต์ที่หลุดมาจาก
opcode ที่ถูกทำลาย)

### แก้ไขแล้ว (ทั้ง `clannad_thai_tool_V2.py` และ `src/main.rs`)

1. **Filler bytes แปรผันตาม counter** แทนที่จะเป็นค่าคงที่ `9A FC` ซ้ำๆ ทุกตัว
   ลดโอกาสที่ byte pattern ของ placeholder ต่างกันจะไปชนกันโดยบังเอิญ
2. **เพิ่มการตรวจสอบ "unique match" ก่อน byte-patch ทุกครั้ง** — นับจำนวนที่
   placeholder แต่ละตัวปรากฏในไบนารีจริงด้วย `bin_data.count()` /
   `count_bytes()` ถ้า**ไม่ใช่ 1 ครั้งพอดี** (0 = หาไม่เจอ, >1 = กำกวม)
   จะ**ยกเลิกการคอมไพล์ฉากนั้นทันทีพร้อม error message ชัดเจน**
   แทนการเดาสุ่มแพตช์ — ใช้หลักการเดียวกับที่โปรเจกต์นี้ใช้อยู่แล้วสำหรับ
   "unmapped cluster" (silent data loss → loud abort)

### การยืนยัน

- `is_thai()` เวอร์ชันใหม่ (Rust) ผ่าน unit test ที่ยืนยันว่าปฏิเสธทุกโค้ดพอยต์
  ที่ไม่ถูกกำหนด (U+0E3B–U+0E3E, U+0E5C–U+0E7F) แต่ยังรับอักขระไทยจริงตามปกติ
- เพิ่ม unit test ใหม่ 3 ตัวใน `src/main.rs`:
  `rejects_unassigned_thai_code_points`,
  `placeholder_filler_varies_by_counter`,
  `count_bytes_detects_ambiguous_placeholder_matches`
  รวมกับ test เดิม 4 ตัว → **ผ่านทั้งหมด 7/7** (`cargo test`)
- `cargo build --release` คอมไพล์ผ่านสำเร็จ (ตรวจกับ rustc 1.75 ในแซนด์บ็อกซ์
  โดย pin เวอร์ชัน dependency `clap` ชั่วคราวเพื่อทดสอบเท่านั้น — `Cargo.toml`
  ที่แนบมาคืนค่าเดิม `clap = "4.5"` ตามที่คุณใช้งานจริงแล้ว)
- Python: `py_compile` ผ่าน, ทดสอบ `THAI_RANGE`, `build_clusters()`,
  `get_safe_pua_mapping()` กับข้อมูลโปรเจกต์จริงแล้วว่าให้ผลลัพธ์ 0 entries ขยะ,
  และจำลอง collision-guard logic ยืนยันว่าจับ ambiguous match ได้จริง

### แนะนำขั้นตอนถัดไป

1. `cargo build --release` (จากโฟลเดอร์นี้ ด้วย Rust toolchain ของคุณเอง)
2. รัน `clannad-thai-tool-rs compile-all` ใหม่ทั้งหมด — คราวนี้ถ้าเจอ placeholder
   ที่กำกวม เครื่องมือจะ**หยุดและบอกชื่อฉากที่มีปัญหาให้ทันที** แทนที่จะปล่อยผ่าน
   แล้วไปโผล่เป็นบั๊กในเกมทีหลัง
3. รัน `patch-font` ใหม่ด้วย `clannad_thai_tool_V2.py` (Python) เพื่อ build ฟอนต์
   จาก mapping ที่สะอาดแล้ว แล้วเช็ค preview อีกครั้งว่าไม่มีกล่อง tofu เหลือ
