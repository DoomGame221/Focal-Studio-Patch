# installer/

Sources for the Inno Setup installer. Everything here is small and text-like,
which is why it lives in the repository; the bulk assets deliberately do not.

| File | Purpose |
|---|---|
| `ClannadTHPatch.iss` | Inno Setup script — the installer definition |
| `Images/` | The three branding files the script references: `InstallerIcon.ico`, `CLANNAD-LOGO-2.bmp`, `WizardSmallImage.bmp` |
| `PatchConfig.ini` | Runtime config read by `dsound.dll` |
| `License.txt` | Licence text shown by the installer wizard |

## What is NOT in the repository, and why

The full installer also deploys `vn\*`, which includes roughly **766 MB of
translated `.g00` artwork**, built from roughly **2.4 GB of source images**.
Neither is tracked here:

- Git handles multi-gigabyte binaries badly, and every future revision of an
  image would be stored in full, forever.
- GitHub Actions runners do not have those files either, so committing them
  would not let CI build the full installer anyway.
- They are derived from the retail game's artwork, which is a different
  redistribution question from the script and tooling in this repository.

So there are two deliverables, built in two different places:

**Core patch — built by CI, published on the Releases page.**
Text, font, `dsound.dll` and config. This is what
`.github/workflows/build-release.yml` produces, and what most players need.

**Full patch with translated artwork — built locally.**
Take the core patch, drop the translated `.g00` files into `vn\data\g00`,
then compile `ClannadTHPatch.iss` with Inno Setup. Keep the artwork wherever
you already keep it; point the `.iss` at that folder rather than copying it
in here.

## Building the installer locally

1. Build the core patch (`clannad-thai-tool-rs.exe --github` from the repo root).
2. Assemble a `vn\` tree: `data\Seen.txt`, `data\Gameexe.ini`,
   `Font\DFRule71.ttf`, plus your `data\g00\` artwork.
3. Put `dsound.dll` (from `Dsound-dll/dsound_new.dll`), `PatchConfig.ini` and
   `thai_pua_mapping.json` beside it.
4. Compile `ClannadTHPatch.iss`.

The `.iss` expects `vn\`, `dsound.dll`, `thai_pua_mapping.json` and
`PatchConfig.ini` next to itself, and `Images\` for its branding — check the
`Source:` lines at the top of the script if you rearrange anything.
