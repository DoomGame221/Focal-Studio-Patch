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

DECOMPILED = os.path.join('UTF', 'decompiled_go')
THAI = re.compile(r'[฀-๿]')
SLOT = re.compile(r'^<(\d+)> ?(.*)$')
# Speaker tags, `\s{...}` variable substitutions and bare commands are engine
# furniture, not text to translate.
FURNITURE = re.compile(r'\\\{[^}]*\}|\\[A-Za-z]+\{[^}]*\}|\\[A-Za-z]+|\\ ')
SYMBOLS_ONLY = re.compile(r'[.…。\s"\'!?*\-]*\Z')


def profile(path):
    slots = thai = real = symbolic = blank = chars = 0
    first = ''
    for line in io.open(path, encoding='utf-8', errors='replace'):
        m = SLOT.match(line.rstrip('\n'))
        if not m:
            continue
        body = m.group(2)
        slots += 1
        if THAI.search(body):
            thai += 1
        text = FURNITURE.sub('', body).strip()
        if not text:
            blank += 1
        elif SYMBOLS_ONLY.match(text):
            symbolic += 1
        else:
            real += 1
            chars += len(text)
            if not first:
                first = text
    return dict(slots=slots, thai=thai, real=real, symbolic=symbolic,
                blank=blank, chars=chars, first=first)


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
        # A scene counts as translated once most of its slots carry Thai; a
        # handful of Thai lines in an otherwise English scene does not.
        row['translated'] = row['thai'] > row['slots'] * 0.5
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

    shown = done if args.done else todo
    shown = sorted(shown, key=lambda r: (r['real'], r['chars']))
    if not args.all:
        shown = shown[:args.limit]

    print('%-4s %-10s %6s %6s %6s %6s  %s'
          % ('#', 'scene', 'slots', 'real', 'sym', 'chars', 'opens with'))
    for n, r in enumerate(shown, 1):
        print('%-4d %-10s %6d %6d %6d %6d  %s'
              % (n, r['scene'], r['slots'], r['real'], r['symbolic'], r['chars'], r['first'][:44]))

    if args.json:
        json.dump(rows, io.open(args.json, 'w', encoding='utf-8'),
                  ensure_ascii=False, indent=1)
        print('\nfull table -> %s' % args.json)


if __name__ == '__main__':
    main()
