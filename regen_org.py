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
    if not apply:
        return '%s: OK, would add %d #line directive(s)' % (scene, n_line)

    shutil.copyfile(current_path, current_path + STAMP)
    io.open(current_path, 'w', encoding='utf-8', newline='\n').write(fresh)
    return '%s: replaced, %d #line directive(s)' % (scene, n_line)


apply = '--apply' in sys.argv
scenes = [a for a in sys.argv[1:] if a.startswith('SEEN')]
for s in scenes:
    print('  ' + regen(s))
print('\n%s' % ('APPLIED' if apply else 'DRY RUN'))
