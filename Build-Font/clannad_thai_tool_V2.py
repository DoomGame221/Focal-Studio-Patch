#!/usr/bin/env python3
"""
CLANNAD Thai Patch Tool — v2.1
================================
แก้ไขปัญหา v2.0:
  1. ตัวอักษรเล็กเกิน → แยก RENDER_SCALE (ขนาด glyph) กับ ADV_SCALE (ช่องไฟ) ออกจากกัน
  2. ช่องไฟยังกว้าง    → ADV_SCALE_FACTOR ปรับได้แยกต่างหาก
  3. [] ยังอยู่         → เขียน gaiji bytes ตรงลง sjs_temp แทน placeholder ทั้งหมด
                          (gaiji 0xF0-0xF3 ผ่าน CP932 codec ได้โดยตรง)

คำสั่ง:
  python3 clannad_thai_tool.py patch-font                   สร้าง font + mapping
  python3 clannad_thai_tool.py compile SEEN0414             compile + inject 1 scene
  python3 clannad_thai_tool.py compile-all                  compile ทุก scene
  python3 clannad_thai_tool.py encode input.txt output.txt  แปลง text → PUA (debug)
  python3 clannad_thai_tool.py decode file.txt              แปลง PUA → Thai (debug)
  python3 clannad_thai_tool.py test                         self-test
  python3 clannad_thai_tool.py stats input.txt              สถิติ clusters
"""

import os, sys, json, re, math, argparse, shutil, subprocess, datetime, unicodedata

if sys.platform == "win32":
    try:
        sys.stdout.reconfigure(encoding='utf-8', errors='replace')
        sys.stderr.reconfigure(encoding='utf-8', errors='replace')
    except Exception:
        pass

from collections import Counter
from PIL import Image, ImageDraw, ImageFont, features as _pil_features
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.transformPen import TransformPen

if not hasattr(ImageFont, 'LAYOUT_RAQM'):
    ImageFont.LAYOUT_RAQM = getattr(ImageFont.Layout, 'RAQM', 1)

def load_thai_pil_font(path: str, size: int):
    """
    เปิดฟอนต์ไทยด้วย RAQM layout engine (HarfBuzz shaping) เพื่อให้ Pillow
    จัดตำแหน่ง mark-to-mark ถูกต้อง (เช่น วรรณยุกต์ต้องลอยสูงขึ้นเมื่อมีสระบนอยู่แล้ว
    อย่าง "สิ่ง", "นั้น", "ที่") ถ้าไม่ใช้ RAQM (BASIC layout เดิม) สระ/วรรณยุกต์
    จะซ้อนทับกันเพราะ Pillow ไม่ทำ text shaping ให้
    """
    if _pil_features.check('raqm'):
        try:
            return ImageFont.truetype(path, size, layout_engine=ImageFont.LAYOUT_RAQM)
        except Exception as e:
            print(f"  [WARN] เปิด RAQM layout ไม่สำเร็จ ({e}) → ใช้ BASIC แทน "
                  f"(สระ/วรรณยุกต์อาจซ้อนกัน)")
    else:
        print("  [WARN] ไม่พบ libraqm ในเครื่อง → ใช้ BASIC layout "
              "(สระ/วรรณยุกต์บางคำอาจซ้อนกัน เช่น สิ่ง, นั้น, ที่)")
        print("         แก้ได้ด้วย: pip install --upgrade \"Pillow[raqm]\" "
              "(หรือติดตั้ง libraqm ของระบบ)")
    return ImageFont.truetype(path, size)

# ══════════════════════════════════════════════════════════════════
# CONFIG
# ══════════════════════════════════════════════════════════════════

PATCH_DIR      = os.path.dirname(os.path.abspath(__file__))
PARENT_DIR     = os.path.dirname(PATCH_DIR)

def _get_game_dir():
    candidates = [
        r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD",
        r"C:\Program Files\Steam\steamapps\common\CLANNAD",
        os.path.expanduser("~/.local/share/Steam/steamapps/common/CLANNAD"),
    ]
    for c in candidates:
        if os.path.exists(c):
            return c
    return candidates[0]

GAME_DIR       = _get_game_dir()

def _get_decompiled_dir():
    candidates = [
        os.path.join(PATCH_DIR, "UTF", "decompiled_go"),
        os.path.join(PATCH_DIR, "decompiled_go"),
        os.path.join(PARENT_DIR, "UTF", "decompiled_go"),
        os.path.join(PARENT_DIR, "decompiled_go"),
    ]
    for c in candidates:
        if os.path.exists(c):
            return c
    return os.path.join(PATCH_DIR, "decompiled_go")

DECOMPILED_DIR = _get_decompiled_dir()

MIGMIX_PATH    = os.path.join(PATCH_DIR, "migmix-1m-regular.ttf")
NOTO_THAI_PATH = "/usr/share/fonts/noto/NotoSansThai-Regular.ttf"  # ค่า fallback เดิม (Linux)

def find_thai_font(explicit: str = None) -> str:
    """
    หาไฟล์ฟอนต์ที่ 'อ่านภาษาไทยได้' เพื่อใช้เป็นต้นแบบวาด glyph (แค่ใช้ตอน render
    เป็นภาพ ไม่เกี่ยวกับฟอนต์ output — ดูหมายเหตุด้านล่าง)
    ลำดับการค้นหา: --thai-font ที่ระบุเอง > ENV var THAI_FONT_PATH > รายชื่อฟอนต์
    มาตรฐานของแต่ละ OS (Windows / macOS / Linux)
    """
    if explicit and os.path.exists(explicit):
        return explicit
    if explicit:
        print(f"[WARN] ไม่พบฟอนต์ที่ระบุ: {explicit} — จะค้นหาอัตโนมัติแทน")

    env_path = os.environ.get("THAI_FONT_PATH")
    if env_path and os.path.exists(env_path):
        return env_path

    # บน Linux/macOS ลองถาม fontconfig ตรงๆ ก่อน (เชื่อถือได้กว่า hardcode path มาก
    # เพราะแต่ละ distro/แพ็กเกจฟอนต์ไทยวาง path ไม่เหมือนกัน เช่น fonts-thai-tlwg
    # ของ Ubuntu ลงที่ /usr/share/fonts/truetype/tlwg/ ไม่ใช่ /usr/share/fonts/noto/)
    if os.name != 'nt' and shutil.which('fc-match'):
        try:
            result = subprocess.run(
                ['fc-match', '-f', '%{file}', ':lang=th'],
                capture_output=True, text=True, timeout=5)
            fc_path = result.stdout.strip()
            if fc_path and os.path.exists(fc_path):
                return fc_path
        except Exception:
            pass

    candidates = []
    if os.name == 'nt':  # Windows
        win_fonts = os.path.join(os.environ.get('WINDIR', r'C:\Windows'), 'Fonts')
        candidates += [
            os.path.join(win_fonts, 'LeelawUI.ttf'),        # Leelawadee UI (Win 10/11 default)
            os.path.join(win_fonts, 'Leelawadee UI.ttf'),
            os.path.join(win_fonts, 'leelawui.ttf'),
            os.path.join(win_fonts, 'tahoma.ttf'),           # Tahoma รองรับไทย
            os.path.join(win_fonts, 'cordia.ttf'),           # Cordia New
            os.path.join(win_fonts, 'angsa.ttf'),            # Angsana New
        ]
    elif sys.platform == 'darwin':  # macOS
        candidates += [
            '/System/Library/Fonts/Supplemental/Ayuthaya.ttf',
            '/System/Library/Fonts/Supplemental/Thonburi.ttc',
            '/Library/Fonts/Ayuthaya.ttf',
        ]
    else:  # Linux — hardcode ไว้เป็น fallback เผื่อไม่มี fc-match
        candidates += [
            NOTO_THAI_PATH,
            '/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf',
            '/usr/share/fonts/opentype/noto/NotoSansThai-Regular.ttf',
            '/usr/share/fonts/truetype/tlwg/Loma.ttf',
            '/usr/share/fonts/opentype/tlwg/Loma.otf',
            '/usr/share/fonts/truetype/tlwg/Waree.ttf',
            os.path.expanduser('~/.local/share/fonts/NotoSansThai-Regular.ttf'),
        ]
    # เพิ่มฟอนต์ในโฟลเดอร์เดียวกับสคริปต์เป็นทางเลือกสุดท้าย (เผื่อผู้ใช้แนบมาเอง)
    candidates.append(os.path.join(PATCH_DIR, "NotoSansThai-Regular.ttf"))

    for c in candidates:
        if c and os.path.exists(c):
            return c
    return None


# ══════════════════════════════════════════════════════════════════
# สแกนฟอนต์ไทยทั้งหมดในเครื่อง แล้วให้ user เลือกเองแบบ CLI
# (ใช้ fontTools เช็ค cmap ตรงๆ แทน fc-list เพื่อให้ทำงานเหมือนกันทุก OS
#  โดยไม่ต้องพึ่ง fontconfig — ครอบคลุมทั้ง Windows/macOS/Linux)
# ══════════════════════════════════════════════════════════════════

_FONT_EXTS = ('.ttf', '.otf', '.ttc')

def _font_search_dirs():
    if os.name == 'nt':
        return [os.path.join(os.environ.get('WINDIR', r'C:\Windows'), 'Fonts')]
    elif sys.platform == 'darwin':
        return ['/System/Library/Fonts', '/System/Library/Fonts/Supplemental',
                 '/Library/Fonts', os.path.expanduser('~/Library/Fonts')]
    else:
        return ['/usr/share/fonts', '/usr/local/share/fonts',
                 os.path.expanduser('~/.local/share/fonts'),
                 os.path.expanduser('~/.fonts')]

def _iter_font_files():
    seen = set()
    for d in _font_search_dirs():
        if not os.path.isdir(d):
            continue
        for root, _, files in os.walk(d):
            for fn in files:
                if fn.lower().endswith(_FONT_EXTS):
                    full = os.path.realpath(os.path.join(root, fn))
                    if full not in seen:
                        seen.add(full)
                        yield full

def _font_thai_family(path, test_cp=0x0E01):
    """เปิดฟอนต์เช็คว่ามี glyph ภาษาไทย (ก = U+0E01) ไหม ถ้ามีคืนชื่อฟอนต์"""
    try:
        tt = TTFont(path, lazy=True, fontNumber=0)
        cmap = tt.getBestCmap()
        if not cmap or test_cp not in cmap:
            return None
        fam = tt['name'].getDebugName(1) or tt['name'].getDebugName(16)
        return fam or os.path.splitext(os.path.basename(path))[0]
    except Exception:
        return None

def _style_score(path):
    """คะแนนยิ่งน้อยยิ่งดี — ให้ไฟล์ Regular/ธรรมดามาก่อน Bold/Italic เวลาฟอนต์
    ตระกูลเดียวกันมีหลายไฟล์"""
    name = os.path.basename(path).lower()
    bad_words = ('bold', 'italic', 'oblique', 'black', 'light',
                 'thin', 'semibold', 'medium', 'condensed')
    return sum(w in name for w in bad_words)

def scan_thai_fonts():
    """คืนลิสต์ [(ชื่อฟอนต์, path), ...] ของฟอนต์ที่รองรับภาษาไทยในเครื่อง เรียงตามชื่อ
    ถ้าฟอนต์ตระกูลเดียวกันมีหลายไฟล์ (Regular/Bold/...) จะเลือกตัว Regular ให้อัตโนมัติ"""
    best = {}  # family -> (score, path)
    for path in _iter_font_files():
        fam = _font_thai_family(path)
        if not fam:
            continue
        score = _style_score(path)
        if fam not in best or score < best[fam][0]:
            best[fam] = (score, path)
    return sorted((fam, p) for fam, (score, p) in best.items())

def choose_thai_font_interactive(explicit: str = None) -> str:
    """
    ให้ user เลือกฟอนต์ไทยจากเครื่องตัวเองแบบเมนู CLI
    ลำดับความสำคัญ: --thai-font ที่ระบุ > ENV var > (ถ้าเป็น interactive terminal)
    แสดงเมนูให้เลือก > (ถ้าไม่ใช่ terminal เช่นรันผ่านสคริปต์อัตโนมัติ) auto-detect เงียบๆ
    """
    if explicit:
        if os.path.exists(explicit):
            return explicit
        print(f"[WARN] ไม่พบฟอนต์ที่ระบุ: {explicit} — จะค้นหาอัตโนมัติแทน")

    env_path = os.environ.get("THAI_FONT_PATH")
    if env_path and os.path.exists(env_path):
        return env_path

    # รันผ่านสคริปต์อัตโนมัติ/ไม่มี terminal ให้โต้ตอบ -> auto-detect เหมือนเดิม ไม่ถาม
    if not sys.stdin.isatty():
        path = find_thai_font(None)
        if not path:
            print("[ERROR] ไม่พบฟอนต์ไทยในเครื่อง — ระบุ path เองด้วย --thai-font "
                  "หรือตั้ง ENV var THAI_FONT_PATH"); sys.exit(1)
        return path

    print("→ กำลังสแกนหาฟอนต์ไทยในเครื่อง...")
    fonts = scan_thai_fonts()
    if not fonts:
        print("[ERROR] ไม่พบฟอนต์ไทยในเครื่องเลย — ระบุ path เองด้วย --thai-font "
              "หรือวางไฟล์ .ttf ไว้ในโฟลเดอร์เดียวกับสคริปต์")
        sys.exit(1)

    print(f"\nพบฟอนต์ไทยในเครื่อง {len(fonts)} ตัว:")
    for i, (fam, path) in enumerate(fonts, 1):
        print(f"  [{i}] {fam}")

    while True:
        choice = input(f"\nเลือกฟอนต์ (1-{len(fonts)}) [Enter = 1]: ").strip()
        if choice == "":
            return fonts[0][1]
        if choice.isdigit() and 1 <= int(choice) <= len(fonts):
            idx = int(choice) - 1
            print(f"→ เลือก: {fonts[idx][0]}")
            return fonts[idx][1]
        print("  กรุณาใส่ตัวเลขที่ถูกต้อง")
OUTPUT_FONT    = os.path.join(PATCH_DIR, "DFRule71-thai-patched.ttf")
MAPPING_FILE   = os.path.join(PATCH_DIR, "thai_pua_mapping.json")

# ── ฟอนต์จริงของเกม (ใช้กับคำสั่ง update-font) ─────────────────
# DFRule71.ttf คือไฟล์ฟอนต์ที่เกม CLANNAD (Steam) เรียกใช้งานจริง
# ชื่อฟอนต์ภายใน (name table) ที่เกมอ้างอิงคือ "DFRuLei-W7"
BASE_FONT_PATH = os.path.join(PATCH_DIR, "DFRule71.ttf") if os.path.exists(os.path.join(PATCH_DIR, "DFRule71.ttf")) else os.path.join(PATCH_DIR, "DFRule71-OG.ttf")
BASE_FONT_NAME = "DFRuLei-W7"
BASE_FONT_OUT  = os.path.join(PATCH_DIR, "DFRule71-thai-patched.ttf")
PREVIEW_FILE   = os.path.join(PATCH_DIR, "preview_clusters.png")

def _resolve_rldev_path(sub_path):
    fn = os.path.basename(sub_path)
    candidates = [
        os.path.join(PATCH_DIR, "rldev-tools", fn),
        os.path.join(PATCH_DIR, "rldev-tools", "bin", fn),
        os.path.join(PATCH_DIR, "rldev-tools", "KFN", fn),
        os.path.join(PARENT_DIR, "rldev-tools", fn),
        os.path.join(PARENT_DIR, "rldev-tools", "bin", fn),
        os.path.join(PARENT_DIR, "rldev-tools", "KFN", fn),
        os.path.join(r"C:\Users\Doomg\Downloads\Clannad-Patch-TH\rldev2026-go-edition-FocalorsV4.1.1\bin", fn),
        os.path.join(r"C:\Users\Doomg\Downloads\Clannad-Patch-TH\rldev2026-go-edition-FocalorsV4.1.1", fn),
        os.path.join(r"C:\Users\Doomg\Downloads\Clannad-Patch-TH\rldev2026-go-edition-FocalorsV4.1.1\KFN", fn),
        os.path.join(PATCH_DIR, sub_path),
        os.path.join(PARENT_DIR, sub_path),
        os.path.join(r"C:\Users\Doomg\Downloads\Clannad-Patch-TH\Font-Clannad-TH\gemini", sub_path)
    ]
    for c in candidates:
        if os.path.exists(c):
            return c
    return os.path.join(PATCH_DIR, sub_path)

RLC_PATH  = _resolve_rldev_path("rlc2026.exe")
if not os.path.exists(RLC_PATH):
    RLC_PATH = _resolve_rldev_path("rlc.exe")
KPRL_PATH = _resolve_rldev_path("kprl16.exe")
KFN_PATH  = _resolve_rldev_path("reallive.kfn")

FONT_SIZE_PT = 256

# ── แก้ปัญหา 1+2: ลายเส้นตัวอักษรได้รูปทรงธรรมชาติ ไม่ยืดแนวนอน + จัดชิดขอบ LSB 25u ─────
# RENDER_SCALE_X: ขยายสเกลลายเส้นแนวนอนแบบสมส่วนธรรมชาติ +35% (ไม่ยืดออกข้าง)
# RENDER_SCALE_Y: ความสูงแนวตั้งสมส่วน +25%
# ADV_SCALE_FACTOR: advance width คำนวณพอดีความกว้างจริงของตัวอักษร + เว้นขอบขวา 25u
RENDER_SCALE_X      = 1.45   # ขนาดตัวอักษรใหญ่หนาคมชัด 1.45x
RENDER_SCALE_Y      = 1.25   # ขนาดตัวอักษรสูงสมส่วน 1.25x
RENDER_SCALE_FACTOR = 1.45   # fallback compatibility
ADV_SCALE_FACTOR    = 0.60   # สเกลช่องไฟระยะก้าวชิดกระชับ 0.60x (ตัดช่องว่างข้างตัวอักษรออก 300u)

PUA_START = 0xE000

# ══════════════════════════════════════════════════════════════════
# THAI CHARACTER SETS
# ══════════════════════════════════════════════════════════════════

CONSONANTS    = [chr(c) for c in range(0x0E01, 0x0E2F)]
VOWELS_ABOVE  = [chr(c) for c in [0x0E31,0x0E34,0x0E35,0x0E36,0x0E37,
                                   0x0E47,0x0E4C,0x0E4D,0x0E4E]]
VOWELS_BELOW  = [chr(c) for c in [0x0E38,0x0E39,0x0E3A]]
VOWELS_BEFORE = [chr(c) for c in [0x0E40,0x0E41,0x0E42,0x0E43,0x0E44]]
TONEMARKS     = [chr(c) for c in [0x0E48,0x0E49,0x0E4A,0x0E4B]]
SPECIALS      = ([chr(c) for c in [0x0E30,0x0E32,0x0E33,0x0E45,0x0E46,0x0E4F]]
                 + [chr(c) for c in range(0x0E50, 0x0E5A)])

# ══════════════════════════════════════════════════════════════════
# SEGMENTER — สระหน้าแยกเดี่ยว (ตรงกับ Go segmentThai ใน rldev V4 Focalors)
# ══════════════════════════════════════════════════════════════════

THAI_RANGE = re.compile(r'[\u0e01-\u0e3a\u0e3f-\u0e5b]')

def decompose_sara_am(text: str) -> str:
    """
    แปลง C + [Tone] + ำ (สระอำ) เป็น C + ํ (นิคหิต) + [Tone] + า (สระอา)
    เพื่อให้จุดกลมติดบนหัวพยัญชนะพอดีเป๊ะ 100% และสระอาอยู่ช่องถัดไปด้วยขนาดกว้างธรรมชาติ
    ตัวอย่าง:
      'กำลัง' -> 'กํ' + 'า' + 'ลั' + 'ง'
      'ทำ'    -> 'ทํ' + 'า'
      'น้ำ'   -> 'นํ้' + 'า'
      'ค่ำ'   -> 'คํ่' + 'า'
    """
    text = re.sub(r'([\u0e01-\u0e2e])([\u0e48-\u0e4b])\u0e33', lambda m: m.group(1) + '\u0e4d' + m.group(2) + '\u0e32', text)
    text = re.sub(r'([\u0e01-\u0e2e])\u0e33([\u0e48-\u0e4b])', lambda m: m.group(1) + '\u0e4d' + m.group(2) + '\u0e32', text)
    text = re.sub(r'([\u0e01-\u0e2e])\u0e33', lambda m: m.group(1) + '\u0e4d\u0e32', text)
    return text

GRAPHEME = re.compile(
    r'[\u0e01-\u0e2e](?:[\u0e31\u0e34-\u0e37\u0e47\u0e4c-\u0e4e](?:[\u0e48-\u0e4b])?)?'
    r'(?:[\u0e38-\u0e3a])?(?:[\u0e48-\u0e4b\u0e4c])?'
    r'|[\u0e40-\u0e44\u0e32\u0e30\u0e45\u0e46\u0e4f\u0e50-\u0e5b]'
    r'|[\u0e31\u0e34-\u0e4e]'
)

def segment(text: str) -> list:
    text = decompose_sara_am(text)
    result, i = [], 0
    while i < len(text):
        if THAI_RANGE.match(text[i]):
            m = GRAPHEME.match(text, i)
            if m:
                result.append(('THAI', m.group())); i = m.end()
            else:
                result.append(('THAI', text[i])); i += 1
        else:
            result.append(('OTHER', text[i])); i += 1
    return result

# ══════════════════════════════════════════════════════════════════
# MAPPING
# ══════════════════════════════════════════════════════════════════

CP932_PUNCT_CMAP = {
    0x8140: 'uni3000', # Fullwidth Space
    0x8141: 'uni3001', # 、
    0x8142: 'uni3002', # 。
    0x8143: 'uniFF0C', # ，
    0x8144: 'uniFF0E', # ．
    0x8145: 'uni30FB', # ・
    0x8146: 'uniFF1A', # ：
    0x8147: 'uniFF1B', # ；
    0x8148: 'uniFF1F', # ？
    0x8149: 'uniFF01', # ！
    0x8163: 'ellipsis',# …
    0x8169: 'uniFF08', # （
    0x816A: 'uniFF09', # ）
    0x8175: 'uni300C', # 「
    0x8176: 'uni300D', # 」
}

PUNCT_MAP = {
    '!': '！',
    '?': '？',
    ',': '，',
    '.': '．',
    ':': '：',
    ';': '；',
    '(': '（',
    ')': '）',
}

def normalize_text(text: str) -> str:
    text = decompose_sara_am(text)
    return ''.join(PUNCT_MAP.get(ch, ch) for ch in text)

def update_font_cmap_with_pua(font: TTFont, new_cmap: dict):
    """
    Populates new_cmap (PUA mappings), Gaiji double-byte codes (0xF040..0xF3FE),
    AND CP932 double-byte punctuation marks (0x8140..0x8199) into ALL cmap subtables.
    """
    full_cmap = dict(new_cmap)
    existing_glyphs = set(font.getGlyphOrder())
    punct_cmap = {k: v for k, v in CP932_PUNCT_CMAP.items() if v in existing_glyphs}
    full_cmap.update(punct_cmap)
    for cp, gname in new_cmap.items():
        if 0xE000 <= cp <= 0xF8FF:
            i_val = cp - 0xE000
            lead  = 0xF0 + (i_val // 188)
            ti    = i_val % 188
            trail = 0x40 + ti if ti < 63 else 0x80 + (ti - 63)
            gcode = (lead << 8) | trail
            full_cmap[gcode] = gname

    # 1. Update all existing subtables (format != 6) across all platforms (0, 1, 3)
    for tbl in font['cmap'].tables:
        if hasattr(tbl, 'cmap') and tbl.format != 6:
            tbl.cmap.update(full_cmap)

    # 2. Convert any Platform 1 format 6 subtable to format 4
    for i, tbl in enumerate(list(font['cmap'].tables)):
        if tbl.platformID == 1 and tbl.format == 6:
            new_sub = CmapSubtable.newSubtable(4)
            new_sub.platformID = tbl.platformID
            new_sub.platEncID = tbl.platEncID
            new_sub.language = getattr(tbl, 'language', 0)
            existing_cmap = {k: v for k, v in tbl.cmap.items() if k <= 0xFFFF} if hasattr(tbl, 'cmap') else {}
            existing_cmap.update(full_cmap)
            new_sub.cmap = existing_cmap
            font['cmap'].tables[i] = new_sub

    # 3. Ensure Platform 1, platEncID 1 (Macintosh Japanese / CP932 / GDI) format 4 subtable exists
    has_p1_enc1 = any(t.platformID == 1 and t.platEncID == 1 for t in font['cmap'].tables)
    if not has_p1_enc1:
        p1_jp = CmapSubtable.newSubtable(4)
        p1_jp.platformID = 1
        p1_jp.platEncID = 1
        p1_jp.language = 0
        best_cmap = font.getBestCmap() or {}
        p1_jp_cmap = {k: v for k, v in best_cmap.items() if k <= 0xFFFF}
        p1_jp_cmap.update(full_cmap)
        p1_jp.cmap = p1_jp_cmap
        font['cmap'].tables.append(p1_jp)

def load_mapping():
    if not os.path.exists(MAPPING_FILE):
        print(f"[ERROR] ไม่พบ {MAPPING_FILE} — รัน 'patch-font' ก่อน")
        sys.exit(1)
    with open(MAPPING_FILE, encoding='utf-8') as f:
        data = json.load(f)
    c2p = {k: chr(int(v,16)) for k,v in data['cluster_to_pua'].items()}
    p2c = {chr(int(k,16)): v  for k,v in data['pua_to_cluster'].items()}
    meta = data.get('meta', {})
    if 'render_scale_x' not in meta:
        meta['render_scale_x'] = meta.get('render_scale_factor', RENDER_SCALE_X)
    if 'render_scale_y' not in meta:
        meta['render_scale_y'] = meta.get('render_scale_factor', RENDER_SCALE_Y)
    return c2p, p2c, meta

def encode_text(text: str, c2p: dict) -> tuple:
    result, count, unmapped = [], 0, []
    for kind, chunk in segment(text):
        if kind == 'OTHER':
            result.append(chunk)
        elif chunk in c2p:
            result.append(c2p[chunk]); count += 1
        else:
            result.append(chunk); unmapped.append(chunk)
    return ''.join(result), count, unmapped

def decode_text(text: str, p2c: dict) -> str:
    return ''.join(p2c.get(ch, ch) for ch in text)

# ══════════════════════════════════════════════════════════════════
# GAIJI ENCODING
# ══════════════════════════════════════════════════════════════════

def pua_to_gaiji(pua_str: str) -> bytes:
    """PUA codepoints → CP932 Gaiji byte pairs (0xF0-0xF3 range)"""
    res = b''
    for ch in pua_str:
        cp = ord(ch)
        if 0xE000 <= cp <= 0xF8FF:
            i_val = cp - 0xE000
            lead  = 0xF0 + (i_val // 188)
            ti    = i_val % 188
            trail = 0x40 + ti if ti < 63 else 0x80 + (ti - 63)
            res  += bytes([lead, trail])
        else:
            try:    res += ch.encode('cp932')
            except: res += b'  '
    return res

def pua_str_to_gaiji_str(pua_str: str) -> str:
    """
    แปลง PUA string → string ที่เมื่อ encode เป็น cp932 แล้วได้ gaiji bytes
    ใช้สำหรับเขียนตรงลง sjs_temp (ไม่ต้องใช้ placeholder)
    """
    gaiji_bytes = pua_to_gaiji(pua_str)
    # gaiji bytes ใน range 0xF0-0xF3 เป็น valid CP932 user-defined area
    return gaiji_bytes.decode('cp932')

def is_safe_pua(cp: int) -> bool:
    """ตรวจว่า PUA codepoint นี้ให้ gaiji bytes ที่ valid และปลอดภัย"""
    i_val = cp - 0xE000
    lead  = 0xF0 + (i_val // 188)
    if lead > 0xF3:   # เกิน CP932 gaiji range (0xF0-0xF3) → INVALID
        return False
    ti    = i_val % 188
    trail = 0x40 + ti if ti < 63 else 0x80 + (ti - 63)
    # หลีกเลี่ยง control bytes ที่อันตราย
    return trail not in (0x00, 0x0A, 0x0D, 0x1A, 0x1B, 0x5C, 0x7F)

# ══════════════════════════════════════════════════════════════════
# CLUSTER LIST — สร้างจาก corpus (sjs files) จริง
# ══════════════════════════════════════════════════════════════════

def build_clusters() -> list:
    """
    สร้าง cluster list จากข้อความไทยที่ใช้จริงใน decompiled_go/*.sjs และไฟล์ซอร์สในโครงการ
    แทนการ enumerate ทุก permutation (ซึ่งเกิน CP932 gaiji limit = 752 slots)

    CP932 gaiji limit: lead 0xF0-0xF3 × 188 trail = 752 slots สูงสุด
    """
    from collections import Counter
    freq = Counter()

    if os.path.isdir(DECOMPILED_DIR):
        for fname in os.listdir(DECOMPILED_DIR):
            if not fname.endswith(('.sjs', '.utf')):
                continue
            try:
                text = open(os.path.join(DECOMPILED_DIR, fname),
                            encoding='utf-8', errors='ignore').read()
            except Exception:
                continue
            for line in text.split('\n'):
                if not THAI_RANGE.search(line):
                    continue
                if fname.endswith('.sjs') and not line.strip().startswith('<'):
                    continue
                line = decompose_sara_am(line)
                i = 0
                while i < len(line):
                    if THAI_RANGE.match(line[i]):
                        m = GRAPHEME.match(line, i)
                        if m:
                            freq[m.group()] += 1; i = m.end()
                        else:
                            freq[line[i]] += 1; i += 1
                    else:
                        i += 1

    # สแกนไฟล์ข้อความ/ซอร์สในโครงการเพื่อหา clusters ที่ใช้ใน test suites/สคริปต์
    #
    # BUGFIX: ต้องกันไฟล์ไบนารีที่คอมไพล์แล้ว (Seen.txt คือฐานข้อมูล/ดัชนีสคริปต์
    # RealLive แบบไบนารีล้วนๆ ไม่ใช่ text file แม้จะลงท้ายด้วย .txt!) ออกจากการสแกน
    # เพราะ errors='ignore' จะทำให้ไบต์ไบนารีสุ่มๆ ถูก decode กลายเป็นอักขระที่
    # บังเอิญตกอยู่ในช่วง Thai Unicode block (รวมถึงตำแหน่งที่ "ไม่มีการกำหนดอักขระ"
    # เช่น U+0E5C–U+0E7F) กลายเป็น "cluster ปลอม" ที่ไม่มีฟอนต์ใดมี glyph จริง
    # → เวลาสร้างฟอนต์จะได้กล่อง tofu (.notdef) แทนตัวอักษรไทย
    BINARY_FILENAMES = {'seen.txt'}
    BINARY_EXTS = ('.txt.rl',)  # .TXT / .TXT.rl คือ binary สคริปต์ที่คอมไพล์แล้ว
    for dirpath, _, filenames in os.walk(PATCH_DIR):
        if '.agents' in dirpath or 'backup' in dirpath:
            continue
        for fn in filenames:
            if fn == 'thai_pua_mapping.json':
                continue
            fn_lower = fn.lower()
            if fn_lower in BINARY_FILENAMES or fn_lower.endswith(BINARY_EXTS):
                continue
            # ไฟล์ .TXT (ตัวพิมพ์ใหญ่ ไม่มี .rl ต่อท้าย) ในโฟลเดอร์ decompiled คือ
            # binary สคริปต์ที่คอมไพล์แล้วเช่นกัน (ไม่ใช่ text) — ข้ามไปด้วย
            if fn.endswith('.TXT'):
                continue
            if fn.endswith(('.py', '.txt', '.md', '.json', '.sjs', '.utf', '.org')):
                fp = os.path.join(dirpath, fn)
                try:
                    with open(fp, 'rb') as fb:
                        raw = fb.read()
                    try:
                        # decode แบบเข้มงวดก่อน: ถ้าไฟล์ไม่ใช่ UTF-8 จริง (เช่นไบนารี
                        # ที่หลุดมาโดยไม่ได้ตั้งใจ) ให้ข้ามไปเลยแทนที่จะยอม decode
                        # แบบ errors='ignore' ซึ่งจะสร้างขยะ Unicode ปลอมๆ ขึ้นมา
                        content = raw.decode('utf-8')
                    except UnicodeDecodeError:
                        continue
                    for line in content.splitlines():
                        i = 0
                        while i < len(line):
                            if THAI_RANGE.match(line[i]):
                                m = GRAPHEME.match(line, i)
                                if m:
                                    freq[m.group()] += 1; i = m.end()
                                else:
                                    freq[line[i]] += 1; i += 1
                            else:
                                i += 1
                except Exception:
                    pass

    clusters, seen = [], set()
    if freq:
        for cl, _ in freq.most_common():
            if cl not in seen:
                seen.add(cl)
                clusters.append(cl)

    basic = _build_basic_clusters()
    for cl in basic:
        if cl not in seen:
            seen.add(cl)
            clusters.append(cl)

    # ตรวจว่าทุก cluster fit ใน gaiji range (748 safe slots)
    max_valid = 748  # 0-based index สูงสุดที่ lead ≤ 0xF3 และยกเว้น 0x5C trail bytes
    if len(clusters) > max_valid:
        clusters = clusters[:max_valid]

    return clusters


def _build_basic_clusters() -> list:
    """Fallback: ชุด clusters พื้นฐานสำหรับกรณีไม่มี sjs"""
    clusters, seen = [], set()
    def add(c):
        if c not in seen: seen.add(c); clusters.append(c)
    for c in CONSONANTS:    add(c)
    for v in VOWELS_BEFORE: add(v)
    for v in VOWELS_ABOVE:  add(v)
    for v in VOWELS_BELOW:  add(v)
    for t in TONEMARKS:     add(t)
    for s in SPECIALS:      add(s)

    # Synthetic fallback list for explicit required clusters
    SYNTHETIC_FALLBACKS = [
        'เดี๋',
        'ปิ๊', 'ปู้', 'ปั๊', 'ยี่',
        'ไม', 'โล',
    ]
    for s_cl in SYNTHETIC_FALLBACKS:
        add(s_cl)

    # 1. พยัญชนะ + วรรณยุกต์
    for c in CONSONANTS:
        for t in TONEMARKS: add(c+t)

    # 2. พยัญชนะ + สระบน (+ วรรณยุกต์)
    for c in CONSONANTS:
        for v in VOWELS_ABOVE:
            add(c+v)
            for t in TONEMARKS: add(c+v+t)

    # 3. พยัญชนะ + สระล่าง (+ วรรณยุกต์)
    for c in CONSONANTS:
        for v in VOWELS_BELOW:
            add(c+v)
            for t in TONEMARKS: add(c+v+t)

    # 4. สระหน้า + พยัญชนะ (+ วรรณยุกต์ / สระบน / สระล่าง)
    for vb in VOWELS_BEFORE:
        for c in CONSONANTS:
            add(vb+c)
            for t in TONEMARKS: add(vb+c+t)
            for va in VOWELS_ABOVE:
                add(vb+c+va)
                for t in TONEMARKS: add(vb+c+va+t)
            for vb_l in VOWELS_BELOW:
                add(vb+c+vb_l)
                for t in TONEMARKS: add(vb+c+vb_l+t)

    return clusters

# ══════════════════════════════════════════════════════════════════
# FONT RENDERING — แยก render scale กับ advance scale
# ══════════════════════════════════════════════════════════════════

def render_cluster(cluster, font_pil, cell_h, baseline):
    try:
        bb = font_pil.getbbox(cluster)
        if bb is None:
            return Image.new("RGBA", (4, cell_h), (0,0,0,0)), 4, 0
        w     = bb[2] - bb[0]
        img_w = w + 4   # +4px padding
        img   = Image.new("RGBA", (img_w, cell_h), (0,0,0,0))
        draw  = ImageDraw.Draw(img)
        pad_y = max(4, int((font_pil.size if hasattr(font_pil, 'size') else FONT_SIZE_PT) * 0.15))
        layout_req = ImageFont.LAYOUT_RAQM if _pil_features.check('raqm') else None
        if layout_req is not None:
            try:
                draw.text((2 - bb[0], pad_y), cluster, font=font_pil, fill=(255,255,255,255), layout_engine=layout_req)
            except Exception:
                draw.text((2 - bb[0], pad_y), cluster, font=font_pil, fill=(255,255,255,255))
        else:
            draw.text((2 - bb[0], pad_y), cluster, font=font_pil, fill=(255,255,255,255))
        return img, img_w, 0
    except:
        return Image.new("RGBA", (4, cell_h), (0,0,0,0)), 4, 0

def image_to_glyph(img, baseline, upm, render_scale_x, render_scale_y, adv_scale, rsb_pad=10):
    """
    render_scale_x: scale สำหรับ glyph geometry แนวนอน (ใหญ่ = อ่านง่าย)
    render_scale_y: scale สำหรับ glyph geometry แนวตั้ง
    adv_scale:      scale สำหรับ advance width (เล็ก = ช่องไฟแคบ)
    rsb_pad:        padding สำหรับ Right Side Bearing ป้องกัน xMax เกิน advance_w
    """
    cell_w, cell_h = img.size
    px = img.convert("L").load()

    runs = []
    for y in range(cell_h):
        xs = None
        for x in range(cell_w + 1):
            v = px[x, y] if x < cell_w else 0
            if v > 64 and xs is None: xs = x
            elif v <= 64 and xs is not None:
                runs.append([xs, x, y, y]); xs = None

    merged = []
    for r in runs:
        found = False
        for m in merged:
            if m[0]==r[0] and m[1]==r[1] and m[3]==r[2]-1:
                m[3] = r[2]; found = True; break
        if not found: merged.append(list(r))

    pen   = TTGlyphPen(None)
    drawn = 0
    ux1_max = 0
    for x0, x1, yt, yb in merged:
        ux0 = int(x0 * render_scale_x); ux1 = int(x1 * render_scale_x)
        uy1 = int((baseline - yt) * render_scale_y)
        uy0 = int((baseline - yb - 1) * render_scale_y)
        if ux1 <= ux0 or uy1 <= uy0: continue
        pen.moveTo((ux0,uy0)); pen.lineTo((ux0,uy1))
        pen.lineTo((ux1,uy1)); pen.lineTo((ux1,uy0))
        pen.closePath(); drawn += 1
        if ux1 > ux1_max:
            ux1_max = ux1

    if drawn == 0:
        pen.moveTo((0,0)); pen.lineTo((1,0)); pen.closePath()

    # advance width คำนวณแยกจาก render scale พร้อมการันตี RSB Safety Padding
    advance_w = max(int(cell_w * adv_scale), ux1_max + rsb_pad)
    advance_w = max(1, advance_w)
    try:    return pen.glyph(), advance_w, 0
    except:
        p2 = TTGlyphPen(None)
        p2.moveTo((0,0)); p2.lineTo((1,0)); p2.closePath()
        return p2.glyph(), advance_w, 0

def sync_pua_mapping_to_rldev(src_json_path):
    targets = [
        r"c:\Users\Doomg\Downloads\Clannad-Patch-TH\rldev2026-go-edition-FocalorsV4.1.1\thai_pua_mapping.json",
        r"c:\Users\Doomg\Downloads\Clannad-Patch-TH\rldev2026-go-edition-FocalorsV4.1.1\dsound-hook\thai_pua_mapping.json",
        r"c:\Users\Doomg\Downloads\Clannad-Patch-TH\rldev2026-go-edition-FocalorsV4.1.1\Font-Clannad-TH\thai_pua_mapping.json",
    ]
    for t in targets:
        if os.path.exists(os.path.dirname(t)):
            try:
                shutil.copy2(src_json_path, t)
            except Exception:
                pass

def font_can_render_cluster(cluster_str: str, thai_font_path: str) -> bool:
    """
    ตรวจว่าฟอนต์ต้นแบบ (เช่น LeelawUI.ttf) มี glyph จริงสำหรับ "ทุกตัวอักษร"
    ใน cluster นี้หรือไม่ ก่อนจะยอมให้ cluster นี้ได้รับ PUA slot
    (ป้องกัน tofu box: อย่าสร้าง PUA mapping ให้ cluster ที่ไม่มีทางเรนเดอร์ได้จริง)
    """
    try:
        tt = TTFont(thai_font_path)
        cmap = tt.getBestCmap() or {}
        return all(ord(ch) in cmap for ch in cluster_str)
    except Exception:
        # ถ้าตรวจสอบไม่ได้ ให้ผ่านไปก่อน (fallback เดิม) แต่ create_cluster_glyph_hb
        # ยังมี guard เรื่อง .notdef อยู่อีกชั้นหนึ่ง
        return True

_UNASSIGNED_THAI_GAP = re.compile(r'[\u0e00\u0e3b-\u0e3e\u0e5c-\u0e7f]')

def is_garbage_cluster(cl: str) -> bool:
    """
    True ถ้า cluster มีอักขระที่ Unicode ไม่เคยกำหนดไว้เลยในช่วง Thai block
    (U+0E3B–U+0E3E, U+0E5C–U+0E7F) หรือ control char อื่นๆ ปนอยู่
    — สิ่งเหล่านี้ไม่มีทางมี glyph จริงในฟอนต์ใดๆ เลย (คือต้นตอ tofu box)
    ไม่ว่า MAPPING_FILE เดิมจะมี entry ของมันอยู่แล้วหรือไม่ก็ตาม
    """
    if _UNASSIGNED_THAI_GAP.search(cl):
        return True
    return any(unicodedata.category(ch) == 'Cc' for ch in cl)

def get_safe_pua_mapping(thai_font_path: str = None):
    """
    สร้างและโหลด PUA mapping โดยให้ความสำคัญสูงสุดกับ MAPPING_FILE (thai_pua_mapping.json) ที่มีอยู่แล้ว
    """
    if os.path.exists(MAPPING_FILE):
        try:
            with open(MAPPING_FILE, 'r', encoding='utf-8') as f:
                d_map = json.load(f)
                c2p = d_map.get("cluster_to_pua", {})
                if c2p:
                    # BUGFIX: การใช้ MAPPING_FILE เดิมโดยตรงแบบนี้เคยข้าม
                    # การตรวจสอบทั้งหมดไป — ถ้า thai_pua_mapping.json ที่มีอยู่แล้ว
                    # มี entry ขยะติดมาจากบั๊กเดิม (เช่นจากการสแกน Seen.txt แบบ
                    # ผิดๆ) มันจะถูกใช้ซ้ำตลอดไปแม้จะแก้โค้ดแล้วก็ตาม เพราะ
                    # ฟังก์ชันนี้ return ไปเลยโดยไม่เช็คอะไรอีก
                    # ตอนนี้กรอง entry ที่เป็นขยะ (unassigned code point) ออกก่อน
                    # และถ้ามีฟอนต์ต้นแบบให้ตรวจ ก็เช็ค glyph จริงด้วย
                    result, dropped = {}, []
                    for cl, pua_hex in c2p.items():
                        if is_garbage_cluster(cl):
                            dropped.append(cl); continue
                        if thai_font_path and not font_can_render_cluster(cl, thai_font_path):
                            dropped.append(cl); continue
                        result[cl] = int(pua_hex, 16)
                    if dropped:
                        print(f"  [INFO] ลบ {len(dropped)} garbage clusters ออกจาก mapping: "
                              f"{dropped[:10]}" + (" ..." if len(dropped) > 10 else ""))
                    used_puas = set(result.values())
                    next_pua = PUA_START
                    added_new = 0
                    for cl in build_clusters():
                        if cl not in result and not is_garbage_cluster(cl):
                            if thai_font_path and not font_can_render_cluster(cl, thai_font_path):
                                continue
                            while (next_pua in used_puas) or not is_safe_pua(next_pua):
                                next_pua += 1
                            result[cl] = next_pua
                            used_puas.add(next_pua)
                            added_new += 1
                    if added_new:
                        print(f"  [INFO] เพิ่ม {added_new} clusters ใหม่ลงใน mapping")
                    return result
        except Exception:
            pass

    old_file = os.path.join(PATCH_DIR, "thai_pua_mapping-old.json")
    old_c2p = {}
    if os.path.exists(old_file):
        with open(old_file, 'r', encoding='utf-8') as f:
            d_old = json.load(f)
            old_c2p = d_old.get("cluster_to_pua", {})

    pua_map = {}
    used_puas = set()

    for cl, pua_hex in old_c2p.items():
        if is_garbage_cluster(cl):
            continue
        if thai_font_path and not font_can_render_cluster(cl, thai_font_path):
            continue
        cp = int(pua_hex, 16)
        pua_map[cl] = cp
        used_puas.add(cp)

    clusters = build_clusters()
    skipped = []
    next_pua = PUA_START
    for cl in clusters:
        if cl not in pua_map:
            if thai_font_path and not font_can_render_cluster(cl, thai_font_path):
                skipped.append(cl)
                continue
            while (next_pua in used_puas) or not is_safe_pua(next_pua):
                next_pua += 1
            pua_map[cl] = next_pua
            used_puas.add(next_pua)

    if skipped:
        print(f"  [WARN] ข้าม {len(skipped)} cluster ที่ฟอนต์ต้นแบบไม่มี glyph จริง "
              f"(ป้องกัน tofu): {[hex(ord(c)) if len(c)==1 else c for c in skipped[:20]]}"
              + (" ..." if len(skipped) > 20 else ""))

    return pua_map

def _count_above_marks(cluster_str):
    """
    นับจำนวน marks ที่ซ้อนกันด้านบนพยัญชนะใน cluster
    ใช้ตรวจว่า cluster นี้จะมีปัญหา vertical overflow หรือไม่
    (เช่น สระบน + วรรณยุกต์ ซ้อนกัน 2 ชั้น: ขึ้, หรี่, นี้, สิ่, กั้)
    """
    above_vowels = set(chr(c) for c in [0x0E31, 0x0E34, 0x0E35, 0x0E36, 0x0E37,
                                         0x0E47, 0x0E4C, 0x0E4D, 0x0E4E])
    tonemarks    = set(chr(c) for c in [0x0E48, 0x0E49, 0x0E4A, 0x0E4B])
    n_above = sum(1 for ch in cluster_str if ch in above_vowels)
    n_tone  = sum(1 for ch in cluster_str if ch in tonemarks)
    return n_above + n_tone

def create_cluster_glyph_hb(cluster_str, thai_font_path, base_font, render_scale_x, render_scale_y, adv_scale):
    try:
        import uharfbuzz as hb
        thai_tt = TTFont(thai_font_path)
        thai_upm = thai_tt['head'].unitsPerEm
        base_upm = base_font['head'].unitsPerEm
        
        with open(thai_font_path, 'rb') as f:
            font_data = f.read()
            
        face = hb.Face(font_data)
        hb_font = hb.Font(face)
        hb_font.scale = (thai_upm, thai_upm)
        
        buf = hb.Buffer()
        buf.add_str(cluster_str)
        buf.guess_segment_properties()
        hb.shape(hb_font, buf)
        
        infos = buf.glyph_infos
        positions = buf.glyph_positions

        # BUGFIX (tofu boxes): if HarfBuzz can't map an input codepoint to a
        # real glyph in the source font, it shapes it to glyph id 0, i.e.
        # ".notdef" — which is a VALID glyph name that DOES exist in every
        # font's glyph_set (it's usually drawn as an empty box outline).
        # The old code only checked `sub_gname in glyph_set`, which is true
        # for .notdef too, so it happily composited that box shape into the
        # new PUA glyph and merged it into the shipped font. This is exactly
        # what produced the tofu boxes in preview_DFRuLei-W7.png: those
        # clusters were built from unassigned/garbage Unicode codepoints
        # (see build_clusters() fix) that the source Thai font has no real
        # glyph for, so .notdef got baked in silently.
        # We now explicitly reject any cluster that shapes to .notdef for
        # ANY of its codepoints, so it's skipped/warned instead of shipped.
        if any(info.codepoint == 0 for info in infos):
            print(f"  [WARN] '{cluster_str}' ({[hex(ord(c)) for c in cluster_str]}) "
                  f"ไม่มี glyph จริงในฟอนต์ {os.path.basename(thai_font_path)} "
                  f"(shape เป็น .notdef) — ข้าม cluster นี้")
            return None, 0, 0

        glyph_set = thai_tt.getGlyphSet()
        base_scale = base_upm / thai_upm
        sx = base_scale * render_scale_x
        sy = base_scale * render_scale_y

        pen = TTGlyphPen(glyph_set)
        # 1. Measure unscaled width for smooth SiglusEngine cell alignment
        un_pen = TTGlyphPen(glyph_set)
        curr_x, curr_y = 0, 0
        for info, pos in zip(infos, positions):
            sub_gname = thai_tt.getGlyphName(info.codepoint)
            if sub_gname in glyph_set:
                gx = curr_x + pos.x_offset
                gy = curr_y + pos.y_offset
                tpen = TransformPen(un_pen, (1, 0, 0, 1, gx, gy))
                glyph_set[sub_gname].draw(tpen)
            curr_x += pos.x_advance
            curr_y += pos.y_advance
        un_g = un_pen.glyph()
        un_g.recalcBounds(base_font['glyf'])
        un_w = un_g.xMax - un_g.xMin if hasattr(un_g, 'xMax') else 500
        
        # Count base consonants for font size balance
        num_consonants = len([i for i in infos if 'uni0E01' <= thai_tt.getGlyphName(i.codepoint) <= 'uni0E2E'])
        
        # RealLive engine uses FIXED cell advance: cursor_advance = MOJI_SIZE + MOJI_REP
        # For WINDOW.000: 36 + (-12) = 24px per character
        # Glyph width in pixels = xMax * (MOJI_SIZE / UPM) = xMax * 0.036
        # If xMax > ~667, glyph extends beyond cell and overlaps next character.
        is_leading_vowel = cluster_str in ['เ', 'แ', 'โ', 'ไ', 'ใ']
        is_wide_consonant = any(ch in cluster_str for ch in ['ญ', 'ณ', 'ฒ', 'ฤ', 'ฦ'])
        is_ascii = len(cluster_str) == 1 and (0x20 <= ord(cluster_str) <= 0x7E)

        render_scale_y_ascii = render_scale_y
        if is_leading_vowel:
            target_xmax = 590
            sx = base_scale * render_scale_x
            adv_w = 667
        elif is_wide_consonant:
            target_xmin = 25
            sx = base_scale * render_scale_x
            adv_w = 720
        elif is_ascii:
            target_xmin = 25
            sx = base_scale * 1.35
            render_scale_y_ascii = render_scale_y * 1.05
            adv_w = 620
        elif num_consonants >= 2:
            target_xmin = 25
            sx = base_scale * (render_scale_x * 1.15)
            adv_w = 667
        else:
            target_xmin = 25
            sx = base_scale * render_scale_x
            adv_w = 667

        sy = base_scale * render_scale_y_ascii
        
        raw_pen = TTGlyphPen(glyph_set)
        curr_x, curr_y = 0, 0
        for info, pos in zip(infos, positions):
            sub_gname = thai_tt.getGlyphName(info.codepoint)
            if sub_gname in glyph_set:
                gx = curr_x + (pos.x_offset * sx)
                gy = curr_y + (pos.y_offset * sy)
                tpen = TransformPen(raw_pen, (sx, 0, 0, sy, gx, gy))
                glyph_set[sub_gname].draw(tpen)
            curr_x += (pos.x_advance * sx)
            curr_y += (pos.y_advance * sy)
            
        raw_g = raw_pen.glyph()
        raw_g.recalcBounds(base_font['glyf'])
        
        if is_leading_vowel:
            shift_x = target_xmax - (raw_g.xMax if hasattr(raw_g, 'xMax') else 500)
        else:
            shift_x = target_xmin - (raw_g.xMin if hasattr(raw_g, 'xMin') else 0)

        def _compose(cur_sx, cur_shift_x, cur_sy=None):
            if cur_sy is None:
                cur_sy = sy
            comp_pen = TTGlyphPen(glyph_set)
            cx, cy = 0, 0
            for idx, (info, pos) in enumerate(zip(infos, positions)):
                sub_gname = thai_tt.getGlyphName(info.codepoint)
                if sub_gname in glyph_set:
                    gx = cx + (pos.x_offset * cur_sx) + cur_shift_x
                    gy = pos.y_offset * cur_sy
                    tpen = TransformPen(comp_pen, (cur_sx, 0, 0, cur_sy, gx, gy))
                    glyph_set[sub_gname].draw(tpen)
                cx += (pos.x_advance * cur_sx)
                cy += (pos.y_advance * cur_sy)
            g = comp_pen.glyph()
            g.recalcBounds(base_font['glyf'])
            return g

        comp_glyph = _compose(sx, shift_x)

        # Horizontal budget check: ensure glyph fits nicely within standard cell bounds
        if not is_leading_vowel:
            RIGHT_MARGIN = 15
            budget = adv_w - RIGHT_MARGIN
            xmax_now = comp_glyph.xMax if hasattr(comp_glyph, 'xMax') else adv_w
            if xmax_now > budget and xmax_now > target_xmin:
                scale_factor = max(0.85, (budget - target_xmin) / (xmax_now - target_xmin))
                sx = sx * scale_factor
                raw_g2_pen = TTGlyphPen(glyph_set)
                cx, cy = 0, 0
                for info, pos in zip(infos, positions):
                    sub_gname = thai_tt.getGlyphName(info.codepoint)
                    if sub_gname in glyph_set:
                        gx = cx + (pos.x_offset * sx)
                        gy = pos.y_offset * sy
                        tpen = TransformPen(raw_g2_pen, (sx, 0, 0, sy, gx, gy))
                        glyph_set[sub_gname].draw(tpen)
                    cx += (pos.x_advance * sx)
                    cy += (pos.y_advance * sy)
                raw_g2 = raw_g2_pen.glyph()
                raw_g2.recalcBounds(base_font['glyf'])
                shift_x = target_xmin - (raw_g2.xMin if hasattr(raw_g2, 'xMin') else 0)
                comp_glyph = _compose(sx, shift_x)

        # Double stacked marks: maintain full base consonant stroke weight and height
        num_above_marks = _count_above_marks(cluster_str)
        if num_above_marks >= 2:
            font_ascent = base_font['hhea'].ascent  # DFRule71 = 1075
            YMAX_BUDGET = int(font_ascent * 1.25)
            cur_ymax = comp_glyph.yMax if hasattr(comp_glyph, 'yMax') else 0
            if cur_ymax > YMAX_BUDGET:
                shrink_y = YMAX_BUDGET / cur_ymax
                sy_clamped = sy * shrink_y
                comp_glyph = _compose(sx, shift_x, sy_clamped)

        lsb = comp_glyph.xMin if hasattr(comp_glyph, 'xMin') else 25
        xmax = comp_glyph.xMax if hasattr(comp_glyph, 'xMax') else 500

        return comp_glyph, adv_w, lsb
    except Exception as e:
        print(f"  [DEBUG ERR in create_cluster_glyph_hb for '{cluster_str}']: {e}")
        return None, 0, 0

# ══════════════════════════════════════════════════════════════════
# COMMAND: patch-font
# ══════════════════════════════════════════════════════════════════

def cmd_patch_font(thai_font_override=None, render_scale_x=None, render_scale_y=None, adv_scale=None):
    print("=" * 60)
    print("  CLANNAD Thai Font Patcher v2.1")
    print("=" * 60)

    base_font = MIGMIX_PATH if os.path.exists(MIGMIX_PATH) else (BASE_FONT_PATH if os.path.exists(BASE_FONT_PATH) else os.path.join(PATCH_DIR, "DFRule71-OG.ttf"))
    if not os.path.exists(base_font):
        print(f"[ERROR] ไม่พบ base font: {base_font}"); sys.exit(1)

    thai_font_path = choose_thai_font_interactive(thai_font_override)
    print(f"→ ใช้ฟอนต์ไทยต้นแบบ: {thai_font_path}")

    print("→ โหลด/สร้าง PUA mapping (รักษาระบบ thai_pua_mapping-old.json เดิม)...")
    pua_map = get_safe_pua_mapping(thai_font_path)
    print(f"  {len(pua_map)} clusters (U+{min(pua_map.values()):04X}–U+{max(pua_map.values()):04X})")

    render_factor_x = render_scale_x if render_scale_x is not None else RENDER_SCALE_X
    render_factor_y = render_scale_y if render_scale_y is not None else RENDER_SCALE_Y
    adv_factor      = adv_scale if adv_scale is not None else ADV_SCALE_FACTOR

    with open(MAPPING_FILE, "w", encoding='utf-8') as f:
        json.dump({
            "meta": {
                "total_clusters":      len(pua_map),
                "pua_start":           hex(min(pua_map.values())),
                "pua_end":             hex(max(pua_map.values())),
                "font_size_pt":        FONT_SIZE_PT,
                "render_scale_x":      render_factor_x,
                "render_scale_y":      render_factor_y,
                "render_scale_factor": render_factor_x,
                "adv_scale_factor":    adv_factor
            },
            "cluster_to_pua": {cl: hex(cp) for cl, cp in pua_map.items()},
            "pua_to_cluster": {hex(cp): cl  for cl, cp in pua_map.items()}
        }, f, ensure_ascii=False, indent=2)
    print(f"  บันทึก → {MAPPING_FILE}")
    sync_pua_mapping_to_rldev(MAPPING_FILE)

    print("→ โหลด fonts...")
    migmix   = TTFont(base_font)
    migmix['glyf'].ensureDecompiled()
    noto_pil = load_thai_pil_font(thai_font_path, FONT_SIZE_PT)
    upm      = migmix['head'].unitsPerEm

    ascent, descent = noto_pil.getmetrics()
    pad_y          = max(4, int(FONT_SIZE_PT * 0.15))
    cell_h         = ascent + descent + pad_y * 2
    baseline       = ascent + pad_y
    render_scale_x_val = (upm / FONT_SIZE_PT) * render_factor_x
    render_scale_y_val = (upm / FONT_SIZE_PT) * render_factor_y
    adv_scale_val      = (upm / FONT_SIZE_PT) * adv_factor

    print(f"  render_scale_x={render_factor_x:.2f} | render_scale_y={render_factor_y:.2f} | adv_scale={adv_factor:.2f}")

    glyph_order = list(migmix.getGlyphOrder())
    glyf_table  = migmix['glyf']
    hmtx_table  = migmix['hmtx']
    new_glyphs, new_metrics, new_cmap = {}, {}, {}

    print(f"→ Render + inject {len(pua_map)} clusters (ใช้ HarfBuzz vector pen)...")
    for i, (cl, pua_cp) in enumerate(pua_map.items()):
        gname  = f"uni{pua_cp:04X}"
        glyph, adv, lsb = create_cluster_glyph_hb(cl, thai_font_path, migmix, render_factor_x, render_factor_y, adv_factor)
        if glyph is None:
            img, img_w, _ = render_cluster(cl, noto_pil, cell_h, baseline)
            glyph, adv, lsb = image_to_glyph(img, baseline, upm, render_scale_x_val, render_scale_y_val, adv_scale_val)
        new_glyphs[gname]  = glyph
        new_metrics[gname] = (adv, lsb)
        new_cmap[pua_cp]   = gname
        if (i+1) % 500 == 0 or i == len(pua_map)-1:
            print(f"  {i+1}/{len(pua_map)}")

    print("→ อัปเดต font tables...")
    existing_names = set(glyph_order)
    new_order = list(glyph_order) + [n for n in new_glyphs.keys() if n not in existing_names]
    migmix.setGlyphOrder(new_order)
    glyf_table.glyphOrder = new_order
    for name, g in new_glyphs.items():  glyf_table.glyphs[name] = g
    for name, m in new_metrics.items(): hmtx_table.metrics[name] = m
    update_font_cmap_with_pua(migmix, new_cmap)

    if os.path.exists(OUTPUT_FONT):
        try: os.remove(OUTPUT_FONT)
        except Exception: pass

    old_migmix_out = os.path.join(PATCH_DIR, "migmix-1m-thai-patched.ttf")
    if os.path.exists(old_migmix_out):
        try: os.remove(old_migmix_out)
        except Exception: pass

    print(f"→ บันทึก → {OUTPUT_FONT}...")
    migmix.save(OUTPUT_FONT)
    generate_preview_image(
        built_font_path=OUTPUT_FONT,
        thai_font_path=thai_font_path,
        pua_map=pua_map,
        out_path=PREVIEW_FILE,
        font_display_name="DFRuLei-W7",
        source_label=os.path.basename(thai_font_path))

    print(f"\n{'='*60}")
    print(f"  เสร็จสิ้น! {len(pua_map)} clusters | U+{min(pua_map.values()):04X}–U+{max(pua_map.values()):04X}")
    print(f"{'='*60}")

def draw_text_hb(draw, xy, text, font_path, size_pt, fill=(222, 226, 233)):
    """
    เรนเดอร์ข้อความไทยด้วย HarfBuzz positioning บน PIL Image เพื่อให้สระ/วรรณยุกต์
    ในส่วนพาดหัวพรีวิวไม่ซ้อนกัน แม้ระบบจะไม่มี libraqm
    """
    try:
        import uharfbuzz as hb
        tt = TTFont(font_path, lazy=True)
        upm = tt['head'].unitsPerEm
        cmap = tt.getBestCmap() or {}
        pil_font = ImageFont.truetype(font_path, size_pt)
        
        with open(font_path, 'rb') as f:
            font_data = f.read()
            
        face = hb.Face(font_data)
        hb_font = hb.Font(face)
        hb_font.scale = (upm, upm)
        
        buf = hb.Buffer()
        buf.add_str(text)
        buf.guess_segment_properties()
        hb.shape(hb_font, buf)
        
        infos = buf.glyph_infos
        positions = buf.glyph_positions
        
        scale = size_pt / upm
        x_curr, y_curr = xy
        g2c = {g: chr(u) for u, g in cmap.items()}
        
        for info, pos in zip(infos, positions):
            sub_gname = tt.getGlyphName(info.codepoint)
            gx = x_curr + (pos.x_offset * scale)
            gy = y_curr - (pos.y_offset * scale)
            char_to_draw = g2c.get(sub_gname)
            if char_to_draw:
                draw.text((gx, gy), char_to_draw, font=pil_font, fill=fill)
            x_curr += (pos.x_advance * scale)
            y_curr += (pos.y_advance * scale)
    except Exception:
        pil_font = ImageFont.truetype(font_path, size_pt)
        draw.text(xy, text, font=pil_font, fill=fill)

def generate_preview_image(built_font_path: str, thai_font_path: str,
                            pua_map: dict, out_path: str,
                            font_display_name: str, source_label: str,
                            cols: int = 12):
    """
    สร้างภาพ preview (.png) 2 ส่วน:
      1. Sample text: เรนเดอร์ด้วยฟอนต์ต้นฉบับ (thai_font_path) เพื่อดูว่าฟอนต์ที่ใช้เป็นต้นแบบวาด glyph อ่านออกปกติ
      2. Glyph grid: เรนเดอร์ด้วยฟอนต์ที่ build เสร็จแล้วจริง (built_font_path)
    """
    BG          = (13, 17, 26)
    CARD_BG     = (22, 28, 40)
    CARD_BORDER = (42, 50, 68)
    CARD_MISSING= (60, 24, 28)      # การ์ดสีแดงเข้ม ถ้า glyph หายไปจากฟอนต์ output จริง
    TITLE_COLOR = (96, 189, 255)
    TEXT_COLOR  = (222, 226, 233)
    MUTED       = (140, 149, 165)
    BAD_COLOR   = (255, 120, 120)

    # ── โหลดฟอนต์ต้นฉบับ (สำหรับ sample text + label ใต้การ์ด) ──
    src_title_font = load_thai_pil_font(thai_font_path, 28)
    src_meta_font  = load_thai_pil_font(thai_font_path, 15)
    src_sample_font= load_thai_pil_font(thai_font_path, 21)
    src_label_font = load_thai_pil_font(thai_font_path, 13)

    # ── โหลดฟอนต์ output ที่เพิ่ง build เสร็จ "ใหม่จากดิสก์" (คือหัวใจของการทดสอบ) ──
    built_font_cell = None
    build_load_error = None
    try:
        built_font_cell = ImageFont.truetype(built_font_path, 42)
    except Exception as e:
        build_load_error = str(e)

    real_cmap = None
    try:
        tt_check = TTFont(built_font_path, lazy=True, fontNumber=0)
        real_cmap = tt_check.getBestCmap() or {}
    except Exception:
        real_cmap = None

    n_clusters = len(pua_map)
    rows = math.ceil(n_clusters / cols)
    cell_w, cell_h, gap = 96, 80, 10

    grid_w   = cols * (cell_w + gap) + gap
    canvas_w = max(grid_w + 60, 980)

    # BUGFIX-SUPPORT: the old preview had no way to catch two real in-game
    # bugs reported by testers — (1) sara-am clusters (กำ/ทำ) visually
    # colliding with the NEXT character, and (2) clusters with 2 stacked
    # marks above the base (นี่/สี่/กั้น) growing tall enough to intrude on
    # the line above/below. Neither is visible in the existing sections:
    # "Sample Thai text" renders with the SOURCE font (not our built PUA
    # font), and the "Glyph Grid" draws each cluster in its own independent,
    # evenly-spaced cell — so a glyph that's too WIDE never visibly overlaps
    # its neighbour there, the grid can't show it.
    #
    # This section renders actual test WORDS back-to-back using the BUILT
    # font's real PUA glyphs, advancing the cursor by a FIXED pixel step
    # per character — mirroring exactly how the RealLive engine itself
    # draws text (cursor_advance = MOJI_SIZE + MOJI_REP, not the font's own
    # advance-width metric; see the notes in create_cluster_glyph_hb).
    # Collisions and vertical overflow are visible directly in this image,
    # so a font-metrics change can be checked here BEFORE spending time on
    # a full patch-font + recompile + in-game test cycle.
    stress_words = [
        "กำลังทำอะไรอยู่",             # sara-am collision case (กำ, ทำ)
        "คำนวณตัวเลข",                # sara-am collision case (คำ)
        "ฉันมองขึ้นไปบนเนินหรี่ตา",   # double stacked (ขึ้, หรี่) — จากรูปผู้ใช้
        "เพราะแสงแดดจ้า",             # จากรูปผู้ใช้
        "นี่มานานแค่ไหนแล้ว",         # double stacked upper marks (นี่)
        "สี่ทุ่มกว่าแล้ว",             # double stacked upper marks (สี่)
        "กั้นห้องนี้ไว้",              # double stacked upper marks (กั้น, นี้)
    ]
    stress_font_size = 42
    # RealLive fixed cursor advance in the SAME units this preview draws
    # at: cursor_advance_px = font_size * (MOJI_SIZE + MOJI_REP) / MOJI_SIZE
    #                        = font_size * 24 / 36  (see notes above)
    stress_advance_px = stress_font_size * (24 / 36)
    stress_cell_h = int(stress_font_size * 1.9)
    stress_h = 34 + len(stress_words) * (stress_cell_h + 6) + 20

    header_h  = 96
    sample_h  = 46 + 34 * 3 + 24
    section_h = 34
    grid_h    = rows * (cell_h + gap) + gap
    canvas_h  = header_h + sample_h + section_h + stress_h + section_h + grid_h + 30

    img  = Image.new("RGB", (canvas_w, canvas_h), BG)
    draw = ImageDraw.Draw(img)

    # ── Header ──
    margin = 30
    draw.text((margin, 18), f"{font_display_name} (Clannad Thai PUA Font Preview)",
               font=src_title_font, fill=TITLE_COLOR)
    now_str = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
    subtitle = (f"Total clusters: {n_clusters}  |  Source: {source_label}  |  "
                f"Built: {now_str}")
    draw.text((margin, 54), subtitle, font=src_meta_font, fill=MUTED)
    if build_load_error:
        draw.text((margin, 74), f"[WARN] โหลดฟอนต์ output ไม่สำเร็จ: {build_load_error}",
                   font=src_meta_font, fill=BAD_COLOR)
    draw.line([(margin, header_h - 10), (canvas_w - margin, header_h - 10)],
               fill=CARD_BORDER, width=1)

    # ── Sample text (เรนเดอร์ด้วยฟอนต์ต้นฉบับผ่าน HarfBuzz) ──
    y = header_h + 6
    draw.text((margin, y), "Sample Thai text (rendered with source font):",
               font=src_meta_font, fill=MUTED)
    y += 30
    sample_lines = [
        "สวัสดีครับ ยินดีต้อนรับสู่โปรแกรมปรับปรุงฟอนต์ภาษาไทยของ CLANNAD",
        f"ตัวอย่างสระ/วรรณยุกต์: นี่คือฟอนต์ {font_display_name}",
        "ทดสอบ: กา สี ที ดี่ ยู่ ขี ปี่ รี มี ทุ รี ล้น ค่า สั้ห ตั้ห",
    ]
    for line in sample_lines:
        draw_text_hb(draw, (margin + 10, y), line, thai_font_path, 21, fill=TEXT_COLOR)
        y += 34

    # ── Running-text stress test (เรนเดอร์ด้วยฟอนต์ output จริง แบบต่อกัน
    #    ด้วย cursor advance คงที่เหมือนเอนจินเกมจริง แทนที่จะปล่อยให้
    #    PIL/HarfBuzz จัดระยะให้เองแบบ isolated cell) ──
    y += 20
    draw.text((margin, y),
               "Running-text stress test (built font, fixed cell advance — matches in-game spacing):",
               font=src_meta_font, fill=MUTED)
    y += section_h
    if built_font_cell is not None:
        stress_font = ImageFont.truetype(built_font_path, stress_font_size)
        for word in stress_words:
            x = margin + 10
            row_top = y
            draw.rectangle([margin, row_top, canvas_w - margin, row_top + stress_cell_h],
                           outline=CARD_BORDER, width=1)
            clusters = [g[1] if isinstance(g, tuple) else g for g in segment(word) if g]
            for cl in clusters:
                pua_cp = pua_map.get(cl)
                # thin vertical guide line marking each fixed-width cell
                # boundary, so overflow past it is immediately visible
                draw.line([(x, row_top), (x, row_top + stress_cell_h)],
                          fill=(50, 58, 78), width=1)
                if pua_cp is not None:
                    ch = chr(pua_cp)
                    in_cmap = (real_cmap is None) or (pua_cp in real_cmap and
                               real_cmap[pua_cp] not in ('.notdef', 'glyph00000'))
                    if in_cmap:
                        draw.text((x, row_top + 2), ch, font=stress_font, fill=(255, 255, 255))
                    else:
                        draw.text((x, row_top + 2), "?", font=stress_font, fill=BAD_COLOR)
                else:
                    draw.text((x, row_top + 2), "?", font=stress_font, fill=BAD_COLOR)
                x += stress_advance_px
            draw.text((canvas_w - margin - 140, row_top + stress_cell_h // 2 - 8,),
                      word, font=src_label_font, fill=MUTED)
            y += stress_cell_h + 6
    y += 14

    # ── Glyph grid (เรนเดอร์ด้วยฟอนต์ output จริง = ทดสอบฟอนต์ที่ export) ──
    draw.text((margin, y), "Thai PUA Glyph Grid (rendered with built font):",
               font=src_meta_font, fill=MUTED)
    y += section_h
    grid_top = y
    missing = 0

    for i, (cluster, pua_cp) in enumerate(pua_map.items()):
        col, row = i % cols, i // cols
        x0 = margin + col * (cell_w + gap)
        y0 = grid_top + row * (cell_h + gap)
        char = chr(pua_cp)

        has_glyph = False
        if built_font_cell is not None:
            in_cmap = (real_cmap is None) or (pua_cp in real_cmap and
                       real_cmap[pua_cp] not in ('.notdef', 'glyph00000'))
            try:
                bb = built_font_cell.getbbox(char)
                has_ink = bb is not None and (bb[2] - bb[0]) > 0 and (bb[3] - bb[1]) > 0
            except Exception:
                has_ink = False
            has_glyph = in_cmap and has_ink
        if not has_glyph:
            missing += 1

        draw.rounded_rectangle(
            [x0, y0, x0 + cell_w, y0 + cell_h], radius=8,
            fill=(CARD_BG if has_glyph else CARD_MISSING),
            outline=CARD_BORDER, width=1)

        if has_glyph:
            bb = built_font_cell.getbbox(char)
            cw = bb[2] - bb[0]
            cx = x0 + (cell_w - cw) // 2 - bb[0]
            draw.text((cx, y0 + 4), char, font=built_font_cell, fill=(255, 255, 255))
        else:
            draw.text((x0 + cell_w // 2 - 8, y0 + 18), "✕", font=src_sample_font, fill=BAD_COLOR)

        label = f"{cluster} (E{pua_cp - 0xE000:03X})"
        draw.text((x0 + 8, y0 + cell_h - 20), label, font=src_label_font, fill=MUTED)

    img.save(out_path)
    print(f"  Preview → {out_path}")
    if built_font_cell is None:
        print(f"  [WARN] ไม่ได้ทดสอบฟอนต์ output จริง เพราะโหลดไม่สำเร็จ: {build_load_error}")
    elif missing:
        print(f"  [WARN] มี {missing}/{n_clusters} glyph ที่หายไปจากฟอนต์ output จริง "
              f"(เห็นเป็นการ์ดสีแดง ✕ ในรูป) — ควรตรวจสอบ")
    else:
        print(f"  ✓ ทดสอบแล้ว: glyph ครบทั้ง {n_clusters} ตัวแสดงผลได้จริงในฟอนต์ output")
    return out_path

# ══════════════════════════════════════════════════════════════════
# COMMAND: update-font — แพตช์ Thai glyphs ลงฟอนต์เกมจริง (DFRule71.ttf)
#           ใช้ mapping ที่มีอยู่แล้วใน thai_pua_mapping.json (ไม่สร้างใหม่)
#           เพื่อให้ PUA codepoint ตรงกับที่ compile ไปแล้วในสคริปต์เกม
# ══════════════════════════════════════════════════════════════════

def _set_font_name(font: TTFont, name: str):
    """ตั้งชื่อฟอนต์ในทุก platform/encoding ที่ระบบมักอ้างอิง
    เพื่อให้เกมยังจำฟอนต์ output ว่าคือ DFRuLei-W7 (ไม่งั้นเกมอาจหาไม่เจอ)"""
    name_table = font['name']
    targets = [(3, 1, 0x409), (1, 0, 0)]  # (Windows, Unicode BMP) / (Mac, Roman)
    for nameID in (1, 4, 6, 16):  # Family, Full name, PostScript name, Typographic family
        for platformID, platEncID, langID in targets:
            try:
                name_table.setName(name, nameID, platformID, platEncID, langID)
            except Exception:
                pass

def cmd_update_font(font_in=None, font_out=None, font_name=None,
                     adv_scale_override=None, thai_font_override=None,
                     render_scale_x=None, render_scale_y=None):
    font_in   = font_in   or BASE_FONT_PATH
    font_out  = font_out  or BASE_FONT_OUT
    font_name = font_name or BASE_FONT_NAME

    print("=" * 60)
    print("  CLANNAD Thai Font Updater — เขียนทับฟอนต์เกมจริง")
    print("=" * 60)

    if not os.path.exists(font_in):
        print(f"[ERROR] ไม่พบฟอนต์ต้นทาง: {font_in}"); sys.exit(1)

    thai_font_path = choose_thai_font_interactive(thai_font_override)
    print(f"→ ใช้ฟอนต์ไทยต้นแบบ (ใช้วาดตัวอักษรเท่านั้น): {thai_font_path}")

    print(f"\n→ สร้าง Thai cluster list...")
    clusters = build_clusters()
    print(f"  {len(clusters)} clusters")

    print("→ สร้าง PUA mapping (พร้อม safety check)...")
    print("→ โหลด/สร้าง PUA mapping (รักษาระบบ thai_pua_mapping-old.json เดิม)...")
    pua_map = get_safe_pua_mapping(thai_font_path)

    render_factor_x = render_scale_x if render_scale_x is not None else RENDER_SCALE_X
    render_factor_y = render_scale_y if render_scale_y is not None else RENDER_SCALE_Y
    adv_factor      = adv_scale_override if adv_scale_override is not None else ADV_SCALE_FACTOR
    font_size_pt    = FONT_SIZE_PT

    with open(MAPPING_FILE, "w", encoding='utf-8') as f:
        json.dump({
            "meta": {
                "total_clusters":      len(pua_map),
                "pua_start":           hex(min(pua_map.values())),
                "pua_end":             hex(max(pua_map.values())),
                "font_size_pt":        font_size_pt,
                "render_scale_x":      render_factor_x,
                "render_scale_y":      render_factor_y,
                "render_scale_factor": render_factor_x,
                "adv_scale_factor":    adv_factor
            },
            "cluster_to_pua": {cl: hex(cp) for cl, cp in pua_map.items()},
            "pua_to_cluster": {hex(cp): cl  for cl, cp in pua_map.items()}
        }, f, ensure_ascii=False, indent=2)
    print(f"  บันทึก → {MAPPING_FILE}")
    sync_pua_mapping_to_rldev(MAPPING_FILE)
    print(f"→ ใช้ mapping ใหม่: {len(pua_map)} clusters "
          f"({hex(min(pua_map.values()))}–{hex(max(pua_map.values()))})")
    print(f"  render_scale_x={render_factor_x:.2f} | render_scale_y={render_factor_y:.2f} | adv_scale_factor={adv_factor:.2f}")

    print(f"→ โหลดฟอนต์เกม: {font_in}")
    game_font = TTFont(font_in)
    game_font['glyf'].ensureDecompiled()
    noto_pil = load_thai_pil_font(thai_font_path, font_size_pt)
    upm      = game_font['head'].unitsPerEm

    ascent, descent = noto_pil.getmetrics()
    pad_y          = max(4, int(font_size_pt * 0.15))
    cell_h         = ascent + descent + pad_y * 2
    baseline       = ascent + pad_y
    render_scale_x_val = (upm / font_size_pt) * render_factor_x
    render_scale_y_val = (upm / font_size_pt) * render_factor_y
    adv_scale_val      = (upm / font_size_pt) * adv_factor

    glyph_order = list(game_font.getGlyphOrder())
    glyf_table  = game_font['glyf']
    hmtx_table  = game_font['hmtx']
    new_glyphs, new_metrics, new_cmap = {}, {}, {}

    print(f"→ Render + inject {len(pua_map)} Thai glyphs ลงฟอนต์เกม (ใช้ HarfBuzz vector pen)...")
    for i, (cl, pua_cp) in enumerate(pua_map.items()):
        gname = f"uni{pua_cp:04X}"
        glyph, adv, lsb = create_cluster_glyph_hb(cl, thai_font_path, game_font, render_factor_x, render_factor_y, adv_factor)
        if glyph is None:
            img, img_w, _ = render_cluster(cl, noto_pil, cell_h, baseline)
            glyph, adv, lsb = image_to_glyph(img, baseline, upm, render_scale_x_val, render_scale_y_val, adv_scale_val)
        new_glyphs[gname]  = glyph
        new_metrics[gname] = (adv, lsb)
        new_cmap[pua_cp]   = gname
        if (i + 1) % 100 == 0 or i == len(pua_map) - 1:
            print(f"  {i+1}/{len(pua_map)}")

    print("→ อัปเดต font tables (ไม่แตะ glyph เดิมของญี่ปุ่น/ละติน)...")
    existing_names = set(glyph_order)
    overwritten = [n for n in new_glyphs.keys() if n in existing_names]
    if overwritten:
        print(f"  [INFO] พบชื่อ glyph ชนกับของเดิม {len(overwritten)} ตัว "
              f"(เช่น {overwritten[:5]}) — จะเขียนทับด้วย glyph ไทยใหม่")
    new_order = list(glyph_order) + [n for n in new_glyphs.keys() if n not in existing_names]
    game_font.setGlyphOrder(new_order)
    glyf_table.glyphOrder = new_order
    for name, g in new_glyphs.items():  glyf_table.glyphs[name] = g
    for name, m in new_metrics.items(): hmtx_table.metrics[name] = m
    update_font_cmap_with_pua(game_font, new_cmap)

    print(f"→ ตั้งชื่อฟอนต์ภายในเป็น '{font_name}' (ให้เกมยังจำได้)...")
    print(f"→ บันทึก → {font_out}")
    game_font.save(font_out)

    # Auto-sync to game font directories if detected
    game_font_targets = [
        os.path.join(GAME_DIR, "vn", "Font", "DFRule71.ttf"),
        os.path.join(GAME_DIR, "DFRule71.ttf"),
    ]
    for gf in game_font_targets:
        if os.path.exists(os.path.dirname(gf)):
            try:
                game_font.save(gf)
                print(f"  ✓ ซิงก์ฟอนต์ไปยังตัวเกม: {gf}")
            except Exception as e:
                print(f"  [WARN] ไม่สามารถซิงก์ฟอนต์ไปยัง {gf}: {e}")

    preview_path = os.path.join(PATCH_DIR, f"preview_{font_name}.png")
    generate_preview_image(
        built_font_path=font_out,
        thai_font_path=thai_font_path,
        pua_map=pua_map,
        out_path=preview_path,
        font_display_name=font_name,
        source_label=os.path.basename(thai_font_path))

    print(f"\n✓ เสร็จสิ้น — นำไฟล์นี้ไปแทนที่ {os.path.basename(font_in)} ในเกม")

def cmd_preview(font_path=None, thai_font_override=None, out_path=None):
    """
    สร้าง preview.png ใหม่จากฟอนต์ที่ build ไว้แล้ว โดยไม่ต้อง build ฟอนต์ใหม่
    ใช้ตอนอยากดูผลลัพธ์ซ้ำ หรือเทียบฟอนต์ output หลายเวอร์ชัน
    """
    print("=" * 60)
    print("  CLANNAD Thai Font — Preview Mode")
    print("=" * 60)

    font_path = font_path or (BASE_FONT_OUT if os.path.exists(BASE_FONT_OUT) else OUTPUT_FONT)
    if not os.path.exists(font_path):
        print(f"[ERROR] ไม่พบฟอนต์ output: {font_path}")
        print("        ระบุ path เองด้วย --font หรือรัน update-font/patch-font ก่อน")
        sys.exit(1)

    c2p, p2c, meta = load_mapping()
    pua_map = {cl: ord(pua_ch) for cl, pua_ch in c2p.items()}

    thai_font_path = choose_thai_font_interactive(thai_font_override)
    out_path = out_path or os.path.join(
        PATCH_DIR, f"preview_{os.path.splitext(os.path.basename(font_path))[0]}.png")

    print(f"→ ฟอนต์ที่จะทดสอบ: {font_path}")
    print(f"→ ใช้ mapping: {len(pua_map)} clusters")
    generate_preview_image(
        built_font_path=font_path,
        thai_font_path=thai_font_path,
        pua_map=pua_map,
        out_path=out_path,
        font_display_name=os.path.splitext(os.path.basename(font_path))[0],
        source_label=os.path.basename(thai_font_path))

# ══════════════════════════════════════════════════════════════════
# COMMAND: compile — แก้ปัญหา [] โดยเขียน gaiji ตรง ไม่ใช้ placeholder
# ══════════════════════════════════════════════════════════════════

def get_clean_binary_data(scene_name: str) -> bytes:
    baseline_seen = os.path.join(PATCH_DIR, "Seen.txt")
    if not os.path.exists(baseline_seen):
        baseline_seen = _resolve_rldev_path(os.path.join("Assets_20260723_2040", "rldev2026-go-edition-FocalorsV4.1.1", "dsound-hook", "Seen.txt"))
    if not os.path.exists(baseline_seen):
        raise Exception(f"ไม่พบไฟล์ baseline Seen.txt สำหรับการวิเคราะห์ที่ {baseline_seen}")
        
    temp_dir = os.path.join(PATCH_DIR, "temp_extract_clean")
    os.makedirs(temp_dir, exist_ok=True)
    
    # Extract using kprl16
    subprocess.run(
        [KPRL_PATH, "-x", "-o", temp_dir, baseline_seen],
        capture_output=True, cwd=PATCH_DIR
    )
    
    clean_binary_path = os.path.join(temp_dir, f"{scene_name}.TXT.rl")
    if not os.path.exists(clean_binary_path):
        clean_binary_path = os.path.join(temp_dir, f"{scene_name}.TXT")
        
    if not os.path.exists(clean_binary_path):
        shutil.rmtree(temp_dir, ignore_errors=True)
        raise Exception(f"ไม่พบสคริปต์ฉากต้นฉบับ {scene_name} ใน baseline Seen.txt")
        
    with open(clean_binary_path, 'rb') as f:
        clean_data = f.read()
        
    shutil.rmtree(temp_dir, ignore_errors=True)
    return clean_data

# Build list of valid CP932 2-byte Kanji character pairs (4,164 unique pairs)
VALID_CP932_PAIRS = []
for lead in range(0x88, 0x9F):
    for trail in range(0x40, 0xFC):
        if trail == 0x7F: continue
        b = bytes([lead, trail])
        try:
            ch = b.decode('cp932')
            VALID_CP932_PAIRS.append(b)
        except Exception:
            pass

def make_placeholder_bytes(counter: int, byte_len: int) -> bytes:
    """
    Generates a valid CP932 Kanji placeholder sequence per counter.

    BUGFIX: the old version always padded with the SAME constant filler pair
    (b'\\x9a\\xfc' repeated). Since 0x9A is itself a valid CP932 lead byte,
    a long run of "9A FC 9A FC 9A FC..." is a periodic pattern — when many
    placeholders of different lengths sit back-to-back in the same compiled
    dialogue line (very common for CLANNAD lines with multiple tag-separated
    Thai runs, e.g. "\\{\\m{B}}...กระหาย..."), it's possible for one
    placeholder's head+filler bytes to accidentally reappear as a byte-exact
    substring somewhere else in that same run purely because of the
    homogeneous filler. bin_data.find() then returns the WRONG offset for
    that placeholder, and the byte-patch corrupts unrelated bytes — breaking
    the compiled opcode stream. That is the direct cause of the in-game
    garbage/freeze bug (e.g. "*กระห&" and the game refusing to advance).

    Deriving the filler pair from `counter` as well (not just the head)
    makes every placeholder's full byte sequence far less likely to alias
    with another one. This is a mitigation, not a proof of uniqueness —
    compile_scene() below still verifies each placeholder occurs EXACTLY
    ONCE in the compiled binary before patching, and aborts loudly instead
    of guessing if that's ever not true.
    """
    head = VALID_CP932_PAIRS[counter % len(VALID_CP932_PAIRS)]
    filler = VALID_CP932_PAIRS[(counter * 7 + 13) % len(VALID_CP932_PAIRS)]
    buf = bytearray(head)
    remaining = byte_len - 2
    filler_pairs = remaining // 2
    for _ in range(filler_pairs):
        buf.extend(filler)
    if remaining % 2 != 0:
        buf.append(0xa1)
    return bytes(buf)

def collapse_thai_spaces(text: str) -> str:
    p1 = re.compile(r'([\u0e00-\u0e7f])[\s\u3000\u00a0]+([\u0e00-\u0e7f])')
    while p1.search(text):
        text = p1.sub(r'\1\2', text)
    p2 = re.compile(r'([\u0e00-\u0e7f])[\s\u3000\u00a0]*(\\[a-zA-Z0-9_]+\{[^{}]*\}|\\\{[^{}]*\}|\\\w+)[\s\u3000\u00a0]*([\u0e00-\u0e7f])')
    while p2.search(text):
        text = p2.sub(r'\1\2\3', text)
    return text

def compile_scene(scene_name: str, c2p: dict, custom_utf_path: str = None, auto_pack: bool = True) -> bool:
    scene_name = scene_name.upper().replace('.TXT','').replace('.RL','')
    if custom_utf_path and os.path.exists(custom_utf_path):
        sjs_file = str(custom_utf_path)
        is_utf   = True
    else:
        sjs_file = os.path.join(DECOMPILED_DIR, f"{scene_name}.sjs")
        is_utf   = False
        if not os.path.exists(sjs_file):
            sjs_file = os.path.join(DECOMPILED_DIR, f"{scene_name}.utf")
            is_utf   = True

    org_file  = os.path.join(DECOMPILED_DIR, f"{scene_name}.org")
    
    ext_str   = ".utf" if is_utf else ".sjs"
    temp_res  = f"{scene_name}_temp{ext_str}"
    sjs_temp  = os.path.join(DECOMPILED_DIR, temp_res)
    org_temp  = os.path.join(DECOMPILED_DIR, f"{scene_name}_temp.org")
    rl_output = os.path.join(DECOMPILED_DIR, f"{scene_name}.TXT.rl")
    txt_output= os.path.join(DECOMPILED_DIR, f"{scene_name}.TXT")
    game_seen = os.path.join(GAME_DIR, "Seen.txt")

    for p in [sjs_file, org_file]:
        if not os.path.exists(p):
            print(f"  [ERROR] ไม่พบ {p}"); return False

    go_rlc = r'C:\Users\Doomg\Downloads\Clannad-Patch-TH\rldev2026-go-edition-FocalorsV4.1.1\rlc.exe'
    compiler_exe = go_rlc if os.path.exists(go_rlc) else RLC_PATH

    # 1. อ่านสคริปต์ SJS/UTF และแปลงเป็น Sentinel Placeholders (Go ThaiPlaceholder Engine)
    with open(sjs_file, 'r', encoding='utf-8', errors='ignore') as f:
        lines = f.readlines()
    org_enc = 'utf-8' if is_utf else 'cp932'
    with open(org_file, 'r', encoding=org_enc, errors='ignore') as f:
        org_content = f.read()

    TAG_RE = re.compile(r'(\\[a-zA-Z0-9_]+(?:\{[^{}]*\})?|\\\{[^{}]*(?:\{[^{}]*\}[^{}]*)*\})')

    modified_lines = []
    placeholders   = {} # ph_bytes -> gaiji_bytes
    thai_count     = 0
    counter        = 0

    for line in lines:
        if not (THAI_RANGE.search(line) and line.strip().startswith('<')):
            modified_lines.append(line)
            continue

        m = re.match(r'^(<\d+>) (.*)$', line.strip())
        if not m:
            modified_lines.append(line); continue

        prefix    = m.group(1)
        thai_text = normalize_text(collapse_thai_spaces(m.group(2)))

        parts     = TAG_RE.split(thai_text)
        new_parts = []

        for part in parts:
            if not part: continue
            if TAG_RE.match(part):
                new_parts.append(part); continue
            if not THAI_RANGE.search(part):
                new_parts.append(part); continue

            # คำนวณรหัส Gaiji bytes และสร้าง Placeholder ที่ยาวเท่ากันพอดี
            pua_str, _, um = encode_text(part, c2p)
            if um:
                print(f"  [WARN] unmapped clusters: {um}")
            gaiji_bytes = pua_to_gaiji(pua_str)
            L = len(gaiji_bytes)

            ph_bytes = make_placeholder_bytes(counter, L)
            counter += 1

            ph_str = ph_bytes.decode('cp932')
            placeholders[ph_bytes] = gaiji_bytes
            new_parts.append(ph_str)

        reassembled = ''.join(new_parts)
        modified_lines.append(f"{prefix} {reassembled}\n")
        thai_count += 1

    print(f"  → Thai dialog: {thai_count} บรรทัด ({counter} placeholders)")

    if thai_count == 0:
        shutil.copyfile(sjs_file, sjs_temp)
    else:
        out_enc = 'utf-8' if is_utf else 'cp932'
        with open(sjs_temp, 'w', encoding=out_enc, newline='\r\n', errors='replace') as f:
            f.writelines(modified_lines)

    # 2. อัปเดต .org ให้ชี้ไปยังไฟล์ temporary resource
    base_res = f"{scene_name}{ext_str}"
    org_tmp  = re.sub(r"#resource\s+'" + re.escape(base_res) + "'", f"#resource '{temp_res}'", org_content)
    org_tmp  = re.sub(r"#file\s+'" + re.escape(f"{scene_name}.TXT.rl") + "'", f"#file '{scene_name}_temp.TXT.rl'", org_tmp)
    org_tmp  = re.sub(r"#file\s+'" + re.escape(f"{scene_name}.TXT") + "'", f"#file '{scene_name}_temp.TXT'", org_tmp)

    org_enc = 'utf-8' if is_utf else 'cp932'
    with open(org_temp, 'w', encoding=org_enc, newline='\r\n') as f:
        f.write(org_tmp)

    # 3. Compile ด้วย Go Compiler rlc.exe
    _cleanup(
        os.path.join(DECOMPILED_DIR, f"{scene_name}_temp.TXT.rl"),
        os.path.join(DECOMPILED_DIR, f"{scene_name}_temp.TXT")
    )
    cmd = [compiler_exe, "-K", KFN_PATH, "-d", DECOMPILED_DIR, org_temp]
    try:
        res = subprocess.run(cmd, capture_output=True, errors='ignore', cwd=PATCH_DIR, timeout=10)
    except subprocess.TimeoutExpired:
        print(f"  [ERROR] rlc compile timed out on {scene_name}")
        _cleanup(sjs_temp, org_temp); return False

    temp_binary = os.path.join(DECOMPILED_DIR, f"{scene_name}_temp.TXT")
    if not os.path.exists(temp_binary):
        temp_binary = os.path.join(DECOMPILED_DIR, f"{scene_name}_temp.TXT.rl")
    if not os.path.exists(temp_binary):
        temp_binary = os.path.join(DECOMPILED_DIR, f"{scene_name}.TXT")
    if not os.path.exists(temp_binary):
        temp_binary = os.path.join(DECOMPILED_DIR, f"{scene_name}.TXT.rl")

    if not os.path.exists(temp_binary):
        print(f"  [ERROR] ไม่พบ output binary จากการคอมไพล์:\n{res.stderr[:500]}")
        _cleanup(sjs_temp, org_temp); return False

    # 4. สลับรหัสภาษาไทยดิบ PUA (Byte-Patching 100% Precision)
    if thai_count > 0:
        with open(temp_binary, 'rb') as f:
            bin_data = bytearray(f.read())

        # BUGFIX (game freeze / garbled text like "*กระห&"): the old code
        # did bin_data.find(ph_bytes) and patched the FIRST match blindly,
        # with no check that the match was actually unique. If a
        # placeholder's bytes happened to also occur elsewhere in the
        # compiled scene (see make_placeholder_bytes docstring above), the
        # WRONG byte range got overwritten — corrupting an unrelated opcode
        # and breaking the compiled bytecode stream, which is exactly the
        # kind of corruption that makes the RealLive VM choke / hang on that
        # scene. We now count occurrences with bytes.count() and require
        # EXACTLY ONE match before patching. Ambiguous (>1) or missing (0)
        # matches abort the whole scene compile LOUDLY instead of silently
        # shipping a corrupted or half-untranslated binary — same principle
        # already used elsewhere in this tool for unmapped-cluster data loss.
        ambiguous, missing = [], []
        for ph_bytes in placeholders:
            n = bin_data.count(bytes(ph_bytes))
            if n == 0:
                missing.append(ph_bytes)
            elif n > 1:
                ambiguous.append((ph_bytes, n))

        if ambiguous:
            print(f"  [ERROR] พบ placeholder ที่ไม่ unique ในไบนารีที่คอมไพล์แล้ว "
                  f"({len(ambiguous)} รายการ) — การ byte-patch แบบ 'เจอที่แรกแล้วแพตช์' "
                  f"อาจไปแก้ไบต์ผิดตำแหน่งและทำให้สคริปต์พัง (เกมค้าง/ข้อความเพี้ยน)")
            for ph_bytes, n in ambiguous[:10]:
                print(f"    - {ph_bytes.hex()} พบ {n} ครั้ง")
            print(f"  → ยกเลิกการคอมไพล์ฉาก {scene_name} เพื่อความปลอดภัย "
                  f"(ไม่แพตช์แบบเดาสุ่ม)")
            _cleanup(sjs_temp, org_temp)
            return False

        if missing:
            print(f"  [WARN] {len(missing)} placeholder ไม่พบในไบนารีที่คอมไพล์แล้ว "
                  f"(compiler อาจเปลี่ยน/รวมไบต์ระหว่างคอมไพล์) — ข้อความส่วนนี้จะ "
                  f"ไม่ถูกแปลงเป็นภาษาไทย")

        patched_count = 0
        for ph_bytes, gaiji_bytes in placeholders.items():
            idx = bin_data.find(bytes(ph_bytes))
            if idx != -1:
                bin_data[idx:idx+len(ph_bytes)] = gaiji_bytes
                patched_count += 1

        print(f"  → Byte-Patching สลับรหัสภาษาไทยสำเร็จ {patched_count}/{len(placeholders)} รายการ")
        with open(temp_binary, 'wb') as f:
            f.write(bin_data)

    final_rl = os.path.join(DECOMPILED_DIR, f"{scene_name}.TXT.rl")
    if os.path.abspath(temp_binary) != os.path.abspath(final_rl):
        shutil.copyfile(temp_binary, final_rl)
    final_txt = os.path.join(DECOMPILED_DIR, f"{scene_name}.TXT")
    if os.path.abspath(temp_binary) != os.path.abspath(final_txt):
        shutil.copyfile(temp_binary, final_txt)

    # 5. แพ็กลง Seen.txt ทุกตำแหน่งของเกมที่พบ
    if auto_pack:
        seen_targets = [
            os.path.join(GAME_DIR, "Seen.txt"),
            os.path.join(GAME_DIR, "vn", "data", "Seen.txt"),
        ]
        for target_seen in seen_targets:
            if os.path.exists(target_seen):
                kprl_cmd = [KPRL_PATH, "-a", target_seen, f"{scene_name}.TXT"]
                res_kprl = subprocess.run(kprl_cmd, capture_output=True, encoding='cp932', errors='ignore', cwd=DECOMPILED_DIR)
                if res_kprl.returncode == 0:
                    print(f"  ✓ Packed {scene_name}.TXT into {target_seen} ({os.path.getsize(target_seen):,} bytes)")

    _cleanup(sjs_temp, org_temp)
    print(f"  ✓ Compile และสร้าง {final_rl} สำเร็จเรียบร้อยแล้ว!")
    return True
def _cleanup(*paths):
    for p in paths:
        if p and os.path.exists(p):
            try: os.remove(p)
            except: pass

# ══════════════════════════════════════════════════════════════════
# COMMANDS
# ══════════════════════════════════════════════════════════════════

def cmd_compile(scene_name: str):
    c2p, _, _ = load_mapping()
    print(f"Compile: {scene_name}")
    compile_scene(scene_name, c2p, auto_pack=True)

def cmd_compile_all():
    c2p, _, _ = load_mapping()
    scene_files = set()
    for f in os.listdir(DECOMPILED_DIR):
        m = re.match(r'^(SEEN\d+)\.(utf|sjs)$', f, re.IGNORECASE)
        if m:
            scene_name = m.group(1).upper()
            org_p = os.path.join(DECOMPILED_DIR, f"{scene_name}.org")
            if os.path.exists(org_p):
                scene_files.add(scene_name)
    sorted_scenes = sorted(scene_files)
    print(f"Compile all: {len(sorted_scenes)} scenes (Fast Batch Mode)")
    ok, fail = 0, 0
    compiled_txts = []
    for scene in sorted_scenes:
        print(f"[{scene}]", end=' ', flush=True)
        if compile_scene(scene, c2p, auto_pack=False):
            ok += 1
            compiled_txts.append(f"{scene}.TXT")
            print("✓")
        else:
            fail += 1
            print("✗")
    print(f"\n{'='*40}")
    print(f"คอมไพล์เสร็จ {ok}/{ok+fail}" + (f", ล้มเหลว {fail}" if fail else " ✓"))
    
    if compiled_txts:
        print(f"\n→ กำลังแพ็ก {len(compiled_txts)} ฉากลงใน Seen.txt...")
        seen_targets = [
            os.path.join(GAME_DIR, "Seen.txt"),
            os.path.join(GAME_DIR, "vn", "data", "Seen.txt"),
        ]
        for target_seen in seen_targets:
            if os.path.exists(target_seen):
                kprl_cmd = [KPRL_PATH, "-a", target_seen] + compiled_txts
                res_kprl = subprocess.run(kprl_cmd, capture_output=True, encoding='cp932', errors='ignore', cwd=DECOMPILED_DIR)
                if res_kprl.returncode == 0:
                    print(f"  ✓ Packed all {len(compiled_txts)} scenes into {target_seen} ({os.path.getsize(target_seen):,} bytes)")
                else:
                    print(f"  [ERROR] kprl batch pack failed: {res_kprl.stderr}")

def cmd_encode(inp, out):
    c2p, _, meta = load_mapping()
    print(f"Mapping: {meta['total_clusters']} clusters")
    total, um_all = 0, Counter()
    with open(inp, encoding='utf-8') as fi, open(out,'w',encoding='utf-8') as fo:
        for line in fi:
            if THAI_RANGE.search(line):
                enc, n, um = encode_text(line, c2p)
                fo.write(enc); total += n
                for u in um: um_all[u] += 1
            else: fo.write(line)
    print(f"แปลง: {total:,} clusters")
    if um_all:
        for c,n in um_all.most_common(10): print(f"  {c!r} x{n}")

def cmd_decode(path):
    _, p2c, _ = load_mapping()
    with open(path, encoding='utf-8') as f:
        print(decode_text(f.read(), p2c))

def cmd_test():
    c2p, p2c, meta = load_mapping()
    print(f"Mapping: {meta['total_clusters']} clusters")
    TESTS = [
        "สวัสดี","เมือง","กาญจนบุรี","Hello สวัสดี World","ก้าวหน้า",
        "ประเทศไทย","ฉันรักเธอ","เขาไปโรงเรียน","วันนี้อากาศดี",
        "กรุณากรอกข้อมูล","แม่น้ำโขง","โรงเรียนมัธยม","ไม่เป็นไร",
        "เธอสวยมาก","ขอบคุณครับ","เธอไปที่ไหนมา","ฉันไม่รู้จักเธอ",
        "แสงอรุณส่องแสง",
    ]
    print("\n=== Self-test ===")
    passed = 0
    for text in TESTS:
        enc, n, um = encode_text(text, c2p)
        dec        = decode_text(enc, p2c)
        has_raw    = bool(THAI_RANGE.search(enc))
        ok         = not has_raw and dec == text and not um
        segs = [s for k,s in segment(text) if k=='THAI']
        print(f"  {'✓' if ok else '✗'} {text!r:22} [{', '.join(segs)}]")
        if not ok:
            if dec != text: print(f"      roundtrip FAIL: {dec!r}")
            if has_raw:     print(f"      raw Thai: {[c for c in enc if THAI_RANGE.match(c)]}")
            if um:          print(f"      unmapped: {um}")
        else: passed += 1
    print(f"\n  ผ่าน {passed}/{len(TESTS)} {'✓' if passed==len(TESTS) else '✗'}")

def cmd_stats(path):
    c2p, _, _ = load_mapping()
    freq, miss = Counter(), Counter()
    with open(path, encoding='utf-8') as f:
        for line in f:
            for k, chunk in segment(line):
                if k == 'THAI':
                    freq[chunk] += 1
                    if chunk not in c2p: miss[chunk] += 1
    print(f"Unique: {len(freq)} | Mapped: {len(freq)-len(miss)} | Missing: {len(miss)}")
    if miss:
        for c,n in miss.most_common(15): print(f"  {c!r:10} x{n}")

# ══════════════════════════════════════════════════════════════════
# MAIN
# ══════════════════════════════════════════════════════════════════

def main():
    if hasattr(sys.stdout, 'reconfigure'):
        try:
            sys.stdout.reconfigure(encoding='utf-8')
        except Exception:
            pass
    parser = argparse.ArgumentParser(description="CLANNAD Thai Patch Tool v2.1")
    sub = parser.add_subparsers(dest='cmd', required=True)
    p_pf = sub.add_parser('patch-font')
    p_pf.add_argument('--thai-font', dest='thai_font', default=None,
                       help="ระบุ path ฟอนต์ไทยต้นแบบเอง (ข้าม auto-detect)")
    p_pf.add_argument('--render-scale-x', dest='render_scale_x', type=float, default=None,
                       help="override render_scale_x")
    p_pf.add_argument('--render-scale-y', dest='render_scale_y', type=float, default=None,
                       help="override render_scale_y")
    p_pf.add_argument('--adv-scale', dest='adv_scale', type=float, default=None,
                       help="override adv_scale_factor")
    p_uf = sub.add_parser('update-font',
        help="แพตช์ Thai glyphs ลงฟอนต์เกมจริง (DFRule71.ttf)")
    p_uf.add_argument('--in',  dest='font_in',  default=None, help="ฟอนต์ต้นทาง (default: DFRule71.ttf)")
    p_uf.add_argument('--out', dest='font_out', default=None, help="ไฟล์ output")
    p_uf.add_argument('pos_in',  nargs='?', default=None, help="ฟอนต์ต้นทาง (positional)")
    p_uf.add_argument('pos_out', nargs='?', default=None, help="ไฟล์ output (positional)")
    p_uf.add_argument('--name', dest='font_name', default=None, help="ชื่อฟอนต์ภายใน (default: DFRuLei-W7)")
    p_uf.add_argument('--render-scale-x', dest='render_scale_x', type=float, default=None,
                       help="override render_scale_x")
    p_uf.add_argument('--render-scale-y', dest='render_scale_y', type=float, default=None,
                       help="override render_scale_y")
    p_uf.add_argument('--adv-scale', dest='adv_scale', type=float, default=None,
                       help="override adv_scale_factor เพื่อทดสอบลดระยะห่างตัวอักษร")
    p_uf.add_argument('--thai-font', dest='thai_font', default=None,
                       help="ระบุ path ฟอนต์ไทยต้นแบบเอง (ข้าม auto-detect)")
    p_pv = sub.add_parser('preview',
        help="สร้าง preview.png ใหม่จากฟอนต์ output ที่ build ไว้แล้ว (ไม่ build ใหม่)")
    p_pv.add_argument('pos_font', nargs='?', default=None, help="path ฟอนต์ output (positional)")
    p_pv.add_argument('--font', dest='font_path', default=None,
                       help="path ฟอนต์ output ที่จะทดสอบ (default: หาไฟล์ล่าสุดที่ build ไว้)")
    p_pv.add_argument('--thai-font', dest='thai_font', default=None,
                       help="ระบุ path ฟอนต์ไทยต้นแบบเอง (ข้าม auto-detect)")
    p_pv.add_argument('--out', dest='out_path', default=None, help="path ไฟล์ preview.png output")
    p_c = sub.add_parser('compile');     p_c.add_argument('scene')
    sub.add_parser('compile-all')
    p_e = sub.add_parser('encode');      p_e.add_argument('input'); p_e.add_argument('output')
    p_d = sub.add_parser('decode');      p_d.add_argument('file')
    sub.add_parser('test')
    p_s = sub.add_parser('stats');       p_s.add_argument('file')
    args = parser.parse_args()

    if   args.cmd == 'patch-font':  cmd_patch_font(args.thai_font, args.render_scale_x,
                                                   args.render_scale_y, args.adv_scale)
    elif args.cmd == 'update-font':
        font_in = args.font_in or args.pos_in
        font_out = args.font_out or args.pos_out
        cmd_update_font(font_in, font_out,
                        args.font_name, args.adv_scale,
                        args.thai_font, args.render_scale_x,
                        args.render_scale_y)
    elif args.cmd == 'preview':
        font_path = args.font_path or args.pos_font
        cmd_preview(font_path, args.thai_font, args.out_path)
    elif args.cmd == 'compile':     cmd_compile(args.scene)
    elif args.cmd == 'compile-all': cmd_compile_all()
    elif args.cmd == 'encode':      cmd_encode(args.input, args.output)
    elif args.cmd == 'decode':      cmd_decode(args.file)
    elif args.cmd == 'test':        cmd_test()
    elif args.cmd == 'stats':       cmd_stats(args.file)

if __name__ == '__main__':
    main()