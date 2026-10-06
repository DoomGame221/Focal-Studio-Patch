# CLANNAD — Thai Translation Patch

[ภาษาไทย](README.md) · **English**

A Thai translation patch for **CLANNAD (Steam HD Edition)**, together with the full toolchain that builds it.

By **Focal Studio** (Focalors Tsubasa)

---

## Current status

| | |
|---|---|
| Latest version | **V10.1** |
| Scenes translated | **90 of 204** |
| Dialogue translated | **25,556 of 106,228 slots (24.1%)** |

**April 14–29 is complete and unbroken, and the common route is finished** — every scene in it that can be recompiled is translated — a new player gets Thai from the moment the game starts through most of the first in-game week. April 15 is finished in all three of its branches (Ryou / Tomoyo / Kotomi), so it reads in Thai whichever girl you meet.

**Yukine's route is complete, the first full heroine route** — all 10 scenes, from the day Tomoya first wanders into the reference room to the route's ending, 4,752 lines. It plays in Thai start to finish.

**The Illusionary World arc is complete** — the boy and the girl in the world that already ended, the thread that surfaces between chapters all the way through the game. All 1,031 lines of `SEEN6900`, from the prologue you see at first launch to the scene it turns out to have been.

Past that point the story reverts to English. To see what is left:

```
./clannad-thai-tool-rs.exe queue
```

### Coverage by route

| Route | Scenes translated |
|---|---|
| Common (April 14–29) | **18 / 19 — done** |
| Fuko | 18 / 34 |
| Tomoyo | 14 / 26 |
| Nagisa | 12 / 39 |
| Kotomi | 8 / 31 |
| Kyou / Ryou | 7 / 29 |
| Yukine | **10 / 10 — complete** |
| After Story | 0 / 7 |
| System / menus | 3 / 9 |

The common route is finished (only `SEEN0001`, which cannot be recompiled, is
left) and so is Yukine's. Tomoyo's route is the one in progress. Past April 29
the other routes still turn to English along the way.


---

## For players

**Requires:** CLANNAD, Steam HD Edition — App ID 324160

1. Download `ClannadTHPatch_V10.1_Setup.exe` from the [Releases](../../releases) page
2. Run it and click through. The installer finds your game folder from Steam by itself
3. Launch the game normally through Steam

The patch **never overwrites an original game file**. Everything it installs is a new file, so uninstalling puts the game back into English exactly as it was.

More detail in [`docs/INSTALL_THAI.txt`](docs/INSTALL_THAI.txt) (Thai).

---

## How the patch works

RealLive, the game's engine, has no notion of Thai: no Thai codepage, and none of the shaping Thai needs. The patch works around that rather than through it:

1. **Thai clusters are mapped to PUA codepoints.** A consonant with its stacked vowels and tone marks is treated as one cluster and assigned a Private Use Area codepoint. There are **1,187** of them today.
2. **The font is rebuilt.** Each cluster's glyph is composed ahead of time into `DFRule71.ttf`, so nothing has to be shaped at runtime.
3. **Text is transformed at compile time.** Thai text is swapped for placeholders, `rlc` compiles the scene, and the placeholders are byte-patched back into gaiji afterwards.
4. **`dsound.dll` maps it back at runtime.** A small shim reads `thai_pua_mapping.json` and remaps the codepoints to what the font provides.

### Thai line breaking

The text box is **38 cells wide by 3 lines** (`#WINDOW.000.MOJI_CNT`). The engine will break anywhere once a line is full, which for Thai — written without spaces between words — means breaking mid-word. The tool therefore breaks the lines first, using a **26,394-word ICU dictionary**, under three rules:

- A line must never reach all 38 cells. The engine wraps by itself at that point, and our own break landing on top of it shows up in-game as an extra blank line.
- A break may never land inside a cluster. Greedy longest matching strands vowels otherwise — `เก็บแกมาได้` segments as `เก็บ|แกม|า|ได้` because `แกม` is a real word, leaving a bare vowel to open the next line.
- Punctuation always glues to the word before it, or a run like `...?` gets split across two lines.

---

## For developers

### Requirements

- [Rust](https://rustup.rs/) (stable) for `Rust-Tool`
- Python 3.9+ only if you want to run `sync_to_patch.py` (the build itself needs no Python)
- [Inno Setup 6](https://jrsoftware.org/isdl.php) if you want to build the installer

### Building the patch

```bash
cd Rust-Tool
cargo build --release
cp target/release/clannad-thai-tool-rs.exe ../
cd ..
./clannad-thai-tool-rs.exe --github
```

This writes `Seen.txt` and `DFRule71.ttf` to the repository root. It always starts from `UTF/backup/Seen.txt`, the pristine container, so the build is reproducible.

### Commands you will use

| Command | What it does |
|---|---|
| `clannad-thai-tool-rs.exe --github` | Full build, the same path CI takes |
| `clannad-thai-tool-rs.exe compile SEEN####` | Compile one scene |
| `clannad-thai-tool-rs.exe compile-all` | Compile every scene containing Thai |
| `clannad-thai-tool-rs.exe audit` | Check that dialogue slots still line up with the original script |
| `clannad-thai-tool-rs.exe stats UTF/decompiled_go` | Find Thai clusters missing from the mapping (`--fix` adds them) |
| `clannad-thai-tool-rs.exe queue` | Rank the remaining scenes, smallest first |
| `clannad-thai-tool-rs.exe regen-org --apply SEEN####` | Rebuild a scene's `.org` so it carries `#line` — required before compiling any new scene |
| `python sync_to_patch.py` | Sync from the working tree into this repo (dry run by default) — the only Python script left, and developer-only |

### Environment variables

| Variable | Effect |
|---|---|
| `CLANNAD_TH_WRAP_DEBUG=1` | Print every wrapped display line with its width in cells |
| `CLANNAD_TH_WRAP_CELLS` | Override the target line width (default 38) |
| `CLANNAD_TH_NAME_CELLS` | Cells reserved for a spliced-in player name (default 5) |

### Layout

```
UTF/decompiled_go/     The real compile source - .utf holds dialogue, .org the script
UTF-Original/          Untouched English resources, the reference `audit` compares against
UTF/backup/Seen.txt    The baseline container every build starts from - do not delete
Rust-Tool/             The main Rust tool, the PUA mapping and the word list
rldev-source-code/     Source of the rlc/kprl compilers (Go)
rldev-tools/bin/       The compiler binaries actually used
Dsound-dll/            Source of the runtime codepoint shim
installer/             Inno Setup script - see installer/README.md
docs/                  Documentation and bug-hunt notes
```

### Translating a scene

1. Run `./clannad-thai-tool-rs.exe queue` and take the smallest scene
2. Edit `UTF/decompiled_go/SEEN####.utf` **only**, against `UTF-Original/SEEN####.utf`
3. Leave the `\{...}` speaker tags alone — the engine resolves them into nameplate text through `#NAMAE` in `Gameexe.ini`
4. Trailing spaces are load-bearing: that is where the game splices the player's name in
5. Verify with `audit` (must stay 0/0), `stats` (no missing clusters) and `CLANNAD_TH_WRAP_DEBUG=1`

⚠️ **A scene translated for the first time will be compiled for the first time.** If its `.org` has no `#line` directives, `rlc` auto-numbers the line markers, the VM's line counter desyncs, and the scene either freezes or prints a lone `i`. The tool **refuses to compile** in that case; regenerate the `.org` first:

```
./clannad-thai-tool-rs.exe regen-org --apply SEEN####
```

⚠️ Seven scenes are never rebuilt by the compiler (`SEEN0001`, `SEEN9032`–`SEEN9034`, `SEEN9075`, `SEEN9820`, `SEEN9999`) because recompiling them freezes the game. Translating them has no effect; the `queue` command reports them as BLOCKED.

---

---

## Known limitations

- **No heroine's route is finished**, so past April 24 you will meet English
  scenes along the way.
- **Menu buttons are still English artwork** — the labels are graphics, not
  text, so they have to be redrawn.
- **`SEEN6900` is missing one line of dialogue** — one line of the Dango song
  renders blank. This is a pre-existing `rlc` compiler bug, not a translation
  error: compiling the untouched English source loses the same line. No other
  scene is affected.
- **Seven scenes cannot be recompiled** — run `queue` and see the BLOCKED list.

---

## Licence

Project code is under [LICENSE](LICENSE).

The Thai font is built from **Sainaka Bold** under the SIL Open Font License 1.1 — see [`Rust-Tool/FONT-LICENSE-Sainaka.txt`](Rust-Tool/FONT-LICENSE-Sainaka.txt).

CLANNAD is copyright Visual Arts / Key. This is a fan translation, unaffiliated with the rights holders, and distributes no part of the game. You need your own Steam copy for the patch to do anything.

---

## Other documents

- [`docs/TRANSLATION-GUIDE-TH.md`](docs/TRANSLATION-GUIDE-TH.md) — how to put Thai into a SEEN file and how to drive the toolchain, start to finish (Thai) — read this before translating
- [`docs/INSTALL_THAI.txt`](docs/INSTALL_THAI.txt) — installation guide for players (Thai)
- [`installer/README.md`](installer/README.md) — how to build the installer
- [`docs/2026-09-engineering-log.md`](docs/2026-09-engineering-log.md) — the September engine bug hunt, kept for reference
