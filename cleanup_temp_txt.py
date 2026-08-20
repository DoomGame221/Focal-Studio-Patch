from pathlib import Path

root = Path(__file__).resolve().parent
folder = root / "UTF" / "decompiled_go"

if not folder.exists():
    print(f"Folder not found: {folder}")
    raise SystemExit(1)

removed = []
for path in folder.glob("*_temp.TXT"):
    path.unlink()
    removed.append(str(path))
    
for path in folder.glob("*.TXT.rl"):
    path.unlink()
    removed.append(str(path))

if removed:
    print("Deleted:")
    for p in removed:
        print(f"  {p}")
else:
    print(f"No *_temp.TXT files found in {folder}")