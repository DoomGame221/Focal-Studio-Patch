#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
scene_queue.py - list the untranslated SEEN scenes, smallest first.

Translation order is by size now: finishing many small scenes first moves the
completion percentage and gets whole short days of the calendar playable,
instead of sinking a week into one 1,600-slot scene.

"Size" is the number of dialogue slots that actually need a translator. Slots
holding only a variable (`\\s{strS[0]}`), only punctuation, or nothing at all
are counted separately, because a scene can look big and be almost empty - the
UI scenes in particular are mostly engine placeholders.

Usage:
  python scene_queue.py              # the 40 smallest untranslated scenes
  python scene_queue.py --all        # every untranslated scene
  python scene_queue.py --limit 15
  python scene_queue.py --done       # what is already translated
  python scene_queue.py --json out.json
"""
import argparse
import io
import json
import os
import re
import sys

# The "next English line" column prints whatever the script happens to hold,
# and some scenes use characters outside the Windows console's default cp1252
# -- SEEN4510 opens on one containing U+2606. That crashed the whole listing
# partway through with a UnicodeEncodeError, so the console is asked for UTF-8
# and told to replace anything it still cannot draw.
if hasattr(sys.stdout, 'reconfigure'):
    sys.stdout.reconfigure(encoding='utf-8', errors='replace')

DECOMPILED = os.path.join('UTF', 'decompiled_go')
THAI = re.compile(r'[฀-๿]')
# Scenes the compiler refuses to rebuild: `compile_scene` in Rust-Tool packs
# their genuine bytecode straight through, because recompiling them crashes or
# freezes the game. Translating their text has no effect at all, so they are
# reported as BLOCKED rather than offered as easy work. Keep in step with
# `system_subroutines` in Rust-Tool/src/main.rs.
BLOCKED = {'SEEN0001', 'SEEN9032', 'SEEN9033', 'SEEN9034',
           'SEEN9075', 'SEEN9820', 'SEEN9999'}
# Slots that stay in English on purpose, so the scene is not offered again as
# unfinished work. SEEN9074 is a flip-book, not dialogue: its `You Are Dead!` /
# `You Are Die!` frames are an arcade game-over card whose joke IS the broken
# English, they arrive one English word at a time, and the slide is made out of
# the leading ideographic spaces. Its title card and `COMING SOON!!` are Thai.
KEPT_ENGLISH = {'SEEN9074': 40}
SLOT = re.compile(r'^<(\d+)> ?(.*)$')
# Punctuation only - nothing for a translator to do. The fullwidth forms are
# in the set too, because normalize_punctuation has already converted an
# already-translated line's ASCII marks to them.
SYMBOLS_ONLY = re.compile(r"""[.…。\s"'!?*~ー─―{}()（）．！？，、：；]*\Z""")


def strip_furniture(s):
    """Remove speaker tags, `\\s{...}` substitutions and bare commands.

    Brace counting, not a regex: `\\{\\m{B}}` nests, and a regex stopping at
    the first `}` left a stray brace behind that then read as English prose -
    which made every translated scene look unfinished.
    """
    out = []
    i = 0
    while i < len(s):
        if s[i] != '\\':
            out.append(s[i])
            i += 1
            continue
        i += 1                                    # the backslash
        while i < len(s) and (s[i].isalnum() or s[i] == '_'):
            i += 1                                # the command name
        if i < len(s) and s[i] == '{':
            depth = 0
            while i < len(s):
                if s[i] == '{':
                    depth += 1
                elif s[i] == '}':
                    depth -= 1
                    if depth == 0:
                        i += 1
                        break
                i += 1
        elif i < len(s) and s[i] == ' ':
            i += 1                                # the escaped space `\ `
    return ''.join(out)


def profile(path):
    slots = thai = real = symbolic = blank = left = chars = 0
    first = ''
    for line in io.open(path, encoding='utf-8', errors='replace'):
        m = SLOT.match(line.rstrip('\n'))
        if not m:
            continue
        body = m.group(2)
        slots += 1
        is_thai = bool(THAI.search(body))
        thai += is_thai
        text = strip_furniture(body).strip()
        if not text:
            blank += 1
        elif SYMBOLS_ONLY.match(text):
            symbolic += 1
        else:
            real += 1
            if not is_thai:
                # A real slot still carrying English: this is the work left.
                left += 1
                chars += len(text)
                if not first:
                    first = text
    return dict(slots=slots, thai=thai, real=real, symbolic=symbolic,
                blank=blank, left=left, chars=chars, first=first)


def collect(root):
    d = os.path.join(root, DECOMPILED)
    if not os.path.isdir(d):
        sys.exit('no %s under %s' % (DECOMPILED, root or '.'))
    out = []
    for fn in sorted(os.listdir(d)):
        if not fn.endswith('.utf'):
            continue
        stem = fn[:-4]
        # `_`-suffixed files are scratch copies the compiler skips.
        if '_' in stem:
            continue
        row = profile(os.path.join(d, fn))
        row['scene'] = stem
        # Done means no real slot is still English. Counting "more than half
        # the slots carry Thai" instead left SEEN9801 looking unfinished
        # forever: 34 of its 46 slots are `\s{}` substitutions that no
        # translator will ever touch, so it could never cross the halfway mark.
        row['kept'] = KEPT_ENGLISH.get(stem.upper(), 0)
        row['left'] -= row['kept']
        row['translated'] = row['left'] == 0
        row['blocked'] = stem.upper() in BLOCKED
        out.append(row)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--root', default='.')
    ap.add_argument('--limit', type=int, default=40)
    ap.add_argument('--all', action='store_true')
    ap.add_argument('--done', action='store_true', help='list the finished scenes instead')
    ap.add_argument('--json', metavar='PATH', help='also write the full table as JSON')
    args = ap.parse_args()

    rows = collect(args.root)
    done = [r for r in rows if r['translated']]
    todo = [r for r in rows if not r['translated']]

    total_slots = sum(r['slots'] for r in rows)
    done_slots = sum(r['slots'] for r in done)
    print('scenes: %d translated, %d remaining (%d of %d slots done = %.1f%%)'
          % (len(done), len(todo), done_slots, total_slots, 100.0 * done_slots / total_slots))
    print()

    kept = [r for r in rows if r['kept']]
    if kept:
        print('KEPT IN ENGLISH on purpose (counted as done):')
        for r in kept:
            print('  %s - %d slot(s)' % (r['scene'], r['kept']))
        print()

    blocked = [r for r in todo if r['blocked']]
    if blocked:
        print('BLOCKED - the compiler packs these through untouched, so'
              ' translating them does nothing:')
        print('  ' + ', '.join(r['scene'] for r in blocked))
        print()

    shown = done if args.done else [r for r in todo if not r['blocked']]
    shown = sorted(shown, key=lambda r: (r['left'], r['chars']))
    if not args.all:
        shown = shown[:args.limit]

    print('%-4s %-10s %6s %6s %6s %7s  %s'
          % ('#', 'scene', 'slots', 'real', 'left', 'chars', 'next English line'))
    for n, r in enumerate(shown, 1):
        print('%-4d %-10s %6d %6d %6d %7d  %s'
              % (n, r['scene'], r['slots'], r['real'], r['left'], r['chars'], r['first'][:42]))

    if args.json:
        json.dump(rows, io.open(args.json, 'w', encoding='utf-8'),
                  ensure_ascii=False, indent=1)
        print('\nfull table -> %s' % args.json)


if __name__ == '__main__':
    main()
