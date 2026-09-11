#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
sync_to_patch.py - Mirror Clannad-Experimental-Lab (Lab) -> Clannad-TH-Patch (Patch)

Replaces the manual "delete old files, copy new ones in" workflow with a
scripted mirror that:
  - never touches .git/ itself (git history is untouched)
  - skips build caches / junk that should never be copied (.gocache, .gotmp,
    Rust-Tool/target, __pycache__, *.bak*, *.pyc, node_modules) so junk
    cleaned from the Lab doesn't creep back into Patch
  - defaults to a DRY RUN: prints what would change, changes nothing
  - refuses to run for real (without --force) if Patch has its own
    uncommitted git changes that are NOT about to be overwritten with
    identical content by this sync - those are "Patch-only" edits that a
    blind mirror would silently destroy
  - only writes files whose content actually differs (mtime-only
    differences are not copied), so a sync with nothing to do is a no-op

Usage:
  python sync_to_patch.py                # dry run (default) - safe, read-only
  python sync_to_patch.py --apply         # actually perform the sync
  python sync_to_patch.py --apply --force # perform the sync even if Patch
                                           # has uncommitted changes Lab
                                           # doesn't have (they WILL be lost)
"""
import argparse
import filecmp
import shutil
import subprocess
import sys
from pathlib import Path

LAB = Path(r"C:\Users\Doomg\Downloads\My-Coding-Project\Clannad-Experimental-Lab")
PATCH = Path(r"C:\Users\Doomg\Downloads\My-Coding-Project\Clannad-TH-Patch")

# Directory names never to walk into / never to touch in PATCH, on either side.
EXCLUDE_DIRS = {
    ".git", ".gocache", ".gotmp", "target", "__pycache__", "node_modules",
    ".gocache", ".gotmp",
}
# Filename glob suffixes to skip entirely (build junk / backups).
EXCLUDE_SUFFIXES = (
    ".pyc", ".bak",
)
def is_excluded_name(name: str) -> bool:
    if name.startswith(".bak") or ".bak-" in name or name.endswith(".pre-audit.bak"):
        return True
    return any(name.endswith(suf) for suf in EXCLUDE_SUFFIXES)


def walk_files(root: Path):
    """Yield relative POSIX paths of every file under root, skipping excluded dirs/files."""
    for p in root.rglob("*"):
        if p.is_dir():
            continue
        if any(part in EXCLUDE_DIRS for part in p.relative_to(root).parts):
            continue
        if is_excluded_name(p.name):
            continue
        yield p.relative_to(root)


def git_dirty_files(repo: Path) -> set[str]:
    """Relative paths (posix, forward slashes) with uncommitted changes in repo, per `git status --porcelain`."""
    try:
        out = subprocess.run(
            ["git", "status", "--porcelain"],
            cwd=repo, capture_output=True, text=True, check=True,
        ).stdout
    except (subprocess.CalledProcessError, FileNotFoundError) as e:
        print(f"WARNING: could not run `git status` in {repo}: {e}", file=sys.stderr)
        return set()
    files = set()
    for line in out.splitlines():
        if not line.strip():
            continue
        # porcelain format: XY <path> (renames use "old -> new")
        path = line[3:].strip()
        if " -> " in path:
            path = path.split(" -> ", 1)[1]
        files.add(path.strip('"'))
    return files


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--apply", action="store_true", help="Actually perform the sync (default is dry run).")
    ap.add_argument("--force", action="store_true", help="Proceed even if Patch has uncommitted changes Lab doesn't have.")
    args = ap.parse_args()

    if not LAB.is_dir():
        sys.exit(f"Lab folder not found: {LAB}")
    if not PATCH.is_dir():
        sys.exit(f"Patch folder not found: {PATCH}")

    lab_files = set(walk_files(LAB))
    patch_files = set(walk_files(PATCH))

    to_add = sorted(lab_files - patch_files)                       # only in Lab
    to_remove = sorted(patch_files - lab_files)                    # only in Patch -> would be deleted
    common = lab_files & patch_files
    to_update = sorted(
        rel for rel in common
        if not filecmp.cmp(LAB / rel, PATCH / rel, shallow=False)
    )

    # Safety check: uncommitted Patch changes that this sync would clobber or delete
    # without Lab having the identical content already.
    dirty = git_dirty_files(PATCH)
    at_risk = sorted(
        d for d in dirty
        if Path(d).as_posix() in {r.as_posix() for r in to_remove}
        or Path(d).as_posix() in {r.as_posix() for r in to_update}
    )

    print(f"Lab:   {LAB}")
    print(f"Patch: {PATCH}")
    print(f"  {len(to_add)} file(s) to add (only in Lab)")
    print(f"  {len(to_update)} file(s) to update (differ)")
    print(f"  {len(to_remove)} file(s) to remove (only in Patch, not in Lab)")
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
            else:
                print("(dry run - would abort here without --force; nothing was changed)")
                print()

    if not args.apply:
        print("--- DRY RUN: no files were changed. Re-run with --apply to perform the sync. ---")
        if to_add:
            print("\nWould ADD:")
            for f in to_add[:50]:
                print(f"   + {f}")
            if len(to_add) > 50:
                print(f"   ... and {len(to_add) - 50} more")
        if to_update:
            print("\nWould UPDATE:")
            for f in to_update[:50]:
                print(f"   * {f}")
            if len(to_update) > 50:
                print(f"   ... and {len(to_update) - 50} more")
        if to_remove:
            print("\nWould REMOVE:")
            for f in to_remove[:50]:
                print(f"   - {f}")
            if len(to_remove) > 50:
                print(f"   ... and {len(to_remove) - 50} more")
        return

    if at_risk and not args.force:
        return  # already exited above via sys.exit, but keep this as a belt-and-suspenders guard

    # --- Apply ---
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

    # Clean up now-empty directories left behind by removals.
    for d in sorted(PATCH.rglob("*"), reverse=True):
        if d.is_dir() and d.name not in EXCLUDE_DIRS:
            try:
                d.rmdir()  # only succeeds if empty
            except OSError:
                pass

    print(f"Done. Added {added}, updated {updated}, removed {removed}.")
    print("Review with `git status` / `git diff` in Patch before committing.")


if __name__ == "__main__":
    main()
