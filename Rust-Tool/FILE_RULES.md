# File-Handling Rules (clannad-thai-tool-rs)

These are hard rules, enforced in code (`src/game_rules.rs`), not just
conventions. Run `clannad-thai-tool-rs rules` (or menu option 8 in the
double-click interactive mode) to print this from the tool itself.

## 1. The game's own `Seen.txt` is a read-only template

The file at `<game folder>\Seen.txt` (wherever CLANNAD is actually
installed) is never opened for writing by this tool, ever - not even if you
pass `--seen` pointing straight at it. The very first time the tool needs a
working `Seen.txt` it copies that master file **once** into a local working
copy, and every compile from then on reads/writes only the working copy. If
you accidentally point `--seen` at the master, the tool detects this,
prints a warning, and silently substitutes the working copy instead.

## 2. No backups next to the game's `Seen.txt`

Because rule 1 means the tool's Seen.txt writes never happen inside the
game folder root, the pristine-baseline and pre-run backup files that used
to appear as `Seen.txt.pristine-original.bak` / `Seen.txt.pre-run-*.bak`
next to the game's Seen.txt no longer do. Those backups still exist - they
just live next to the *working copy* instead (in the tool's own folder, or
in `vn\data` - see rule 5).

## 3. Base fonts are read-only, too

`DFRule71.ttf` and `migmix-1m-regular.ttf` may be *read* from the game
folder (as the base font to build the Thai-patched font from), but the
tool will refuse to *write* a file under either of those two exact names
directly into the game folder root. This is a hard guard
(`game_rules::guard_protected_write`), not just a default you can bypass by
accident.

## 4. `thai_pua_mapping.json` is the one deliberate exception

Unlike the files above, the PUA mapping file **is** meant to live in the
game folder root, because the `dsound.dll` proxy reads it there at runtime
to reverse-map PUA glyphs back to real Thai for the OS caption bar. Every
time `stats --fix` adds new entries to the mapping, the tool copies the
updated file into `<game folder>\thai_pua_mapping.json` automatically.

## 5. Generated files follow the `vn` folder, if it exists

- If `<game folder>\vn` already exists (the overlay/mod folder used by the
  patch loader), generated files go straight there:
  - working `Seen.txt` -> `<game folder>\vn\data\Seen.txt`
  - patched font -> `<game folder>\vn\data\dat\...`
- If `vn` does **not** exist yet, generated files stay next to the tool's
  own executable instead (nothing is written into the game install before
  the overlay folder has actually been set up). This also means a fresh
  `update-font` run will not leave a redundant loose `DFRule71-Patch.ttf`
  sitting in the game folder once `vn` exists - it goes straight to its
  final location instead.

## Where the game folder itself comes from

The tool looks for the game folder in this order:

1. `--game-dir <path>` passed explicitly on the command line.
2. The path saved from a previous run, in `clannad_tool_config.json` (sits
   next to wherever you're running the tool from).
3. The two standard Steam install paths
   (`...\Steam\steamapps\common\CLANNAD`, 32- and 64-bit Program Files).
4. If none of those work and you're at an interactive prompt (either a
   terminal or the double-click menu), the tool asks you once and
   remembers the answer.

If no game folder is ever found and there's already a `Seen.txt` sitting
next to the tool itself, that local file is used directly as the working
copy (useful for local dev/test setups with no real game install).
