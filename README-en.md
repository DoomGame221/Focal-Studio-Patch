# CLANNAD — Complete Thai Translation Patch (100%)

**English** · [ภาษาไทย](README.md)

Complete Thai translation patch for **CLANNAD (Steam HD Edition)**, including all translated script sources (`Seen-Thai/`), the PUA cluster mapping table (`thai_pua_mapping.json`), patched Thai font (`DFRule71.ttf`), compiled game archive (`Seen.txt`), and build toolchain.

Built upon the toolchain architecture by **Focal Studio** (Focalors Tsubasa), with all compilable story routes translated to completion.

---

## 🎉 Project Status (100% Complete)

| Metric | Status |
|---|---|
| Patch Status | **100% Complete across all routes** |
| Translated Scenes | **197 / 197 compilable scenes** (out of 204 total; 7 are engine-blocked system subroutines) |
| Translated Dialogue Slots | **106,183 / 106,228 slots (99.96% overall / 100% of compilable dialogue)** |
| Thai PUA Clusters | **1,231 clusters** mapped (`788` unique clusters used across all game scripts — Missing: `0`) |
| Compiled Archive (`Seen.txt`) | **235 active scenes** (197 Thai-translated scenes + 38 system subroutines, `11,089,300` bytes) |

### Route Completion Breakdown

| Route | Status |
|---|---|
| Common Route (April 14–29) | ✅ **100% Complete** (all compilable scenes) |
| Yukine Miyazawa | ✅ **100% Complete** |
| Fuko Ibuki | ✅ **100% Complete** |
| Tomoyo Sakagami | ✅ **100% Complete** |
| Nagisa Furukawa | ✅ **100% Complete** *(including the 8,634-slot finale `SEEN6800`)* |
| Kotomi Ichinose | ✅ **100% Complete** |
| Kyou / Ryou Fujibayashi | ✅ **100% Complete** |
| Illusionary World (`SEEN6900`) | ✅ **100% Complete** |
| After Story | ✅ **100% Complete** *(all chapters and endings)* |
| System / Compilable Menus | ✅ **100% Complete** |

> [!NOTE]
> Seven system files are skipped by the compiler and packed through untouched (`SEEN0001`, `SEEN9032`–`SEEN9034`, `SEEN9075`, `SEEN9820`, `SEEN9999` — 45 slots total) because recompiling them causes the RealLive VM to freeze.

---

## 🎮 For Players (Installation)

**Requires:** **CLANNAD Steam HD Edition** (App ID `324160`) with the base Focal Studio Thai patch (`dsound.dll` and the `vn/` directory) installed.

1. Copy the following files from the repository root (or from `Seen-Thai/`):
   - **`Seen.txt`** → `<CLANNAD>\vn\data\Seen.txt`
   - **`DFRule71.ttf`** → `<CLANNAD>\vn\Font\DFRule71.ttf`
   - **`thai_pua_mapping.json`** → `<CLANNAD>\thai_pua_mapping.json`
2. Launch CLANNAD via Steam as usual to play the entire story in Thai from start to finish.

*(Back up your existing files inside `vn/` beforehand if you want to revert later.)*

---

## ⚙️ How the Patch Works

Because the RealLive engine has no native Thai codepage or stacked vowel/tone mark shaping, the patch works around these engine limitations via four components:

1. **Cluster-to-PUA Mapping (`thai_pua_mapping.json`)** — Combines Thai consonants with stacked vowels and tone marks into single clusters mapped to Unicode Private Use Area codepoints (`0xE000`–`0xE4D8`). All **1,231 clusters** are mapped, covering 100% of the **788 unique clusters** actually used in the game (`Missing: 0`).
2. **Pre-composed Font (`DFRule71.ttf`)** — Pre-renders all **1,231 Thai PUA glyphs** from `Tahoma` merged onto the base game font (`migmix-1m-regular.ttf`) into `DFRule71.ttf` (14,369 glyphs total), eliminating the need for runtime Thai shaping.
3. **Compile-time Placeholder Byte-Patching (`clannad-thai-tool-rs.exe`)** — Replaces Thai strings with Shift-JIS kanji placeholders, compiles with `rlc`, verifies `#line` directives and placeholder uniqueness, and byte-patches the compiled binary back to Thai gaiji bytes.
4. **Runtime Mapping (`dsound.dll`)** — Intercepts text rendering at runtime, reads `thai_pua_mapping.json`, and maps codepoints to the pre-composed glyphs in `DFRule71.ttf`.

### Thai Line Wrapping

The dialogue box is **38 cells wide by 3 lines high** (`#WINDOW.000.MOJI_CNT`). Because Thai has no spaces between words, `clannad-thai-tool-rs.exe` pre-wraps lines using an ICU word dictionary with the following rules:
- Keep lines within 38 cells (reserving space where player name interpolations occur).
- Never break inside a Thai consonant/vowel/tone cluster, and keep trailing punctuation attached to the preceding word.
- Balance line breaks in large scripts (such as `SEEN6800`) so no single-cluster line creates short 2-byte placeholder collisions in the compiled bytecode.

---

## 🛠️ For Developers

### Repository Structure

```text
Seen-Thai/                  Complete deliverable archive: 197 .utf + 235 .org + Seen.txt + DFRule71.ttf
Seen.txt                    Fully compiled & byte-patched game archive (11,089,300 bytes)
DFRule71.ttf                Patched game font with all 1,231 Thai PUA glyphs
thai_pua_mapping.json       Thai cluster ↔ PUA mapping table (1,231 clusters)
clannad-thai-tool-rs.exe    Main toolchain for audit / stats / regen-org / compile / update-font
clannad_tool_config.json    Steam CLANNAD installation path configuration
UTF/decompiled_go/          Active source scripts (.utf dialogue, .org script disassembly)
UTF-Original/               Pristine English .utf scripts used as audit reference
UTF/backup/Seen.txt         Clean baseline Seen.txt container
rldev-tools/                rlc / kprl compiler binaries and reallive.kfn definitions
verify_scene.py             Helper script for checking dialogue slots and control tags
```

### Common Commands

```powershell
# 1. Verify PUA mapping integrity (round-trip check)
.\clannad-thai-tool-rs.exe test
.\clannad-thai-tool-rs.exe mapping-info

# 2. Scan all translated scenes for missing Thai clusters (should report Missing: 0)
.\clannad-thai-tool-rs.exe stats UTF\decompiled_go

# 3. Audit dialogue slots, speakers, and control tags against UTF-Original
.\clannad-thai-tool-rs.exe audit
.\clannad-thai-tool-rs.exe audit <SCENE> --fix

# 4. Regenerate .org with #line directives before compiling a newly edited scene
.\clannad-thai-tool-rs.exe regen-org --apply <SCENE>

# 5. Compile a single scene or all Thai scenes into Seen.txt
.\clannad-thai-tool-rs.exe compile <SCENE>
.\clannad-thai-tool-rs.exe compile-all

# 6. Rebuild DFRule71.ttf from base font + Thai font
.\clannad-thai-tool-rs.exe update-font
```

### Environment Variables

| Variable | Description |
|---|---|
| `CLANNAD_TH_WRAP_DEBUG=1` | Print wrapped lines with cell widths |
| `CLANNAD_TH_WRAP_CELLS` | Override target line width (default: `38`) |
| `CLANNAD_TH_NAME_CELLS` | Reserved width for interpolated player names (default: `5`) |
| `CLANNAD_TH_ALLOW_MARKER_DRIFT=1` | Bypass marker drift check temporarily for debugging |

---

## ⚠️ Known Limitations

- **Graphic Menu Buttons (`.g00`)** — Text baked into menu button image assets remains in English (outside `Seen.txt`).
- **7 Engine-Blocked System Files** — `SEEN0001`, `SEEN9032`–`SEEN9034`, `SEEN9075`, `SEEN9820`, and `SEEN9999` are left untouched to preserve engine stability.

---

## 📜 License & Credits

- **CLANNAD** is copyrighted by **Visual Arts / Key**. This is an unofficial fan translation patch requiring a legitimate copy of CLANNAD (Steam HD Edition); no original game files are distributed.
- Toolchain architecture and patch framework originally created by **Focal Studio** (Focalors Tsubasa) alongside `rldev-tools`.
