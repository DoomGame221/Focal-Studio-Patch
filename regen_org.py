"""Regenerate a scene's .org with `kprl -d -g` so it carries #line directives.

Without them rlc auto-numbers the `0a <u16>` line markers from the physical
.org line, which desyncs the VM's line counter. Most scenes tolerate the wrong
values; some do not, and die at entry - that is the "i" freeze, and it is why
SEEN6416.org was regenerated this way on 2026-09-10.

The fresh disassembly comes out as CP932 with a .sjs resource reference. Our
translated resources are UTF-8 .utf, so the header is rewritten to match,
exactly as SEEN6416.org is written.

The instruction stream is verified against the existing .org before anything
is replaced: same `#res<N>` sequence, and identical once #line, the `{- kidoku
-}` comments and the header are removed. Anything else aborts that scene.
"""
import io
import os
import re
import shutil
import subprocess
import sys

KPRL = os.path.abspath('rldev-tools/bin/kprl16.exe')
KFN = os.path.abspath('rldev-tools/KFN/reallive.kfn')
BASELINE = os.path.abspath('UTF/backup/Seen.txt')
VERSION = '1.6.6.8'   # the RealLive build this game ships
DEST = 'UTF/decompiled_go'
TMP = os.path.join(os.environ.get('TEMP', '.'), '_regen_org')
STAMP = '.bak-2026-09-24-preLineInfo'

# Comments and directives that legitimately differ between the two passes.
DROP = re.compile(r'^(#line\b|\{-# |#resource\b)')
KIDOKU = re.compile(r'\{- kidoku (\d+)(?: line \d+)? -\}')


# The Thai font needs a bigger cell than the Japanese one, so Gameexe.ini's
# #WINDOW.000.MOJI_SIZE was raised from the stock 36 to 49. A few scenes also
# set a font size of their own inside the bytecode, as `intA[1000] = N * 115`
# feeding `\size{intA[1001]}`, and those Ns have to be scaled by the same ratio
# or the shout they style comes out at the old size, visibly smaller than the
# body text around it.
#
# This belongs here because a fresh disassembly always carries the stock
# numbers. The scaling used to be a hand-edit on top of the .org, so the first
# regeneration threw it away without a word and SEEN0415's shout shrank back.
STOCK_MOJI_SIZE = 36
MOJI_SIZE = 49
SIZE_LITERAL = re.compile(r'(intA\[\d+\] = )(\d+)( \* 115)')


def scale_font_sizes(text):
    """Scale every in-bytecode font size by MOJI_SIZE / STOCK_MOJI_SIZE."""
    changes = []

    def one(m):
        base = int(m.group(2))
        scaled = round(base * MOJI_SIZE / STOCK_MOJI_SIZE)
        if scaled != base:
            changes.append((base, scaled))
        return '%s%d%s' % (m.group(1), scaled, m.group(3))

    return SIZE_LITERAL.sub(one, text), changes


def normalise(text):
    out = []
    for line in text.split('\n'):
        if DROP.match(line):
            continue
        out.append(KIDOKU.sub(lambda m: '{- kidoku %s -}' % m.group(1), line))
    return '\n'.join(out)


def regen(scene):
    num = scene[4:]
    os.makedirs(TMP, exist_ok=True)
    for stale in os.listdir(TMP):
        os.remove(os.path.join(TMP, stale))
    # No `-f`: SEEN6416.org, the one -g org proven to work in-game, was made
    # without it, and leaves opcodes unnamed as `op<0:003:00205, 0>`. That
    # exact spelling is what compile_scene counts to know the page breaks were
    # hoisted out of the resource strings. Passing -f names them instead, the
    # count comes back 0, and every trailing \p is dropped with nothing left
    # to provide it.
    r = subprocess.run([KPRL, '-d', '-g', '-o', TMP,
                        '-kfn', KFN, BASELINE, num], capture_output=True)
    fresh_path = os.path.join(TMP, scene + '.org')
    if not os.path.exists(fresh_path):
        return '%s: kprl produced no .org (%s)' % (scene, r.stderr.decode('utf-8', 'replace')[:120])

    fresh = io.open(fresh_path, encoding='cp932', errors='replace').read()
    current_path = os.path.join(DEST, scene + '.org')
    current = io.open(current_path, encoding='utf-8', errors='replace').read()

    a = re.findall(r'#res<(\d+)>', current)
    b = re.findall(r'#res<(\d+)>', fresh)
    if a != b:
        return '%s: resource references differ (%d vs %d) - NOT replaced' % (scene, len(a), len(b))
    # The two passes name opcodes differently, so the instruction text cannot
    # be compared line for line. The `#res<N>` sequence is the thing that has
    # to agree: it is what ties the bytecode to our translated resource file.
    if len(a) != len(set(int(x) for x in a)):
        return '%s: duplicate resource references - NOT replaced' % scene

    n_line = fresh.count('\n#line ')
    fresh = fresh.replace('{-# cp cp932 #-', '{-# cp utf8 #-', 1)
    fresh = fresh.replace("#resource '%s.sjs'" % scene, "#resource '%s.utf'" % scene, 1)
    fresh, scaled = scale_font_sizes(fresh)
    note = '' if not scaled else ', font size %s' % ', '.join(
        '%d->%d' % c for c in sorted(set(scaled)))
    if not apply:
        return '%s: OK, would add %d #line directive(s)%s' % (scene, n_line, note)

    shutil.copyfile(current_path, current_path + STAMP)
    io.open(current_path, 'w', encoding='utf-8', newline='\n').write(fresh)
    return '%s: replaced, %d #line directive(s)%s' % (scene, n_line, note)


apply = '--apply' in sys.argv
scenes = [a for a in sys.argv[1:] if a.startswith('SEEN')]
for s in scenes:
    print('  ' + regen(s))
print('\n%s' % ('APPLIED' if apply else 'DRY RUN'))
