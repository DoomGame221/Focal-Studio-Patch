# -*- coding: utf-8 -*-
"""List every splice that lands with no space on either side, with full text."""
import io
import os
import re
import sys

sys.stdout.reconfigure(encoding='utf-8', errors='replace')
# run from the folder that holds UTF/decompiled_go

TAG = re.compile(r'^\\\{[^}]*\}')
THAI = re.compile(r'[\u0e00-\u0e7f]')
HARD = chr(92) + ' '


def slots(p):
    d = {}
    for line in io.open(p, encoding='utf-8', errors='replace'):
        m = re.match(r'<(\d{4})> (.*?)\r?\n?$', line)
        if m:
            d.setdefault(m.group(1), m.group(2))
    return d


def openers(scene):
    txt = io.open(f"UTF/decompiled_go/{scene}.org", encoding='utf-8',
                  errors='replace').read().split('\n')
    real = {}
    for i, l in enumerate(txt):
        m = re.match(r'^#res<(\d{4})>\s*$', l.strip())
        if not m:
            continue
        nxt = [x.strip() for x in txt[i + 1:i + 4]]
        if not nxt:
            continue
        if re.search(r'farcall(_with)? \(9820, 4\d\)', nxt[0]):
            real[m.group(1)] = 'PLAYER-NAME'
        else:
            w = re.search(r"\(9820, 3, special<1>\('([^']*)'\)\)", nxt[0])
            if w:
                real[m.group(1)] = w.group(1)
    return real


for sc in sys.argv[1:]:
    th = slots(f"UTF/decompiled_go/{sc}.utf")
    print("=" * 5, sc)
    for k, what in sorted(openers(sc).items()):
        nxt = f"{int(k) + 1:04d}"
        if k not in th or nxt not in th:
            continue
        a, b = th[k], th[nxt]
        if not TAG.sub('', a).strip():
            continue
        lsp = a.endswith(' ') or a.endswith(HARD)
        rsp = b.startswith(' ') or b.startswith(HARD) or (b[:1] and not THAI.match(b[:1]))
        if lsp and rsp:
            continue
        if not lsp and not rsp:
            print(f"  <{k}> splices [{what}]")
            print(f"     A = {a!r}")
            print(f"     B = {b!r}")
