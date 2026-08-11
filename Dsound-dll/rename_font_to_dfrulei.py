#!/usr/bin/env python3
"""
rename_font_to_dfrulei.py

ทำ 2 อย่างให้ NotoSansThai.ttf (variable font) กลายเป็นฟอนต์ที่
SiglusEngine ของ Clannad รู้จักได้จริงในสล็อต "DFRuLei-W7":

  1. Instance ฟอนต์ variable ให้เป็น static ตัวเดียว (wght=400 Regular,
     wdth=100) — เพราะ GDI แบบเก่าที่ SiglusEngine ใช้ (CreateFontA/W)
     รองรับ OpenType Variable Font ได้ไม่แน่นอน ปลอดภัยกว่าถ้า flatten
     ให้เป็น static ก่อน

  2. Rename ทุก name record ที่เกี่ยวกับชื่อฟอนต์ (Family / Full name /
     PostScript name / Typographic family) ให้เป็น "DFRuLei-W7" ให้ตรง
     กับชื่อ slot ที่ engine hardcode ไว้ (ยืนยันจาก Italian patch +
     คอมเมนต์ในซอร์สโค้ด dsound_hooks_DEBUG.cpp ของเราเอง)

การใช้งาน:
    pip install fonttools --break-system-packages
    python3 rename_font_to_dfrulei.py <ไฟล์ต้นทาง.ttf> <ไฟล์ปลายทาง.ttf>

ตัวอย่าง:
    python3 rename_font_to_dfrulei.py vn/Font/NotoSansThai.ttf vn/Font/DFRuLei-W7.ttf
"""

import sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

NEW_FAMILY_NAME = "DFRuLei-W7"

# nameID ที่ต้องเขียนทับให้ตรงกับชื่อใหม่ทั้งหมด (ตาม OpenType spec):
#   1  = Family name (สิ่งที่ CreateFont(lfFaceName=...) เอาไปเทียบ)
#   2  = Subfamily (Regular/Bold/...) - ปล่อยเป็น "Regular"
#   3  = Unique identifier
#   4  = Full font name
#   6  = PostScript name (ห้ามมีช่องว่าง/อักขระพิเศษ - "DFRuLei-W7" ใช้ได้อยู่แล้ว)
#   16 = Typographic Family (ถ้ามี ต้อง sync ด้วย ไม่งั้นบาง renderer จะเห็นชื่อเก่า)
#   17 = Typographic Subfamily
NAME_IDS_TO_FAMILY = {1, 4, 16}
NAME_IDS_TO_SUBFAMILY = {2, 17}


def flatten_variable_font(font: TTFont) -> TTFont:
    """ถ้าเป็น variable font ให้ instance เหลือแค่ static ตัวเดียวที่
    ค่า default ของทุกแกน (หรือ wght=400 ถ้ามีแกน wght) แล้วลบ
    variable-font tables ทิ้งให้เหลือ static TTF ธรรมดา"""
    if "fvar" not in font:
        return font  # เป็น static อยู่แล้ว ไม่ต้องทำอะไร

    axes = {}
    for axis in font["fvar"].axes:
        # ใช้ 400 (Regular) สำหรับแกน wght โดยเฉพาะ ถ้ามี ไม่งั้นใช้ค่า default ของแกนนั้น
        if axis.axisTag == "wght":
            axes["wght"] = 400.0
        else:
            axes[axis.axisTag] = axis.defaultValue

    print(f"[flatten] พบ variable font, instance ที่ {axes}")
    static_font = instancer.instantiateVariableFont(
        font, axes, updateFontNames=True
    )
    return static_font


def rename_font(font: TTFont, new_family: str) -> None:
    name_table = font["name"]

    for record in name_table.names:
        if record.nameID in NAME_IDS_TO_FAMILY:
            record.string = new_family.encode(record.getEncoding()) if False else new_family
        elif record.nameID == 6:
            # PostScript name: ต้องไม่มีช่องว่าง - "DFRuLei-W7" ผ่านอยู่แล้ว
            record.string = new_family
        elif record.nameID == 3:
            # Unique identifier - ใส่ชื่อใหม่ปนไปด้วยกันสับสนไม่ได้กับตัวเดิม
            record.string = f"{new_family};Custom;{new_family}"

    print(f"[rename] เขียนชื่อฟอนต์ใหม่เป็น \"{new_family}\" ใน nameID "
          f"{sorted(NAME_IDS_TO_FAMILY | {3, 6})}")

    # เช็คซ้ำว่าไม่มี nameID 1/4/6/16 ตัวไหนหลงเหลือชื่อเดิม
    remaining = [
        (r.nameID, r.toUnicode())
        for r in name_table.names
        if r.nameID in (NAME_IDS_TO_FAMILY | {6})
    ]
    for nid, val in remaining:
        if val != new_family:
            print(f"[warn] nameID {nid} ยังไม่ตรง: {val!r}")


def main():
    if len(sys.argv) != 3:
        print(f"Usage: {sys.argv[0]} <input.ttf> <output.ttf>")
        sys.exit(1)

    src_path, dst_path = sys.argv[1], sys.argv[2]

    font = TTFont(src_path)
    font = flatten_variable_font(font)
    rename_font(font, NEW_FAMILY_NAME)

    font.save(dst_path)
    print(f"[done] บันทึกไฟล์ที่: {dst_path}")

    # ตรวจผลลัพธ์สุดท้ายให้เห็นชัดเจนว่า rename สำเร็จ + ไม่ใช่ variable font แล้ว
    check = TTFont(dst_path)
    is_variable = "fvar" in check
    fam = check["name"].getDebugName(1)
    full = check["name"].getDebugName(4)
    print(f"[verify] is_variable_font={is_variable}  family={fam!r}  full_name={full!r}")
    if is_variable:
        print("[verify][ERROR] ยังเป็น variable font อยู่! ต้องเช็ค flatten_variable_font()")
    if fam != NEW_FAMILY_NAME:
        print("[verify][ERROR] ชื่อ family ยังไม่ตรง!")


if __name__ == "__main__":
    main()
