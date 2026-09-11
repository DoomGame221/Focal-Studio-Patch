# Placeholder byte-patching สำหรับ rldev2026-go

ไฟล์ในนี้มี relative path ตรงกับโครงสร้างโปรเจกต์เดิม — เอาไปวางทับ/merge
เข้าโฟลเดอร์โปรเจกต์ได้เลย (backup ของเดิมไว้ก่อนนะครับ เผื่อ)

## ไฟล์ที่แก้ไข/เพิ่มใหม่

1. **`common/pkg/texttransforms/texttransforms.go`** (แก้ไข)
   - แก้บั๊ก `\u0e32` → `\u0e33` ใน grapheme regex (บรรทัดที่ตอนแรกทำให้
     "กำ"-แบบ ถูกตัดเป็น 2 cluster แทนที่จะเป็น 1)
   - เพิ่มฟังก์ชันใหม่ `LoadThaiPUAMappingFrom(path)` และ `ThaiPUALoaded()`
     — โหลด mapping จาก path ที่ระบุตรง ๆ แบบ hard-fail ถ้าหาไฟล์ไม่เจอ
     แทนการพึ่ง `TryLoadThaiPUAMapping()` เดิมที่เดา path จาก list ที่ตั้งค่าตายตัว
     (มี absolute path เฉพาะเครื่อง dev คนเดิมฝังอยู่ด้วย) แล้ว **เงียบ ๆ ปล่อยผ่าน**
     ถ้าหาไม่เจอ — ของเดิมไม่ได้ถูกลบหรือแก้ ยังใช้งานได้เหมือนเดิมทุกที่ที่เรียกอยู่

2. **`common/pkg/thaiplaceholder/thaiplaceholder.go`** (ไฟล์ใหม่)
   - Package ใหม่ทั้งหมด implement เทคนิค "placeholder byte-patching"
     เหมือน `clannad_thai_compiler.py` ของ v2.8 แต่เขียนใหม่เป็น Go และ
     แก้จุดเปราะ 2 จุดที่คุยกันไว้ (ดูคอมเมนต์หัวไฟล์)
   - `PatchOrgSource()` — แทน Thai run ด้วย placeholder คันจิหายาก
   - `PatchCompiledBytes()` — สลับ placeholder กลับเป็น Gaiji bytes จริง
     หลังคอมไพล์ (hard-fail ถ้าหาไม่เจอ หรือเจอซ้ำ)

3. **`GUI Sources/app.go`** (แก้ไข)
   - เพิ่ม import `texttransforms`, `thaiplaceholder`
   - เพิ่มฟังก์ชันใหม่ `RldevCompileThaiSafe(...)` — compile แบบ
     placeholder byte-patching, wrap รอบ ๆ `rlc` ตัวเดิมที่ `RldevCompile`
     ใช้อยู่แล้ว (ไม่แตะ `RldevCompile` เดิมเลย ยังอยู่ครบ ใช้คู่กันได้)

4. **`GUI Sources/frontend/wailsjs/go/main/App.js`** และ **`App.d.ts`** (แก้ไข)
   - เพิ่ม binding มือให้ `RldevCompileThaiSafe` เรียกจาก frontend ได้
     (รูปแบบเดียวกับที่ Wails generate ให้ปกติ)

## ต้องทำต่อ (ผมทดสอบคอมไพล์ไม่ได้ในนี้)

**สำคัญมาก:** ตรงนี้ผมไม่มี Go toolchain / เข้าถึง Go module dependencies
ของโปรเจกต์คุณในนี้เลย เขียนโค้ดจากการอ่าน source ที่มีอยู่อย่างละเอียด
ที่สุดแล้ว แต่ **ยังไม่เคยรันผ่าน `go build` จริงสักครั้ง** ต้องขอให้คุณ:

1. `go build ./...` (หรือ build ทั้ง workspace) เช็ค error ก่อนเลย จุดที่เสี่ยงสุด
   คือ import path `github.com/yoremi/rldev-go/pkg/thaiplaceholder` และ
   `github.com/yoremi/rldev-go/pkg/texttransforms` — ผมอิงจาก import ที่มี
   อยู่แล้วใน `rlbabel_compile.go` ว่า resolve ได้ ถ้า build error เรื่อง
   import path ตรงนี้คือจุดแรกที่ต้องเช็ค (อาจต้องเพิ่ม `./common` เข้า
   `go.work` ก็ได้ ถ้ายังไม่มี)
2. ถ้า build ผ่าน ลองเรียก `RldevCompileThaiSafe` กับไฟล์ scene ที่มี "กำ"
   เทียบกับที่คอมไพล์ด้วย `RldevCompile` (ทาง EncThai เดิม) — ควรจะได้
   ผลลัพธ์เหมือนกับตอนที่ compile ผ่าน python ทุกอย่าง
3. เพิ่มปุ่ม/ตัวเลือกใน UI (App.svelte) ให้เรียก `RldevCompileThaiSafe`
   แทนหรือคู่กับ `RldevCompile` เดิม — อันนี้ผมยังไม่ได้แตะ frontend UI
   เลย (แก้แค่ binding ให้เรียกได้ทาง JS เฉย ๆ)
4. เช็ค log ที่ `RldevCompileThaiSafe` พิมพ์ออกมา (ภาษาฝรั่งเศสให้ตรง
   สไตล์ log message ที่เหลือของไฟล์ — ของเดิมในไฟล์เป็นภาษาฝรั่งเศสหมด
   เลยตามให้เข้ากัน) จะบอกจำนวน placeholder ที่แทนไปกี่จุด และ patch
   กลับกี่จุด ถ้ามี error จะ hard-fail ทันทีพร้อมบอกบรรทัด/ข้อความที่มีปัญหา
