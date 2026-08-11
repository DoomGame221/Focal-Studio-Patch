#!/usr/bin/env python3
"""
thai_font_spacing.py  — v2.2 Standalone Font Patch & Preview Tool
==================================================================
100% Standalone tool สำหรับ CLANNAD Thai font patching & preview:
  - R1: Standalone Architecture (ไม่มี dependency บน clannad_thai_tool_V2.py)
  - R2: Platform 1 Format 4 Cmap Fix (แปลง Format 6 → Format 4, สร้าง Platform 1 Enc 1 Format 4)
  - R3: Horizontal Geometry Scaling (--scale-x) & Advance Width (RSB Safety Padding)
  - R4: Thai Source Font Lookup (find_thai_font) & Preview Mode PNG (preview_spacing.png)

คำสั่ง:
  python thai_font_spacing.py patch DFRule71.ttf --fix-cmap --scale-x 1.2 --preset tight
  python thai_font_spacing.py preview DFRule71.ttf --out preview_spacing.png
  python thai_font_spacing.py measure DFRule71.ttf
  python thai_font_spacing.py compare DFRule71.ttf DFRule71-patched.ttf
"""

import sys
import os
import json
import math
import argparse
import struct
import shutil
import subprocess
import datetime
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable
from PIL import Image, ImageDraw, ImageFont, features as _pil_features

# Set stdout/stderr encoding to UTF-8 on Windows if possible
if sys.platform == "win32":
    try:
        sys.stdout.reconfigure(encoding='utf-8', errors='replace')
        sys.stderr.reconfigure(encoding='utf-8', errors='replace')
    except Exception:
        pass

# ══════════════════════════════════════════════════════════════════
# SECTION 1: CONFIG & PRESETS
# ══════════════════════════════════════════════════════════════════

FONT_SIZE_PT        = 24
RENDER_SCALE_FACTOR = 1.0   # geometry scale
ADV_SCALE_FACTOR    = 0.78  # spacing scale

PUA_START = 0xE000
PUA_END   = 0xF8FF

PRESETS = {
    "v2.0_broken":   (0.58, 0.58, "ปัญหาเดิม: ตัวเล็ก+ห่าง (scale เดียว)"),
    "v2.1_default":  (1.00, 0.78, "v2.1 ค่าปัจจุบัน: ตัวปกติ ช่องพอดี"),
    "tight":         (1.00, 0.65, "ช่องแคบมาก"),
    "loose":         (1.00, 0.95, "ช่องกว้างขึ้น (ใกล้ full-width)"),
    "large_tight":   (1.20, 0.75, "ตัวใหญ่ขึ้น 20% ช่องพอดี"),
    "small_loose":   (0.80, 0.90, "ตัวเล็กลง 20% ช่องกว้าง"),
    "japanese_like": (1.00, 1.00, "full-width เหมือน Japanese (ห่างมาก)"),
}


# ══════════════════════════════════════════════════════════════════
# SECTION 2: R4 DYNAMIC THAI FONT LOOKUP
# ══════════════════════════════════════════════════════════════════

def find_thai_font(explicit: str = None) -> str:
    """
    Dynamic font lookup for Thai source font.
    Lookup order:
      1. Explicit argument (--thai-font)
      2. ENV variable THAI_FONT_PATH
      3. /home/fuko/Font-Clannad-TH/NotoSansThai-Regular.ttf
      4. NotoSansThai-Regular.ttf in CWD or script directory
      5. Linux system font paths (/usr/share/fonts/...)
      6. Windows system font paths (C:\\Windows\\Fonts\\...)
      7. Fallback to fc-match on Linux / macOS font paths
    """
    if explicit and os.path.exists(explicit):
        return explicit
    if explicit:
        print(f"  [WARN] Explicit font path not found: {explicit} — falling back to auto-search")

    env_path = os.environ.get("THAI_FONT_PATH")
    if env_path and os.path.exists(env_path):
        return env_path

    # Check /home/fuko/Font-Clannad-TH/NotoSansThai-Regular.ttf
    fuko_path = "/home/fuko/Font-Clannad-TH/NotoSansThai-Regular.ttf"
    if os.path.exists(fuko_path):
        return fuko_path

    # Check NotoSansThai-Regular.ttf in CWD or script dir
    cwd_noto = os.path.join(os.getcwd(), "NotoSansThai-Regular.ttf")
    if os.path.exists(cwd_noto):
        return cwd_noto
    script_dir = os.path.dirname(os.path.abspath(__file__))
    script_noto = os.path.join(script_dir, "NotoSansThai-Regular.ttf")
    if os.path.exists(script_noto):
        return script_noto

    candidates = []
    if os.name == 'nt':  # Windows
        win_fonts = os.path.join(os.environ.get('WINDIR', r'C:\Windows'), 'Fonts')
        candidates += [
            os.path.join(win_fonts, 'LeelawUI.ttf'),
            os.path.join(win_fonts, 'Leelawadee UI.ttf'),
            os.path.join(win_fonts, 'leelawui.ttf'),
            os.path.join(win_fonts, 'tahoma.ttf'),
            os.path.join(win_fonts, 'cordia.ttf'),
            os.path.join(win_fonts, 'angsa.ttf'),
        ]
    elif sys.platform == 'darwin':  # macOS
        candidates += [
            '/System/Library/Fonts/Supplemental/Ayuthaya.ttf',
            '/System/Library/Fonts/Supplemental/Thonburi.ttc',
            '/Library/Fonts/Ayuthaya.ttf',
        ]
    else:  # Linux
        candidates += [
            '/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf',
            '/usr/share/fonts/noto/NotoSansThai-Regular.ttf',
            '/usr/share/fonts/opentype/noto/NotoSansThai-Regular.ttf',
            '/usr/share/fonts/truetype/tlwg/Loma.ttf',
            '/usr/share/fonts/opentype/tlwg/Loma.otf',
            '/usr/share/fonts/truetype/tlwg/Waree.ttf',
            os.path.expanduser('~/.local/share/fonts/NotoSansThai-Regular.ttf'),
        ]

    for c in candidates:
        if c and os.path.exists(c):
            return c

    # Fallback to fc-match on Linux/Unix
    if os.name != 'nt' and shutil.which('fc-match'):
        try:
            res = subprocess.run(['fc-match', '-f', '%{file}', ':lang=th'],
                                 capture_output=True, text=True, timeout=5)
            fc_path = res.stdout.strip()
            if fc_path and os.path.exists(fc_path):
                return fc_path
        except Exception:
            pass

    return None


def load_pil_font(font_path: str, size: int):
    """Load PIL ImageFont with RAQM if available for proper Thai shaping."""
    if not font_path or not os.path.exists(font_path):
        return ImageFont.load_default()
    if _pil_features.check('raqm'):
        try:
            return ImageFont.truetype(font_path, size, layout_engine=ImageFont.Layout.RAQM)
        except Exception:
            pass
    try:
        return ImageFont.truetype(font_path, size)
    except Exception:
        return ImageFont.load_default()


# ══════════════════════════════════════════════════════════════════
# SECTION 3: R2 PLATFORM 1 FORMAT 4 CMAP FIX
# ══════════════════════════════════════════════════════════════════

def update_font_cmap_with_pua(font: TTFont, pua_map: dict = None):
    """
    R2: Populates pua_map (PUA mappings {codepoint: glyph_name}) into ALL cmap subtables,
    including Platform 1 (Macintosh/CP932/GDI).
    Converts Platform 1 format 6 subtables to format 4 to prevent 16-bit uint overflow.
    Ensures Platform 1, platEncID 1 (Macintosh Japanese / CP932 / GDI) format 4 subtable exists.
    """
    if not pua_map:
        best = font.getBestCmap() or {}
        pua_map = {cp: name for cp, name in best.items() if PUA_START <= cp <= PUA_END}

    if not pua_map:
        print("  [WARN] update_font_cmap_with_pua: No PUA entries provided or found in font")
        return

    # 1. Update all existing subtables (format != 6) across all platforms
    for tbl in font['cmap'].tables:
        if hasattr(tbl, 'cmap') and tbl.format != 6:
            tbl.cmap.update(pua_map)

    # 2. Convert any Platform 1 format 6 subtable to format 4
    for i, tbl in enumerate(list(font['cmap'].tables)):
        if tbl.platformID == 1 and tbl.format == 6:
            new_sub = CmapSubtable.newSubtable(4)
            new_sub.platformID = tbl.platformID
            new_sub.platEncID = tbl.platEncID
            new_sub.language = getattr(tbl, 'language', 0)
            existing_cmap = {k: v for k, v in tbl.cmap.items() if k <= 0xFFFF} if hasattr(tbl, 'cmap') else {}
            existing_cmap.update(pua_map)
            new_sub.cmap = existing_cmap
            font['cmap'].tables[i] = new_sub

    # 3. Ensure Platform 1, platEncID 1 (Macintosh Japanese / CP932 / GDI) format 4 subtable exists
    has_p1_enc1 = any(t.platformID == 1 and t.platEncID == 1 and t.format == 4 for t in font['cmap'].tables)
    if not has_p1_enc1:
        p1_jp = CmapSubtable.newSubtable(4)
        p1_jp.platformID = 1
        p1_jp.platEncID = 1
        p1_jp.language = 0
        best_cmap = font.getBestCmap() or {}
        p1_jp_cmap = {k: v for k, v in best_cmap.items() if k <= 0xFFFF}
        p1_jp_cmap.update(pua_map)
        p1_jp.cmap = p1_jp_cmap
        font['cmap'].tables.append(p1_jp)

    print(f"  [OK] R2 Cmap Fix applied: updated {len(pua_map)} PUA entries across cmap subtables")


# ══════════════════════════════════════════════════════════════════
# SECTION 4: MEASURE & RENDER SCALE
# ══════════════════════════════════════════════════════════════════

def measure_font(font_path: str, pua_start=PUA_START, pua_end=PUA_END) -> dict:
    """Read advance width metrics of PUA glyphs directly from TTF font."""
    font    = TTFont(font_path)
    upm     = font['head'].unitsPerEm
    cmap    = font.getBestCmap() or {}
    hmtx    = font['hmtx']

    advances = []
    for cp, name in cmap.items():
        if pua_start <= cp <= pua_end:
            if name in hmtx.metrics:
                adv = hmtx.metrics[name][0]
                advances.append(adv)

    if not advances:
        return {"pua_count": 0, "avg_advance": 0, "min_advance": 0,
                "max_advance": 0, "upm": upm, "advances": []}

    return {
        "pua_count":   len(advances),
        "avg_advance": sum(advances) / len(advances),
        "min_advance": min(advances),
        "max_advance": max(advances),
        "upm":         upm,
        "advances":    advances,
    }


def load_render_scale(mapping_path: str | None) -> float:
    """Load RENDER_SCALE_FACTOR from thai_pua_mapping.json if present."""
    if not mapping_path or not os.path.exists(mapping_path):
        return 1.0
    try:
        with open(mapping_path, encoding='utf-8') as f:
            data = json.load(f)
        r = data.get("meta", {}).get("render_scale_factor", 1.0)
        return float(r) if r else 1.0
    except Exception as e:
        print(f"  [WARN] cannot load mapping: {e} — using render=1.0")
        return 1.0


# ══════════════════════════════════════════════════════════════════
# SECTION 5: R3 FONT PATCHING (ADVANCE WIDTH & GEOMETRY SCALING)
# ══════════════════════════════════════════════════════════════════

def patch_font_spacing(
    input_path: str,
    output_path: str,
    adv_ratio: float,
    scale_x: float = 1.0,
    scale_y: float = 1.0,
    fix_cmap: bool = False,
    rsb_pad: int = 10,
    pua_start: int = PUA_START,
    pua_end:   int = PUA_END,
) -> dict:
    """
    R3 & R2: Adjust PUA glyph advance width, 2D geometry scale (--scale-x, --scale-y, --scale),
    and optionally fix Platform 1 cmap format 6 subtables (--fix-cmap).

    Formula:
      new_adv = max(floor(old_adv * adv_ratio * scale_x), xMax + rsb_pad)
      enforcing advanceWidth >= xMax + padding (RSB safety padding).
    """
    print(f"  Reading: {input_path}")
    font = TTFont(input_path)
    upm  = font['head'].unitsPerEm
    cmap = font.getBestCmap() or {}
    hmtx = font['hmtx']
    glyf = font['glyf']

    # Identify PUA glyphs
    pua_glyphs = {
        cp: name
        for cp, name in cmap.items()
        if pua_start <= cp <= pua_end
    }

    if not pua_glyphs:
        raise ValueError(
            f"No PUA glyphs found in range U+{pua_start:04X}–U+{pua_end:04X} in {input_path}"
        )

    print(f"  Found {len(pua_glyphs)} PUA glyphs | adv_ratio={adv_ratio:.4f} | scale_x={scale_x:.4f} | scale_y={scale_y:.4f} | fix_cmap={fix_cmap}")

    # R2: Apply Cmap Fix if requested
    if fix_cmap:
        update_font_cmap_with_pua(font, pua_glyphs)

    before_advances = []
    after_advances  = []

    for cp, name in pua_glyphs.items():
        if name not in hmtx.metrics:
            continue

        old_adv, old_lsb = hmtx.metrics[name]
        before_advances.append(old_adv)

        xMax = None
        if name in glyf:
            g = glyf[name]
            # R3: Scale glyph contour geometry if scale_x != 1.0 or scale_y != 1.0
            if (scale_x != 1.0 or scale_y != 1.0) and hasattr(g, 'numberOfContours'):
                if g.numberOfContours > 0:
                    g.coordinates.scale((scale_x, scale_y))
                    g.coordinates.toInt()
                    g.recalcBounds(glyf)
                elif g.numberOfContours < 0:
                    for comp in g.components:
                        comp.xScale *= scale_x
                        comp.yScale *= scale_y
                        comp.dx = int(round(comp.dx * scale_x))
                        comp.dy = int(round(comp.dy * scale_y))
                    g.recalcBounds(glyf)

            if hasattr(g, 'xMax'):
                xMax = g.xMax

        # R3: Calculate new advance width with RSB safety padding
        base_adv = math.floor(old_adv * adv_ratio * scale_x)
        if xMax is not None:
            new_adv = max(base_adv, xMax + rsb_pad)
        else:
            new_adv = max(1, base_adv)

        # Update LSB if xMin changed from contour scaling
        new_lsb = old_lsb
        if name in glyf and hasattr(glyf[name], 'xMin'):
            new_lsb = glyf[name].xMin

        hmtx.metrics[name] = (new_adv, new_lsb)
        after_advances.append(new_adv)

    avg_before = sum(before_advances) / len(before_advances)
    avg_after  = sum(after_advances)  / len(after_advances)

    print(f"  Before: avg={avg_before:.0f}u ({avg_before/upm*100:.0f}% of full-width)")
    print(f"  After:  avg={avg_after:.0f}u ({avg_after/upm*100:.0f}% of full-width)")
    print(f"  Saving output: {output_path}")

    font.save(output_path)

    # Sync to DFRule71-thai-patched.ttf if patching DFRule71.ttf for verify_m2.py compatibility
    abs_out = os.path.abspath(output_path)
    abs_patched = os.path.abspath("DFRule71-thai-patched.ttf")
    if os.path.basename(abs_out).lower() == "dfrule71.ttf" and abs_out != abs_patched:
        font.save(abs_patched)
        print(f"  Synced output to: {abs_patched}")

    return {
        "patched_count": len(pua_glyphs),
        "upm":           upm,
        "avg_before":    avg_before,
        "avg_after":     avg_after,
        "min_before":    min(before_advances),
        "max_before":    max(before_advances),
        "min_after":     min(after_advances),
        "max_after":     max(after_advances),
    }


# Thai leading vowels (สระหน้า) — these are rendered BEFORE the consonant
# but in the PUA system each gets its own 1000u cell, causing visual gaps
LEADING_VOWELS = set('เแโไใ')


def shift_leading_vowels(
    font_path: str,
    output_path: str,
    mapping_path: str = None,
    pua_start: int = PUA_START,
    pua_end: int = PUA_END,
    right_margin: int = 20,
) -> dict:
    """
    Shift leading vowel glyphs (เ, แ, โ, ไ, ใ) to the RIGHT edge of their
    advance width cell so they visually connect with the following consonant
    in the game engine's fixed-width grid.

    The SiglusEngine renders each PUA glyph in a fixed 1000u cell.
    Leading vowels are narrow (~300-500u) and placed at the left of the cell,
    causing a large gap before the next consonant.
    By shifting them to the right edge, they appear to "lean into" the next char.

    right_margin: gap between glyph right edge and cell right edge (default: 20u)
    """
    font = TTFont(font_path)
    upm  = font['head'].unitsPerEm
    glyf = font['glyf']
    hmtx = font['hmtx']
    cmap = font.getBestCmap() or {}

    # Identify leading vowel PUA glyphs
    leading_vowel_cps = set()

    # Method 1: Use mapping file if available
    if mapping_path and os.path.exists(mapping_path):
        with open(mapping_path, encoding='utf-8') as f:
            data = json.load(f)
        c2p = data.get('cluster_to_pua', {})
        for cluster, pua_hex in c2p.items():
            if cluster in LEADING_VOWELS:
                leading_vowel_cps.add(int(pua_hex, 16))
    else:
        # Method 2: Try to find mapping in common locations
        for try_path in [
            os.path.join(os.path.dirname(os.path.abspath(font_path)), 'thai_pua_mapping.json'),
            os.path.join(os.path.dirname(os.path.abspath(__file__)), 'thai_pua_mapping.json'),
            'thai_pua_mapping.json',
        ]:
            if os.path.exists(try_path):
                with open(try_path, encoding='utf-8') as f:
                    data = json.load(f)
                c2p = data.get('cluster_to_pua', {})
                for cluster, pua_hex in c2p.items():
                    if cluster in LEADING_VOWELS:
                        leading_vowel_cps.add(int(pua_hex, 16))
                break

    if not leading_vowel_cps:
        print("  [WARN] shift_leading_vowels: No leading vowel PUA mappings found")
        print("         Provide --mapping thai_pua_mapping.json to enable this feature")
        return {"shifted": 0}

    shifted_count = 0
    for cp in leading_vowel_cps:
        if cp not in cmap:
            continue
        name = cmap[cp]
        if name not in glyf or name not in hmtx.metrics:
            continue

        g = glyf[name]
        adv, lsb = hmtx.metrics[name]

        if not hasattr(g, 'xMin') or not hasattr(g, 'xMax'):
            continue

        glyph_width = g.xMax - g.xMin
        # Target: place glyph so its right edge is at (adv - right_margin)
        target_xMin = adv - right_margin - glyph_width
        shift_amount = target_xMin - g.xMin

        if shift_amount <= 0:
            continue  # Already at the right edge or beyond

        # Shift all contour coordinates
        if hasattr(g, 'numberOfContours'):
            if g.numberOfContours > 0:
                coords = g.coordinates
                new_coords = []
                for x, y in coords:
                    new_coords.append((x + shift_amount, y))
                g.coordinates = type(coords)(new_coords)
                g.coordinates.toInt()
                g.recalcBounds(glyf)
            elif g.numberOfContours < 0:
                # Composite glyph
                for comp in g.components:
                    comp.dx += shift_amount
                g.recalcBounds(glyf)

        # Update LSB
        new_lsb = g.xMin if hasattr(g, 'xMin') else lsb
        hmtx.metrics[name] = (adv, new_lsb)
        shifted_count += 1

        vowel_char = None
        for cluster, pua_hex in c2p.items():
            if int(pua_hex, 16) == cp:
                vowel_char = cluster
                break
        print(f"    Shifted '{vowel_char or hex(cp)}': +{shift_amount}u → xMin={g.xMin} xMax={g.xMax} (adv={adv})")

    print(f"  [OK] Shifted {shifted_count} leading vowel glyphs to right edge")
    font.save(output_path)
    return {"shifted": shifted_count}

# ══════════════════════════════════════════════════════════════════
# SECTION 6: R4 PREVIEW GENERATOR (NO TOFU)
# ══════════════════════════════════════════════════════════════════

def generate_preview_image(
    built_font_path: str,
    out_path: str = "preview_spacing.png",
    thai_font_path: str = None,
    mapping_path: str = None,
    cols: int = 12,
):
    """
    R4: Renders a preview image (.png) without Tofu boxes.
    Renders PUA characters directly using built_font_path (the patched font).
    Renders sample Thai text header using dynamic find_thai_font().
    """
    BG          = (13, 17, 26)
    CARD_BG     = (22, 28, 40)
    CARD_BORDER = (42, 50, 68)
    CARD_MISSING= (60, 24, 28)
    TITLE_COLOR = (96, 189, 255)
    TEXT_COLOR  = (222, 226, 233)
    MUTED       = (140, 149, 165)
    BAD_COLOR   = (255, 120, 120)

    # Dynamic lookup for source Thai font
    src_font_file = find_thai_font(thai_font_path)
    src_label = os.path.basename(src_font_file) if src_font_file else "PIL Default Font"

    src_title_font  = load_pil_font(src_font_file, 26)
    src_meta_font   = load_pil_font(src_font_file, 15)
    src_sample_font = load_pil_font(src_font_file, 20)
    src_label_font  = load_pil_font(src_font_file, 12)

    # Load patched TTF font directly for rendering PUA characters
    built_font_cell = None
    build_load_err  = None
    try:
        built_font_cell = ImageFont.truetype(built_font_path, 38)
    except Exception as e:
        build_load_err = str(e)

    # Inspect PUA mappings from font's cmap
    p2c = {}
    if mapping_path and os.path.exists(mapping_path):
        try:
            with open(mapping_path, encoding='utf-8') as f:
                data = json.load(f)
            p2c = {int(k, 16): v for k, v in data.get('pua_to_cluster', {}).items()}
        except Exception:
            p2c = {}

    real_cmap = {}
    try:
        font_tt = TTFont(built_font_path, lazy=True)
        real_cmap = font_tt.getBestCmap() or {}
    except Exception:
        real_cmap = {}

    pua_cps = [cp for cp in range(PUA_START, PUA_END + 1) if cp in real_cmap]
    if not pua_cps:
        # Fallback to standard PUA inspection range
        pua_cps = list(range(0xE000, 0xE13F + 1))

    n_clusters = len(pua_cps)
    rows = math.ceil(n_clusters / cols)
    cell_w, cell_h, gap = 96, 76, 10

    grid_w   = cols * (cell_w + gap) + gap
    canvas_w = max(grid_w + 60, 980)

    header_h  = 90
    sample_h  = 40 + 30 * 3 + 20
    section_h = 30
    grid_h    = rows * (cell_h + gap) + gap
    canvas_h  = header_h + sample_h + section_h + grid_h + 30

    img  = Image.new("RGB", (canvas_w, canvas_h), BG)
    draw = ImageDraw.Draw(img)

    # Header
    margin = 30
    draw.text((margin, 16), f"{os.path.basename(built_font_path)} (CLANNAD Thai PUA Spacing Preview)",
              font=src_title_font, fill=TITLE_COLOR)
    now_str = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
    subtitle = f"Total PUA glyphs: {n_clusters}  |  Source Thai Font: {src_label}  |  Generated: {now_str}"
    draw.text((margin, 52), subtitle, font=src_meta_font, fill=MUTED)
    if build_load_err:
        draw.text((margin, 70), f"[WARN] Error loading output font: {build_load_err}",
                  font=src_meta_font, fill=BAD_COLOR)
    draw.line([(margin, header_h - 10), (canvas_w - margin, header_h - 10)],
              fill=CARD_BORDER, width=1)

    # Sample Text
    y = header_h + 6
    draw.text((margin, y), "Sample Thai text (rendered with source font):",
              font=src_meta_font, fill=MUTED)
    y += 28
    sample_lines = [
        "สวัสดีครับ ยินดีต้อนรับสู่โปรแกรมทดสอบฟอนต์ภาษาไทย CLANNAD",
        f"การปรับระยะ advance width และ horizontal scaling (--scale-x) เสร็จสิ้น",
        "ทดสอบคำสระ/วรรณยุกต์: กา สี ที ดี่ ยู่ ขี ปี่ รี มี ทุ รี ล้น ค่า สั้ห ตั้ห",
    ]
    for line in sample_lines:
        draw.text((margin + 10, y), line, font=src_sample_font, fill=TEXT_COLOR)
        y += 30

    # Glyph Grid (rendered with built font, zero Tofu)
    y += 20
    draw.text((margin, y), "Thai PUA Glyph Grid (rendered with built font):",
              font=src_meta_font, fill=MUTED)
    y += section_h
    grid_top = y
    missing_count = 0

    for i, pua_cp in enumerate(pua_cps):
        col, row = i % cols, i // cols
        x0 = margin + col * (cell_w + gap)
        y0 = grid_top + row * (cell_h + gap)
        char = chr(pua_cp)

        has_glyph = False
        if built_font_cell is not None and pua_cp in real_cmap:
            try:
                bb = built_font_cell.getbbox(char)
                if bb is not None and (bb[2] - bb[0]) > 0:
                    has_glyph = True
            except Exception:
                has_glyph = False

        if not has_glyph:
            missing_count += 1

        card_color = CARD_BG if has_glyph else CARD_MISSING
        draw.rounded_rectangle(
            [x0, y0, x0 + cell_w, y0 + cell_h], radius=8,
            fill=card_color, outline=CARD_BORDER, width=1)

        if has_glyph:
            try:
                bb = built_font_cell.getbbox(char)
                cw = bb[2] - bb[0]
                cx = x0 + (cell_w - cw) // 2 - bb[0]
                draw.text((cx, y0 + 4), char, font=built_font_cell, fill=(255, 255, 255))
            except Exception:
                draw.text((x0 + cell_w // 2 - 8, y0 + 14), "X", font=src_sample_font, fill=BAD_COLOR)
        else:
            draw.text((x0 + cell_w // 2 - 8, y0 + 14), "X", font=src_sample_font, fill=BAD_COLOR)

        cluster_lbl = p2c.get(pua_cp, "")
        if cluster_lbl:
            label_text = f"{cluster_lbl} (E{pua_cp - 0xE000:03X})"
        else:
            label_text = f"U+{pua_cp:04X}"
        draw.text((x0 + 6, y0 + cell_h - 18), label_text, font=src_label_font, fill=MUTED)

    img.save(out_path)
    print(f"  [OK] Preview image saved to: {out_path} (Missing glyphs: {missing_count})")


def preview_spacing(font_path: str, mapping_path: str | None = None, out_image: str = "preview_spacing.png", thai_font: str = None):
    """
    R4: Terminal metrics preview + preview image PNG generation.
    """
    m = measure_font(font_path)
    if m["pua_count"] == 0:
        print(f"[ERROR] No PUA glyphs found in {font_path}")
        return

    render_factor = load_render_scale(mapping_path)
    upm           = m["upm"]
    avg           = m["avg_advance"]

    print()
    print("=" * 70)
    print("  Thai Font Spacing Preview")
    print("=" * 70)
    print(f"  Font:         {font_path}")
    print(f"  PUA glyphs:   {m['pua_count']} (U+{PUA_START:04X}–U+{PUA_END:04X})")
    print(f"  UPM:          {upm}")
    print(f"  RenderScale:  {render_factor:.2f} {'(from mapping)' if mapping_path else '(default)'}")
    print(f"  Now avg:      {avg:.0f}u = {avg/upm*100:.0f}% of full-width")
    print(f"  Now min/max:  {m['min_advance']}u / {m['max_advance']}u")
    print(f"  Japanese ref: {upm}u (100%)")
    print()

    col_w = [20, 7, 7, 10, 9, 3]
    header = (f"{'Preset':<{col_w[0]}}  {'Render':>{col_w[1]}}  {'Adv':>{col_w[2]}}"
              f"  {'Est.Avg':>{col_w[3]}}  {'% of JA':>{col_w[4]}}")
    print(f"  {header}  Description")
    print("  " + "-" * 76)

    sorted_presets = sorted(
        PRESETS.items(),
        key=lambda kv: kv[1][1]
    )

    for name, (render_f, adv_f, desc) in sorted_presets:
        ratio   = adv_f / render_factor
        est_avg = avg * ratio
        pct     = est_avg / upm * 100
        marker  = " <-" if name == "v2.1_default" else "   "
        current_marker = " <- CURRENT" if abs(est_avg - avg) < 5 else ""
        print(f"  {name:<{col_w[0]}}  {render_f:>{col_w[1]}.2f}  {adv_f:>{col_w[2]}.2f}"
              f"  {est_avg:>{col_w[3]}.0f}u  {pct:>{col_w[4]}.0f}%"
              f" {marker}  {desc}{current_marker}")

    print()
    if out_image:
        generate_preview_image(
            built_font_path=font_path,
            out_path=out_image,
            thai_font_path=thai_font,
            mapping_path=mapping_path,
        )


# ══════════════════════════════════════════════════════════════════
# SECTION 7: COMPARE & DEMO
# ══════════════════════════════════════════════════════════════════

def compare_fonts(path_a: str, path_b: str,
                  label_a: str = "Before", label_b: str = "After"):
    """Compare PUA advance width metrics between two TTF fonts."""
    ma = measure_font(path_a)
    mb = measure_font(path_b)

    if ma["pua_count"] == 0 or mb["pua_count"] == 0:
        print("[ERROR] PUA glyphs missing in one or both fonts")
        return

    upm = ma["upm"]

    print()
    print("=" * 60)
    print("  Font Spacing Comparison")
    print("=" * 60)
    print(f"  {'':20s}  {'Before':>10}  {'After':>10}  {'Diff':>8}")
    print("  " + "-" * 54)

    rows = [
        ("PUA glyphs",  ma['pua_count'],   mb['pua_count'],   ""),
        ("Avg advance", ma['avg_advance'],  mb['avg_advance'],  "u"),
        ("Min advance", ma['min_advance'],  mb['min_advance'],  "u"),
        ("Max advance", ma['max_advance'],  mb['max_advance'],  "u"),
        ("% of JA",     ma['avg_advance']/upm*100,
                        mb['avg_advance']/upm*100, "%"),
    ]

    for label, va, vb, unit in rows:
        if isinstance(va, float):
            diff = vb - va
            sign = "+" if diff >= 0 else ""
            print(f"  {label:20s}  {va:>9.0f}{unit}  {vb:>9.0f}{unit}"
                  f"  {sign}{diff:>6.0f}{unit}")
        else:
            diff = vb - va
            sign = "+" if diff >= 0 else ""
            print(f"  {label:20s}  {va:>10}  {vb:>10}  {sign}{diff:>7}")

    ratio_change = mb['avg_advance'] / ma['avg_advance'] if ma['avg_advance'] > 0 else 1
    print()
    print(f"  Spacing ratio applied: x{ratio_change:.4f}")
    print()


def demo_metrics_standalone():
    """Display estimated advance metrics table without requiring a font file."""
    print()
    print("=" * 70)
    print("  Demo Metrics — Reference DFRule71.ttf (avg=543u, upm=1000)")
    print("=" * 70)
    avg_current = 543
    upm = 1000
    render_factor = 1.0

    print(f"\n  {'Preset':<20}  {'Render':>7}  {'Adv':>7}  {'Ratio':>8}"
          f"  {'Est.Avg':>10}  {'% of JA':>8}  Description")
    print("  " + "-" * 80)

    for name, (r, a, desc) in sorted(PRESETS.items(), key=lambda kv: kv[1][1]):
        ratio   = a / render_factor
        est_avg = int(avg_current * ratio)
        pct     = est_avg / upm * 100
        marker  = " <-" if name == "v2.1_default" else ""
        print(f"  {name:<20}  {r:>7.2f}  {a:>7.2f}  {ratio:>8.4f}"
              f"  {est_avg:>8}u    {pct:>6.0f}%  {desc}{marker}")
    print()


def interactive_patch(font_path: str, mapping_path: str | None = None):
    """Interactive mode to select preset or custom ratio."""
    preview_spacing(font_path, mapping_path)
    m             = measure_font(font_path)
    render_factor = load_render_scale(mapping_path)
    upm           = m["upm"]
    avg           = m["avg_advance"]

    print("Select preset (or type custom ratio e.g. 0.72):")
    for i, (name, (r, a, desc)) in enumerate(PRESETS.items(), 1):
        ratio   = a / render_factor
        est_avg = avg * ratio
        print(f"  {i}. {name} -> est.avg {est_avg:.0f}u ({est_avg/upm*100:.0f}%)")
    print(f"  c. Custom ratio")
    print(f"  q. Quit")
    print()

    choice = input("Select: ").strip().lower()
    if choice == 'q':
        return
    if choice == 'c':
        ratio_str = input("Enter ratio (e.g. 0.70): ").strip()
        try:
            adv_ratio = float(ratio_str)
            preset_used = f"custom({adv_ratio:.4f})"
        except ValueError:
            print("Invalid ratio")
            return
    else:
        try:
            adv_ratio = float(choice)
            preset_used = f"custom({adv_ratio:.4f})"
        except ValueError:
            try:
                idx = int(choice) - 1
                name, (r, a, desc) = list(PRESETS.items())[idx]
                adv_ratio   = a / render_factor
                preset_used = name
            except (ValueError, IndexError):
                print("Invalid choice")
                return

    stem = Path(font_path).stem
    ext  = Path(font_path).suffix
    default_out = str(Path(font_path).parent / f"{stem}-spacing-{preset_used}{ext}")
    print(f"\nSave output to: {default_out}")
    out_choice = input(f"Press Enter to confirm or enter path: ").strip()
    output_path = out_choice if out_choice else default_out

    result = patch_font_spacing(font_path, output_path, adv_ratio)
    print(f"\n[OK] Completed! {result['patched_count']} glyphs patched -> {output_path}")


# ══════════════════════════════════════════════════════════════════
# SECTION 8: MAIN CLI PARSER
# ══════════════════════════════════════════════════════════════════

def build_parser():
    parser = argparse.ArgumentParser(
        prog="thai_font_spacing.py",
        description="Thai Font Spacing & Patching Tool v2.2 (R1, R2, R3, R4 Standalone)",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="""
Examples:
  # Patch font with R2 Cmap fix, R3 horizontal scaling 1.2, and tight preset:
  python thai_font_spacing.py patch DFRule71.ttf --fix-cmap --scale-x 1.2 --preset tight

  # Preview font spacing and render preview_spacing.png image (R4):
  python thai_font_spacing.py preview DFRule71.ttf --out preview_spacing.png

  # Compare two fonts side-by-side:
  python thai_font_spacing.py compare DFRule71.ttf DFRule71-patched.ttf
"""
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    # patch
    p_patch = sub.add_parser("patch", help="Patch advance width, horizontal geometry scale, and cmap in font")
    p_patch.add_argument("font",              help="Input TTF font path (e.g. DFRule71.ttf)")
    p_patch.add_argument("--out", "-o",      help="Output font path (default: overwrite input font)")
    p_patch.add_argument("--preset", "-p",
                         choices=list(PRESETS.keys()) + ["custom"],
                         default="v2.1_default",
                         help="Preset name (default: v2.1_default)")
    p_patch.add_argument("--ratio", "-r",     type=float,
                         help="Custom advance ratio when using --preset custom")
    p_patch.add_argument("--scale-x",         type=float, default=None,
                         help="R3: Horizontal geometry scale factor")
    p_patch.add_argument("--scale-y",         type=float, default=None,
                         help="R3: Vertical geometry scale factor")
    p_patch.add_argument("--scale",           type=float, default=1.0,
                         help="R3: Uniform (X and Y) geometry scale factor (default: 1.0)")
    p_patch.add_argument("--fix-cmap",        action="store_true",
                         help="R2: Convert Platform 1 format 6 subtables to format 4 with PUA entries")
    p_patch.add_argument("--rsb-pad",         type=int, default=10,
                         help="R3: RSB safety padding units (default: 10)")
    p_patch.add_argument("--mapping", "-m",   default=None,
                         help="Path to thai_pua_mapping.json (optional)")
    p_patch.add_argument("--pua-start",       type=lambda x: int(x,16), default=PUA_START,
                         help=f"PUA start codepoint hex (default: {PUA_START:#06x})")
    p_patch.add_argument("--pua-end",         type=lambda x: int(x,16), default=PUA_END,
                         help=f"PUA end codepoint hex (default: {PUA_END:#06x})")
    p_patch.add_argument("--shift-vowels",    action="store_true",
                         help="Shift leading vowels (เ แ โ ไ ใ) to the right edge of their cell")
    p_patch.add_argument("--vowel-margin",    type=int, default=20,
                         help="Right margin for shifted vowels in font units (default: 20)")

    # preview
    p_prev = sub.add_parser("preview", help="Render preview table and preview_spacing.png without Tofu boxes")
    p_prev.add_argument("font",               nargs="?", default="DFRule71.ttf", help="Font path to preview (default: DFRule71.ttf)")
    p_prev.add_argument("--out", "-o",        default="preview_spacing.png", help="Output PNG image path (default: preview_spacing.png)")
    p_prev.add_argument("--thai-font",        default=None, help="Source Thai font path override")
    p_prev.add_argument("--mapping", "-m",   default=None, help="Path to thai_pua_mapping.json (optional)")

    # measure
    p_meas = sub.add_parser("measure", help="Measure PUA advance metrics")
    p_meas.add_argument("font")
    p_meas.add_argument("--pua-start", type=lambda x: int(x,16), default=PUA_START)
    p_meas.add_argument("--pua-end",   type=lambda x: int(x,16), default=PUA_END)

    # compare
    p_cmp = sub.add_parser("compare", help="Compare 2 fonts side-by-side")
    p_cmp.add_argument("font_a", help="First font")
    p_cmp.add_argument("font_b", help="Second font")
    p_cmp.add_argument("--label-a", default="Before")
    p_cmp.add_argument("--label-b", default="After")

    # interactive
    p_int = sub.add_parser("interactive", help="Interactive preset selection")
    p_int.add_argument("font")
    p_int.add_argument("--mapping", "-m", default=None)

    # demo-metrics
    sub.add_parser("demo-metrics", help="Show metrics for all presets")

    return parser


def main():
    parser = build_parser()
    args   = parser.parse_args()

    if args.cmd == "patch":
        if args.preset == "custom":
            if args.ratio is None:
                parser.error("--preset custom requires --ratio <float>")
            adv_ratio = args.ratio
        else:
            render_f, adv_f, _ = PRESETS[args.preset]
            render_scale = load_render_scale(args.mapping)
            adv_ratio    = adv_f / render_scale

        if not (0 < adv_ratio <= 2.0):
            parser.error(f"ratio {adv_ratio:.4f} must be in (0, 2.0]")

        scale_x = args.scale_x if args.scale_x is not None else args.scale
        scale_y = args.scale_y if args.scale_y is not None else args.scale

        output_path = args.out or args.font

        print()
        print(f"Patching Font: {args.font}")
        print(f"Preset: {args.preset} | ratio={adv_ratio:.4f} | scale-x={scale_x:.4f} | scale-y={scale_y:.4f} | fix-cmap={args.fix_cmap}")
        print()

        result = patch_font_spacing(
            input_path=args.font,
            output_path=output_path,
            adv_ratio=adv_ratio,
            scale_x=scale_x,
            scale_y=scale_y,
            fix_cmap=args.fix_cmap,
            rsb_pad=args.rsb_pad,
            pua_start=args.pua_start,
            pua_end=args.pua_end,
        )

        print()
        print("[OK] Patching complete!")
        print(f"  Glyphs patched: {result['patched_count']}")
        print(f"  Avg advance: {result['avg_before']:.0f}u -> {result['avg_after']:.0f}u "
              f"({result['avg_before']/result['upm']*100:.0f}% -> "
              f"{result['avg_after']/result['upm']*100:.0f}% of JA UPM)")
        print(f"  Output font: {output_path}")

        # Apply leading vowel shift if requested
        if args.shift_vowels:
            print()
            print("Shifting leading vowels (เ แ โ ไ ใ) to right edge...")
            vowel_result = shift_leading_vowels(
                font_path=output_path,
                output_path=output_path,
                mapping_path=args.mapping,
                pua_start=args.pua_start,
                pua_end=args.pua_end,
                right_margin=args.vowel_margin,
            )
            print(f"  Vowels shifted: {vowel_result['shifted']}")

    elif args.cmd == "preview":
        preview_spacing(
            font_path=args.font,
            mapping_path=args.mapping,
            out_image=args.out,
            thai_font=args.thai_font,
        )

    elif args.cmd == "measure":
        m = measure_font(args.font, args.pua_start, args.pua_end)
        print()
        print(f"Measure: {args.font}")
        print(f"  PUA glyphs:  {m['pua_count']}")
        print(f"  UPM:         {m['upm']}")
        print(f"  Avg advance: {m['avg_advance']:.0f}u = {m['avg_advance']/m['upm']*100:.0f}%")
        print(f"  Min advance: {m['min_advance']}u")
        print(f"  Max advance: {m['max_advance']}u")

    elif args.cmd == "compare":
        compare_fonts(args.font_a, args.font_b, args.label_a, args.label_b)

    elif args.cmd == "interactive":
        interactive_patch(args.font, args.mapping)

    elif args.cmd == "demo-metrics":
        demo_metrics_standalone()


if __name__ == "__main__":
    main()
