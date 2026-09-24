#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
sync_to_patch.py - Publish Clannad-Experimental-Lab (Lab) -> Clannad-TH-Patch (Patch)

Copies the files the public repo is supposed to carry, and nothing else.

What counts as "supposed to carry" is decided by Patch's own git, not by a
hand-kept list here: a path is in scope when Patch tracks it, or when Patch's
.gitignore does not exclude it. That single rule keeps build junk out of the
repo and, far more importantly, keeps this script's hands off the bulk assets
that only ever live in Patch - `installer/vn/` (~766 MB of built .g00 art),
`installer/Output/`, `Images.fc.xz`, the root `Seen.txt`/`DFRule71.ttf` build
outputs. An earlier version of this script was gitignore-blind and deleted
2.4 GB of artwork that had no backup.

Deleting is opt-in for the same reason. By default a Patch-only file is
reported and left alone; `--prune` removes them, and even then only files that
git tracks - anything untracked is a local artifact and is never deleted.

Usage:
  python sync_to_patch.py                  # dry run (default) - safe, read-only
  python sync_to_patch.py --apply          # copy new/changed files into Patch
  python sync_to_patch.py --apply --prune  # also delete tracked Patch-only files
  python sync_to_patch.py --apply --force  # proceed even though Patch has
                                           # uncommitted changes this would
                                           # overwrite (they WILL be lost)
"""
import argparse
import filecmp
import shutil
import subprocess
import sys
from pathlib import Path

LAB = Path(r"C:\Users\Doomg\Downloads\My-Coding-Project\Clannad-Experimental-Lab")
PATCH = Path(r"C:\Users\Doomg\Downloads\My-Coding-Project\Clannad-TH-Patch")

# Cheap pre-filter so the walk never descends into directories with tens of
# thousands of files. Everything else is left to Patch's .gitignore.
EXCLUDE_DIRS = {
    ".git", ".gocache", ".gotmp", "target", "__pycache__", "node_modules",
    # Local snapshots of the whole tree - hundreds of MB, and git history
    # already serves this purpose in Patch.
    "BackUp",
}


def is_junk_name(name: str) -> bool:
    """Backup files from in-place edits. Patch's .gitignore covers these too,
    but they are numerous enough that skipping them early is worth it."""
    return name.startswith(".bak") or ".bak-" in name or name.endswith(".pre-audit.bak")


def walk_files(root: Path):
    """Yield relative paths of every file under root, minus the cheap exclusions."""
    for p in root.rglob("*"):
        if p.is_dir():
            continue
        rel = p.relative_to(root)
        if any(part in EXCLUDE_DIRS for part in rel.parts):
            continue
        if is_junk_name(p.name):
            continue
        yield rel


def _git(repo: Path, *args: str, stdin: str | None = None) -> str:
    # Force UTF-8 in both directions: some scene files carry non-ASCII names,
    # and Python would otherwise decode git's output as the console codepage
    # and die on the first such byte. `core.quotepath=false` stops git
    # escaping those names into octal on the way out.
    out = subprocess.run(
        ["git", "-c", "core.quotepath=false", *args],
        cwd=repo, capture_output=True,
        input=stdin.encode("utf-8") if stdin is not None else None,
    ).stdout
    return out.decode("utf-8", errors="surrogateescape")


def tracked_files(repo: Path) -> set[str]:
    out = _git(repo, "ls-files", "-z")
    return {p for p in out.split("\0") if p}


def ignored_files(repo: Path, rels: set[str]) -> set[str]:
    """Subset of `rels` that repo's exclude rules match.

    `check-ignore` is asked in one batch; --no-index makes it answer about the
    rules alone, so a file that is both tracked and matched by a rule (such as
    installer/PatchConfig.ini) is reported here and re-admitted by the caller.
    """
    if not rels:
        return set()
    out = _git(repo, "check-ignore", "--no-index", "--stdin", "-z",
               stdin="\0".join(sorted(rels)))
    return {p for p in out.split("\0") if p}


def in_scope(repo: Path, rels: set[str]) -> set[str]:
    """Paths the public repo is supposed to carry: tracked, or not ignored."""
    tracked = tracked_files(repo)
    ignored = ignored_files(repo, rels)
    return {r for r in rels if r in tracked or r not in ignored}


def dirty_files(repo: Path) -> set[str]:
    """Paths with uncommitted changes, per `git status --porcelain`."""
    out = _git(repo, "status", "--porcelain")
    files = set()
    for line in out.splitlines():
        if not line.strip():
            continue
        path = line[3:].strip()          # porcelain: XY <path>, renames "old -> new"
        if " -> " in path:
            path = path.split(" -> ", 1)[1]
        files.add(path.strip('"'))
    return files


def show(label: str, mark: str, rels: list[str], limit: int = 40) -> None:
    if not rels:
        return
    print(f"\n{label}")
    for f in rels[:limit]:
        print(f"   {mark} {f}")
    if len(rels) > limit:
        print(f"   ... and {len(rels) - limit} more")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--apply", action="store_true",
                    help="Actually perform the sync (default is dry run).")
    ap.add_argument("--prune", action="store_true",
                    help="Also delete tracked files that exist only in Patch.")
    ap.add_argument("--force", action="store_true",
                    help="Proceed even if Patch has uncommitted changes this would overwrite.")
    args = ap.parse_args()

    if not LAB.is_dir():
        sys.exit(f"Lab folder not found: {LAB}")
    if not (PATCH / ".git").is_dir():
        sys.exit(f"Patch is not a git repository (its .gitignore decides what is in scope): {PATCH}")

    lab_all = {r.as_posix() for r in walk_files(LAB)}
    patch_all = {r.as_posix() for r in walk_files(PATCH)}

    lab_files = in_scope(PATCH, lab_all)
    patch_files = in_scope(PATCH, patch_all)
    out_of_scope = len(lab_all - lab_files) + len(patch_all - patch_files)

    to_add = sorted(lab_files - patch_files)
    patch_only = sorted(patch_files - lab_files)
    to_update = sorted(
        rel for rel in (lab_files & patch_files)
        if not filecmp.cmp(LAB / rel, PATCH / rel, shallow=False)
    )

    tracked = tracked_files(PATCH)
    to_remove = [r for r in patch_only if r in tracked] if args.prune else []
    kept = [r for r in patch_only if r not in to_remove]

    dirty = dirty_files(PATCH)
    at_risk = sorted(dirty & (set(to_update) | set(to_remove)))

    print(f"Lab:   {LAB}")
    print(f"Patch: {PATCH}")
    print(f"  {len(to_add)} file(s) to add (only in Lab)")
    print(f"  {len(to_update)} file(s) to update (differ)")
    print(f"  {len(to_remove)} file(s) to remove"
          + ("" if args.prune else "  (--prune not given; Patch-only files are kept)"))
    print(f"  {out_of_scope} path(s) ignored by Patch's .gitignore and left untouched")
    print()

    if at_risk:
        print(f"!! {len(at_risk)} file(s) with UNCOMMITTED changes in Patch would be overwritten/deleted:")
        for f in at_risk:
            print(f"   - {f}")
        print("   Commit or stash these in Patch first, or re-run with --force to proceed anyway")
        print("   (their uncommitted content WILL be lost).")
        print()
        if not args.force:
            if args.apply:
                sys.exit("Aborting --apply: uncommitted Patch-only changes would be lost. Use --force to override.")
            print("(dry run - would abort here without --force; nothing was changed)")
            print()

    if not args.apply:
        print("--- DRY RUN: no files were changed. Re-run with --apply to perform the sync. ---")
        show("Would ADD:", "+", to_add)
        show("Would UPDATE:", "*", to_update)
        show("Would REMOVE:", "-", to_remove)
        show("Only in Patch, KEPT (pass --prune to delete the tracked ones):", "?", kept)
        return

    if at_risk and not args.force:
        return  # belt and braces: the sys.exit above already handled this

    added = updated = removed = 0
    for rel in to_add:
        dest = PATCH / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(LAB / rel, dest)
        added += 1
    for rel in to_update:
        shutil.copy2(LAB / rel, PATCH / rel)
        updated += 1
    for rel in to_remove:
        try:
            (PATCH / rel).unlink()
            removed += 1
        except FileNotFoundError:
            pass

    if removed:
        # Clean up directories emptied by the removals. Never walks into an
        # excluded directory, so nothing outside the synced set is considered.
        for d in sorted(PATCH.rglob("*"), reverse=True):
            if d.is_dir() and not any(part in EXCLUDE_DIRS for part in d.relative_to(PATCH).parts):
                try:
                    d.rmdir()  # only succeeds if empty
                except OSError:
                    pass

    print(f"Done. Added {added}, updated {updated}, removed {removed}.")
    if kept:
        print(f"Left {len(kept)} Patch-only file(s) alone"
              + ("" if args.prune else " (--prune deletes the tracked ones)."))
    print("Review with `git status` / `git diff` in Patch before committing.")


if __name__ == "__main__":
    main()
