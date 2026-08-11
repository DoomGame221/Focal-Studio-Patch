# CLANNAD Thai Tool (Rust)

This Rust CLI is self-contained for Thai text encoding and scene compilation: it never imports or starts `clannad_thai_tool_V2.py`.

It still uses the RealLive programs that actually compile and pack game scripts: `rlc2026.exe` (or `rlc.exe`), `kprl16.exe`, and `reallive.kfn`.  Put them under `rldev-tools/` beside the executable, or supply their paths with command-line options.

## Build

```powershell
cargo build --release --offline
```

Place `thai_pua_mapping.json` beside the executable, with `UTF\decompiled_go` beneath the same root folder.

## Commands

```powershell
# Validate mapping before touching game files
.\clannad-thai-tool-rs.exe --root . test

# Compile one scene and pack it into the explicitly selected Seen.txt
.\clannad-thai-tool-rs.exe --root . compile SEEN1001_TEST --seen "C:\Path\To\Seen.txt"

# Process every Thai scene
.\clannad-thai-tool-rs.exe --root . compile-all --seen "C:\Path\To\Seen.txt"

# Text/debug utilities
.\clannad-thai-tool-rs.exe --root . encode input.txt output.txt
.\clannad-thai-tool-rs.exe --root . decode output.txt
.\clannad-thai-tool-rs.exe --root . stats input.txt
```

The compiler captures external-tool output as raw bytes and displays it with a lossless fallback; it never asks Windows to decode it as CP1252.  It also compares source and destination paths before copying compiled output, so a compiler that has already created `SCENE.TXT` cannot trigger a same-file copy failure.

`--compiler`, `--kprl`, `--kfn`, `--decompiled-dir`, and `--mapping` override the defaults when the patch assets live elsewhere.
