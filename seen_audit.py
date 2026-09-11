#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
seen_audit.py v2 — ตรวจสอบ/ซ่อมไฟล์ resource .utf ภาษาไทย เทียบกับต้นฉบับอังกฤษ
สำหรับโปรเจกต์ CLANNAD Thai Patch

ตรวจ 9 อย่างที่ทำให้เกมค้าง / ตัวอักษรเพี้ยน:

  FATAL
  E1  บรรทัด <NNNN> ที่ "ว่างเปล่า" ทั้งที่ต้นฉบับมีข้อความ
      -> rlc ลบคำสั่ง text statement ทิ้งทั้งบรรทัดอย่างเงียบๆ
         (สาเหตุ soft-lock ตรงจุด farcall (9820, 41) แทรกชื่อผู้เล่น)
  E2  บรรทัดที่ลงท้ายด้วย `\\` โดดๆ (ไม่มีตัวอักษรตามหลัง)
      -> rlc เขียน byte 0x5C ดิบลงไปในสตริง แล้ว RealLive VM อ่าน 0x5C
         เป็น escape ของเครื่องหมายคำพูดปิด สตริงจึงไม่จบ เอนจินพิมพ์ `"` และ
         byte ของ opcode (`#`) ออกมาแล้วค้าง — อาการ `...Tomoya"#`
         ยืนยันด้วยการคอมไพล์จริง:  `\\` -> 22 5C 22   /   `\\ ` -> 22 20 22
  E3  จำนวนบรรทัดไม่เท่าต้นฉบับ

  WARNING
  E4  control code \\p (page break) ที่หายไป
  E5  แท็กผู้พูด \\{...} ไม่ตรงต้นฉบับ (คำแปล "เลื่อนช่อง")
  E6  ชื่อใน #character ที่เข้ารหัส CP932 ไม่ได้ (เช่น 古Í)
  E7  บล็อก #character ที่หายไปทั้งบล็อกหรือขาดบางชื่อ
  E8  line ending \\r\\r\\n (CR ซ้อน)
  E9  cluster ภาษาไทยที่ไม่มีใน thai_pua_mapping.json

วิธีใช้:
  python seen_audit.py <ไทย.utf> <ต้นฉบับ.utf> [thai_pua_mapping.json]
  python seen_audit.py --fix <ไทย.utf> <ต้นฉบับ.utf> <ผลลัพธ์.utf>
  python seen_audit.py --fix-all <โฟลเดอร์ไทย> <โฟลเดอร์ต้นฉบับ> [--restore]

`--restore` จะกู้ไฟล์จาก .pre-audit.bak ก่อนซ่อม (ใช้เมื่อเคยซ่อมด้วยเวอร์ชันเก่า
ที่มีบั๊กตัด space ท้าย `\\ ` ทิ้ง)
"""
import sys, re, json, os, glob, shutil

LINE = re.compile(r'<(\d{4})>(.*)$')
TAG = re.compile(r'\\\{((?:[^{}]|\{[^{}]*\})*)\}')
SLOT_FILLER = '\\ '


def read(path):
    return open(path, 'rb').read().decode('utf-8', errors='replace')


def parse_slot(line):
    """คืน (index, text) โดย text ไม่ถูก trim เด็ดขาด — space ท้าย `\\ ` สำคัญมาก"""
    line = line.rstrip('\r')
    m = LINE.match(line)
    if not m:
        return None
    t = m.group(2)
    return int(m.group(1)), (t[1:] if t.startswith(' ') else t)


def parse(text):
    body, header = {}, []
    for raw in text.replace('\r\r\n', '\n').replace('\r\n', '\n').split('\n'):
        raw = raw.rstrip('\r')
        got = parse_slot(raw)
        if got:
            body[got[0]] = got[1]
        elif raw.lstrip().startswith('#character'):
            header.append(raw.rstrip())
    return header, body


def speaker(s):
    m = TAG.match(s)
    return m.group(1) if m else None


def char_name(line):
    m = re.match(r"\s*#character\s+'(.*)'\s*$", line)
    return m.group(1) if m else None


def cp932_ok(s):
    try:
        s.encode('cp932')
        return True
    except Exception:
        return False


def dangling_backslash(text):
    """True เมื่อลงท้ายด้วย backslash จำนวนคี่ (ตัวสุดท้ายไม่มีอะไรตามหลัง)"""
    n = 0
    for ch in reversed(text):
        if ch == '\\':
            n += 1
        else:
            break
    return n % 2 == 1


DIRECTIVE = re.compile(r'\\([A-Za-z_][A-Za-z0-9_]*)\{([^{}]*)\}')


def directives(text):
    """`\\name{arg}` engine directives (ไม่รวม \\m{} / \\l{} ที่เป็นสล็อตชื่อผู้เล่น)"""
    return [(m.group(1), m.group(2)) for m in DIRECTIVE.finditer(text)
            if m.group(1) not in ('m', 'l')]


def malformed_control_code(text):
    """`\\name\\{...}` — backslash เกินหน้าปีกกา ทำให้ rlc อ่าน `\\{` เป็นแท็กผู้พูด"""
    return re.search(r'\\[A-Za-z_][A-Za-z0-9_]*\\\{', text) is not None


def repair_control_codes(text):
    return re.sub(r'(\\[A-Za-z_][A-Za-z0-9_]*)\\\{', r'\1{', text)


def repair_directives(text, original):
    want = directives(original)
    out, seen, i = [], 0, 0
    for m in DIRECTIVE.finditer(text):
        out.append(text[i:m.start()])
        if m.group(1) in ('m', 'l'):
            out.append(m.group(0)); i = m.end(); continue
        if seen < len(want):
            out.append('\\%s{%s}' % want[seen])
        seen += 1
        i = m.end()
        stray = re.match(r'\{[^{}]*\}', text[i:])   # ปีกกาที่ค้างจากการพิมพ์ผิด
        if stray: i += stray.end()
    out.append(text[i:])
    for d in want[seen:]:
        out.append('\\%s{%s}' % d)
    return ''.join(out)


def is_thai(c):
    o = ord(c)
    return 0x0E01 <= o <= 0x0E3A or 0x0E3F <= o <= 0x0E5B


def audit(thai_path, orig_path, mapping_path=None):
    traw, oraw = read(thai_path), read(orig_path)
    th, tb = parse(traw)
    oh, ob = parse(oraw)
    p = {}
    p['E1_empty'] = sorted(i for i, v in tb.items()
                           if v.strip() == '' and ob.get(i, '').strip() != '')
    p['E2_dangling'] = sorted(i for i, v in tb.items() if dangling_backslash(v))
    p['E3_count'] = None if len(tb) == len(ob) else (len(tb), len(ob))
    p['E10_malformed'] = sorted(i for i, v in tb.items() if malformed_control_code(v))
    p['E11_directive'] = sorted(i for i in ob if directives(ob[i]) != directives(tb.get(i, '')))
    p['E4_lost_p'] = sorted(i for i, v in ob.items()
                            if v.rstrip().endswith('\\p')
                            and not tb.get(i, '').rstrip().endswith('\\p'))
    p['E5_speaker'] = sorted(i for i in ob if speaker(ob[i]) != speaker(tb.get(i, '')))
    declared = {char_name(l) for l in th if char_name(l)}
    ref_names = [char_name(l) for l in oh if char_name(l)]
    p['E6_corrupt_chars'] = [n for n in declared if n and not cp932_ok(n)]
    p['E7_missing_chars'] = [n for n in ref_names if n not in declared]
    used = {s for s in (speaker(v) for v in tb.values()) if s and not s.startswith('\\')}
    p['E7_undeclared'] = sorted(used - declared)
    p['E8_crcrlf'] = traw.count('\r\r\n')
    missing = set()
    if mapping_path and os.path.exists(mapping_path):
        c2p = json.load(open(mapping_path, encoding='utf-8'))['cluster_to_pua']
        known = set(''.join(c2p.keys()))
        for v in tb.values():
            for ch in v:
                if is_thai(ch) and ch not in known:
                    missing.add(ch)
    p['E9_unmapped'] = sorted(missing)
    p['_fatal'] = bool(p['E1_empty'] or p['E2_dangling'] or p['E3_count']
                       or p['E10_malformed'] or p['E11_directive'])
    return p, tb, ob, th, oh


def ranges(nums):
    out, s, prev = [], None, None
    for n in nums:
        if s is None:
            s = prev = n
        elif n == prev + 1:
            prev = n
        else:
            out.append((s, prev)); s = prev = n
    if s is not None:
        out.append((s, prev))
    return out


def report(thai_path, orig_path, mapping_path=None):
    p, tb, ob, th, oh = audit(thai_path, orig_path, mapping_path)
    print('=' * 74)
    print('AUDIT:', os.path.basename(thai_path), 'vs', os.path.basename(orig_path),
          '  ->', 'FATAL' if p['_fatal'] else 'ok')
    print('=' * 74)
    if p['E1_empty']:
        print(f"\n[E1 FATAL] ช่องข้อความว่างเปล่า: {len(p['E1_empty'])} บรรทัด")
        for i in p['E1_empty']:
            print(f"     <{i:04d}>  ต้นฉบับ = {ob[i]!r}   ->   ไทย = ''")
        print("     rlc จะลบคำสั่งข้อความบรรทัดนี้ออกจาก bytecode  แก้: ใส่ '\\ '")
    if p['E2_dangling']:
        print(f"\n[E2 FATAL] บรรทัดลงท้ายด้วย backslash โดดๆ: {p['E2_dangling']}")
        for i in p['E2_dangling']:
            print(f"     <{i:04d}>  ไทย = {tb[i]!r}   ต้นฉบับ = {ob.get(i)!r}")
        print("     ทำให้ 0x5C escape เครื่องหมายคำพูดปิด -> เห็น `\"#` แล้วเกมค้าง")
    if p['E3_count']:
        print(f"\n[E3 FATAL] จำนวนบรรทัดไม่ตรง: ไทย={p['E3_count'][0]} ต้นฉบับ={p['E3_count'][1]}")
    if p['E10_malformed']:
        print(f"\n[E10 FATAL] control code เขียนเป็น \\name\\{{...}}: {p['E10_malformed']}")
    if p['E11_directive']:
        print(f"\n[E11 FATAL] engine directive ไม่ตรงสคริปต์: {p['E11_directive']}")
        for i in p['E11_directive'][:8]:
            print(f"     <{i:04d}> OG={directives(ob[i])} TH={directives(tb.get(i,''))}")
    if p['E4_lost_p']:
        print(f"\n[E4] \\p ที่หายไป: {p['E4_lost_p']}")
    if p['E5_speaker']:
        rg = [r for r in ranges(p['E5_speaker']) if r[1] - r[0] >= 3]
        print(f"\n[E5] แท็กผู้พูดไม่ตรง: {len(p['E5_speaker'])} บรรทัด"
              + (f" | ช่วงยาว {rg[:8]} = คำแปลเลื่อนช่อง" if rg else ""))
    if p['E6_corrupt_chars']:
        print(f"\n[E6] #character ที่ CP932 เข้ารหัสไม่ได้: {p['E6_corrupt_chars']}")
    if p['E7_missing_chars']:
        print(f"[E7] #character ที่หายไปจากไฟล์ไทย: {p['E7_missing_chars']}")
    if p['E7_undeclared']:
        print(f"[E7] ผู้พูดที่ใช้ในบทแต่ไม่ได้ประกาศ: {p['E7_undeclared']}")
    if p['E8_crcrlf']:
        print(f"[E8] \\r\\r\\n: {p['E8_crcrlf']} จุด")
    if p['E9_unmapped']:
        print(f"[E9] อักขระไทยที่ไม่มีใน mapping: {p['E9_unmapped']}")
    print()
    return p


def fix(thai_path, orig_path, out_path):
    traw, oraw = read(thai_path), read(orig_path)
    oh, ob = parse(oraw)
    th, _ = parse(traw)

    rewrite_chars = bool(oh) and oh != th
    # ชื่อที่เพี้ยนใน #character ก็เพี้ยนในแท็ก \{...} ของบทด้วย จับคู่ตามตำแหน่ง
    name_repairs = []
    if rewrite_chars:
        old_names = [char_name(l) for l in th if char_name(l)]
        new_names = [char_name(l) for l in oh if char_name(l)]
        if len(old_names) == len(new_names):
            name_repairs = [(a, b) for a, b in zip(old_names, new_names)
                            if a != b and not cp932_ok(a)]
    lines = [l.rstrip('\r') for l in
             traw.replace('\r\r\n', '\n').replace('\r\n', '\n').split('\n')]
    first_slot = next((n for n, l in enumerate(lines) if parse_slot(l)), None)

    out, filled, pfix, dangle, tags_fixed = [], [], [], [], [0]
    ccfix, dirfix = [], []
    emitted = False
    for n, line in enumerate(lines):
        if line.lstrip().startswith('#character'):
            if not rewrite_chars:
                out.append(line)
            elif not emitted:
                out.extend(oh); emitted = True
            continue
        if rewrite_chars and not emitted and n == first_slot:
            out.extend(oh); out.append(''); emitted = True
        got = parse_slot(line)
        if got:
            i, t = got                      # ห้าม trim: space ท้าย '\ ' คือของจริง
            original = ob.get(i)
            for broken, good in name_repairs:
                tag = '\\{%s}' % broken
                if t.startswith(tag):
                    t = '\\{%s}' % good + t[len(tag):]
                    tags_fixed[0] += 1
                    break
            if t.strip() == '' and original is not None and original.strip() != '':
                t = SLOT_FILLER; filled.append(i)
            if malformed_control_code(t):
                t = repair_control_codes(t); ccfix.append(i)
            if original is not None and directives(original) != directives(t):
                t = repair_directives(t, original); dirfix.append(i)
            if dangling_backslash(t):
                if original is not None and original.strip() != '' \
                        and not dangling_backslash(original):
                    t = original
                else:
                    t = t + ' '
                dangle.append(i)
            if original is not None and original.rstrip().endswith('\\p') \
                    and not t.rstrip().endswith('\\p'):
                t = (t + '\\p') if t[-1:].isspace() else (t + ' \\p')
                pfix.append(i)
            out.append('<%04d> %s' % (i, t))
            continue
        out.append(line)

    open(out_path, 'w', encoding='utf-8', newline='').write('\r\n'.join(out))
    print(f"  -> {os.path.basename(out_path)}: filled={filled} dangling_fixed={dangle} "
          f"\\p={pfix} chars_rewritten={rewrite_chars} speaker_tags={tags_fixed[0]} "
          f"control_codes={ccfix} directives={dirfix}")
    return bool(filled or pfix or dangle or rewrite_chars or ccfix or dirfix)


def fix_all(thai_dir, orig_dir, restore=False):
    n_fixed = 0
    for path in sorted(glob.glob(os.path.join(thai_dir, '*.utf'))):
        scene = os.path.splitext(os.path.basename(path))[0]
        if '_' in scene:
            continue
        ref = os.path.join(orig_dir, scene + '.utf')
        if not os.path.exists(ref):
            continue
        bak = path + '.pre-audit.bak'
        if restore and os.path.exists(bak):
            shutil.copy(bak, path)
            print(f"{scene}: restored from {os.path.basename(bak)}")
        p, *_ = audit(path, ref)
        if not (p['_fatal'] or p['E4_lost_p'] or p['E7_missing_chars']
                or p['E6_corrupt_chars'] or p['E8_crcrlf']):
            continue
        if not os.path.exists(bak):
            shutil.copy(path, bak)
        if fix(path, ref, path):
            n_fixed += 1
        after, *_ = audit(path, ref)
        if after['_fatal']:
            print(f"  !! {scene} ยังมีปัญหา FATAL: E1={after['E1_empty']} "
                  f"E2={after['E2_dangling']} E3={after['E3_count']}")
    print(f"\nซ่อมทั้งหมด {n_fixed} ไฟล์")


if __name__ == '__main__':
    a = sys.argv[1:]
    if a and a[0] == '--fix-all':
        fix_all(a[1], a[2], restore='--restore' in a)
    elif a and a[0] == '--fix':
        fix(a[1], a[2], a[3])
    elif len(a) >= 2:
        report(a[0], a[1], a[2] if len(a) > 2 else None)
    else:
        print(__doc__)
