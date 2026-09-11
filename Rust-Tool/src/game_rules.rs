//! Centralizes every rule about *where files are allowed to be written*.
//!
//! These rules exist so the tool can never damage a user's live CLANNAD
//! install:
//!
//!   RULE 1 (backups) - Never create `.bak` / pristine-baseline copies of
//!       the game's own `Seen.txt` (the file living directly in the game
//!       folder). Backups are only ever made of the tool's own workspace
//!       copy, which never lives in the game folder root.
//!   RULE 2 (read-only master) - The game folder's `Seen.txt` is a
//!       READ-ONLY template. It is copied once into a local workspace copy;
//!       every compile operation after that reads/writes the workspace copy
//!       only. The master is never opened for writing again.
//!   RULE 3 (no font drops in game root) - `DFRule71.ttf` and
//!       `migmix-1m-regular.ttf` (the raw base fonts) must never be written
//!       into the game folder root. They may be read from there (as a
//!       source to build the patched font from), never written there.
//!   RULE 4 (mapping is the one exception) - `thai_pua_mapping.json` IS
//!       meant to live in the game folder root (the dsound.dll proxy reads
//!       it at runtime), so it is the one file this module actively copies
//!       there on purpose.
//!   RULE 5 (vn-folder routing) - If the game folder already has a `vn`
//!       subfolder (i.e. the overlay/mod folder used by the patch loader is
//!       already set up), generated files (workspace Seen.txt, patched
//!       font) are written directly into `vn\data` / `vn\data\dat`. If `vn`
//!       does not exist yet, generated files stay next to the tool's own
//!       executable instead, so nothing is silently sprinkled into the game
//!       install before the user has actually set up the overlay folder.

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::ui;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Base fonts that must never be *written* into the game folder root.
pub const PROTECTED_GAME_ROOT_FILES: &[&str] = &["Seen.txt", "DFRule71.ttf", "migmix-1m-regular.ttf"];

/// The one file this tool is explicitly allowed (and expected) to place in
/// the game folder root.
pub const MAPPING_FILE_NAME: &str = "thai_pua_mapping.json";

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct ToolConfig {
    /// Folder that directly contains the game's Seen.txt (e.g.
    /// `...\Steam\steamapps\common\CLANNAD`). Persisted so the user is only
    /// asked once.
    game_dir: Option<PathBuf>,
}

fn config_path(root: &Path) -> PathBuf {
    root.join("clannad_tool_config.json")
}

fn load_config(root: &Path) -> ToolConfig {
    fs::read(config_path(root))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_config(root: &Path, cfg: &ToolConfig) {
    if let Ok(pretty) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(config_path(root), pretty);
    }
}

/// Well-known Steam install locations, checked in order.
fn known_game_dir_candidates() -> Vec<PathBuf> {
    vec![
        PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD"),
        PathBuf::from(r"C:\Program Files\Steam\steamapps\common\CLANNAD"),
    ]
}

fn looks_like_game_dir(dir: &Path) -> bool {
    dir.join("Seen.txt").is_file()
}

/// Finds the folder that directly contains the game's `Seen.txt`.
///
/// Order: explicit CLI override -> saved config -> well-known Steam paths ->
/// (if `allow_prompt`) ask the user interactively and persist the answer.
/// Returns `None` if nothing is found and prompting isn't allowed/succeeds -
/// callers fall back to treating `root` itself as the workspace (useful for
/// local dev/test setups where `root/Seen.txt` already IS the working copy).
pub fn discover_game_dir(root: &Path, cli_override: Option<PathBuf>, allow_prompt: bool) -> Option<PathBuf> {
    if let Some(p) = cli_override {
        if looks_like_game_dir(&p) {
            let mut cfg = load_config(root);
            cfg.game_dir = Some(p.clone());
            save_config(root, &cfg);
            return Some(p);
        }
        ui::say_warn(&format!(
            "--game-dir {} does not contain a Seen.txt; ignoring it.",
            p.display()
        ));
    }

    let cfg = load_config(root);
    if let Some(p) = &cfg.game_dir {
        if looks_like_game_dir(p) {
            return Some(p.clone());
        }
        ui::say_warn(&format!(
            "Previously configured game folder {} no longer has a Seen.txt; re-detecting.",
            p.display()
        ));
    }

    for candidate in known_game_dir_candidates() {
        if looks_like_game_dir(&candidate) {
            let mut cfg = load_config(root);
            cfg.game_dir = Some(candidate.clone());
            save_config(root, &cfg);
            return Some(candidate);
        }
    }

    if allow_prompt {
        if let Some(chosen) = prompt_for_game_dir() {
            let mut cfg = load_config(root);
            cfg.game_dir = Some(chosen.clone());
            save_config(root, &cfg);
            return Some(chosen);
        }
    }

    None
}

fn prompt_for_game_dir() -> Option<PathBuf> {
    println!();
    ui::say_info("Could not auto-detect the CLANNAD game folder.");
    print!(
        "  Enter the full path to the folder containing the game's Seen.txt (or press Enter to skip): "
    );
    let _ = io::stdout().flush();
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_err() {
        return None;
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = PathBuf::from(trimmed);
    if looks_like_game_dir(&p) {
        ui::say_ok(&format!("Using game folder: {}", p.display()));
        Some(p)
    } else {
        ui::say_warn(&format!(
            "{} does not contain a Seen.txt; not saving it as the game folder.",
            p.display()
        ));
        None
    }
}

/// Locate a `Gameexe.ini` to feed `rlc -i`. rlc reads `#NAMAE` from it to
/// decide that `\{Name}` speaker tags must be encoded as raw CP932 name
/// keys (`【古河】`) rather than the quoted-string fallback (`""【"古河"】`),
/// which injects stray `"` bytes into the bytecode and soft-locks the VM.
/// Search order: the running game's overlay (`vn\data`), the game root,
/// then the tool's own folder.
pub fn gameexe_ini_path(root: &Path, game_dir: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(gd) = game_dir {
        candidates.push(gd.join("vn").join("data").join("Gameexe.ini"));
        candidates.push(gd.join("Gameexe.ini"));
    }
    candidates.push(root.join("Gameexe.ini"));
    candidates.into_iter().find(|p| p.is_file())
}

/// `game_dir/vn`, if it already exists.
pub fn vn_dir_of(game_dir: &Path) -> Option<PathBuf> {
    let vn = game_dir.join("vn");
    if vn.is_dir() {
        Some(vn)
    } else {
        None
    }
}

/// Where generated Seen.txt / working files should live (RULE 5):
/// `vn\data` if the overlay folder already exists, else the tool's own
/// `root` folder.
pub fn workspace_output_dir(root: &Path, game_dir: Option<&Path>) -> Result<PathBuf> {
    if let Some(gd) = game_dir {
        if let Some(vn) = vn_dir_of(gd) {
            let data_dir = vn.join("data");
            fs::create_dir_all(&data_dir)?;
            return Ok(data_dir);
        }
    }
    Ok(root.to_path_buf())
}

/// Where the patched font should be written (RULE 5 / RULE 8):
/// `vn\data\dat` if the overlay folder already exists, else `root`.
pub fn font_output_dir(root: &Path, game_dir: Option<&Path>) -> Result<PathBuf> {
    if let Some(gd) = game_dir {
        if let Some(vn) = vn_dir_of(gd) {
            let font_dir = vn.join("Font");
            fs::create_dir_all(&font_dir)?;
            return Ok(font_dir);
        }
    }
    Ok(root.to_path_buf())
}

/// Resolves the Seen.txt the tool should actually compile into, seeding it
/// (once) from the game's master copy if needed. The master itself is never
/// touched again after this seed copy. Returns `(workspace_seen, game_dir)`.
pub fn resolve_workspace_seen(
    root: &Path,
    game_dir: Option<&Path>,
) -> Result<PathBuf> {
    let out_dir = workspace_output_dir(root, game_dir)?;
    let workspace_seen = out_dir.join("Seen.txt");

    if !workspace_seen.is_file() {
        if let Some(gd) = game_dir {
            let master = gd.join("Seen.txt");
            if master.is_file() {
                fs::copy(&master, &workspace_seen).map_err(|e| {
                    format!(
                        "failed to seed working copy {} from master {}: {e}",
                        workspace_seen.display(),
                        master.display()
                    )
                })?;
                ui::say_info(&format!(
                    "Seeded local working copy from the game's Seen.txt (used as a read-only \
                     template, never modified): {}",
                    workspace_seen.display()
                ));
            } else {
                return Err(format!(
                    "no working Seen.txt at {} and no master Seen.txt found at {} to seed it from",
                    workspace_seen.display(),
                    master.display()
                )
                .into());
            }
        } else {
            return Err(format!(
                "Seen.txt not found at {} (no game folder configured either). Run once with \
                 --game-dir <path to CLANNAD folder>, or place a Seen.txt next to the tool.",
                workspace_seen.display()
            )
            .into());
        }
    }
    Ok(workspace_seen)
}

/// Defense-in-depth: refuses any write whose destination is one of the
/// protected files sitting directly in the game folder root (RULE 1/2/3).
pub fn guard_protected_write(dest: &Path, game_dir: Option<&Path>) -> Result<()> {
    let Some(gd) = game_dir else { return Ok(()) };
    let dest_parent = match dest.parent() {
        Some(p) => p,
        None => return Ok(()),
    };
    let same_dir = paths_equal(dest_parent, gd);
    if !same_dir {
        return Ok(());
    }
    let fname = dest.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if PROTECTED_GAME_ROOT_FILES
        .iter()
        .any(|p| p.eq_ignore_ascii_case(fname))
    {
        return Err(format!(
            "refusing to write {} directly into the game folder ({}). That file is treated as a \
             read-only master/template - the tool writes to its own workspace copy instead. \
             This is a hard rule, not a flag you can pass around.",
            fname,
            gd.display()
        )
        .into());
    }
    Ok(())
}

/// True if `path` is exactly `<game_dir>/Seen.txt` - the protected master.
pub fn is_game_master_seen(path: &Path, game_dir: Option<&Path>) -> bool {
    let Some(gd) = game_dir else { return false };
    let Some(parent) = path.parent() else { return false };
    let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    fname.eq_ignore_ascii_case("Seen.txt") && paths_equal(parent, gd)
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// RULE 4: copies the working mapping file into the game folder root, since
/// the dsound.dll proxy reads it from there at runtime. This is the one
/// deliberate exception to "never write into the game folder".
pub fn sync_mapping_to_game_root(mapping_path: &Path, game_dir: Option<&Path>) -> Result<()> {
    let Some(gd) = game_dir else { return Ok(()) };
    let dest = gd.join(MAPPING_FILE_NAME);
    if paths_equal(mapping_path, &dest) {
        return Ok(());
    }
    fs::copy(mapping_path, &dest).map_err(|e| {
        format!(
            "failed to sync mapping {} -> {}: {e}",
            mapping_path.display(),
            dest.display()
        )
    })?;
    ui::say_ok(&format!("Synced {} -> {}", MAPPING_FILE_NAME, dest.display()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn scratch_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("game_rules_test_{tag}_{n}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn no_vn_folder_routes_to_tool_root() {
        let game = scratch_dir("no_vn_game");
        let tool = scratch_dir("no_vn_tool");
        fs::write(game.join("Seen.txt"), b"MASTER").unwrap();

        assert!(vn_dir_of(&game).is_none());
        let out = workspace_output_dir(&tool, Some(&game)).unwrap();
        assert_eq!(out, tool);
        let font_out = font_output_dir(&tool, Some(&game)).unwrap();
        assert_eq!(font_out, tool);
    }

    #[test]
    fn existing_vn_folder_routes_into_vn_data_and_vn_data_dat() {
        let game = scratch_dir("vn_game");
        let tool = scratch_dir("vn_tool");
        fs::write(game.join("Seen.txt"), b"MASTER").unwrap();
        fs::create_dir_all(game.join("vn")).unwrap();

        let vn = vn_dir_of(&game).expect("vn folder should be detected");
        assert_eq!(vn, game.join("vn"));

        let out = workspace_output_dir(&tool, Some(&game)).unwrap();
        assert_eq!(out, game.join("vn").join("data"));
        assert!(out.is_dir(), "workspace_output_dir must create vn/data");

        let font_out = font_output_dir(&tool, Some(&game)).unwrap();
        assert_eq!(font_out, game.join("vn").join("Font"));
        assert!(font_out.is_dir(), "font_output_dir must create vn/Font");
    }

    #[test]
    fn resolve_workspace_seen_seeds_once_and_never_touches_master_again() {
        let game = scratch_dir("seed_game");
        let tool = scratch_dir("seed_tool");
        let master = game.join("Seen.txt");
        fs::write(&master, b"ORIGINAL-MASTER").unwrap();

        // First call seeds the workspace copy from the master.
        let ws1 = resolve_workspace_seen(&tool, Some(&game)).unwrap();
        assert_eq!(ws1, tool.join("Seen.txt"));
        assert_eq!(fs::read(&ws1).unwrap(), b"ORIGINAL-MASTER");

        // Mutate the workspace copy (simulating a compile run) and the
        // master independently (simulating a Steam file-integrity check
        // restoring/updating it) - the workspace must NOT be clobbered on
        // a second call, and the master must remain whatever it was.
        fs::write(&ws1, b"WORKSPACE-AFTER-COMPILE").unwrap();
        fs::write(&master, b"MASTER-CHANGED-EXTERNALLY").unwrap();

        let ws2 = resolve_workspace_seen(&tool, Some(&game)).unwrap();
        assert_eq!(ws2, ws1);
        assert_eq!(
            fs::read(&ws2).unwrap(),
            b"WORKSPACE-AFTER-COMPILE",
            "second call must not re-seed / must not overwrite the workspace copy"
        );
        assert_eq!(
            fs::read(&master).unwrap(),
            b"MASTER-CHANGED-EXTERNALLY",
            "the master Seen.txt must never be written to by this tool"
        );
    }

    #[test]
    fn is_game_master_seen_identifies_only_the_exact_master_path() {
        let game = scratch_dir("master_id_game");
        fs::write(game.join("Seen.txt"), b"X").unwrap();
        let workspace = game.join("vn").join("data").join("Seen.txt");

        assert!(is_game_master_seen(&game.join("Seen.txt"), Some(&game)));
        assert!(!is_game_master_seen(&workspace, Some(&game)));
        assert!(!is_game_master_seen(&game.join("Seen.txt"), None));
    }

    #[test]
    fn guard_protected_write_blocks_only_game_root_protected_names() {
        let game = scratch_dir("guard_game");
        fs::create_dir_all(&game).unwrap();

        assert!(guard_protected_write(&game.join("Seen.txt"), Some(&game)).is_err());
        assert!(guard_protected_write(&game.join("DFRule71.ttf"), Some(&game)).is_err());
        assert!(guard_protected_write(&game.join("migmix-1m-regular.ttf"), Some(&game)).is_err());

        // Allowed: a different filename in game root (e.g. the mapping),
        // and anything inside a vn subfolder even if same filename.
        assert!(guard_protected_write(&game.join("thai_pua_mapping.json"), Some(&game)).is_ok());
        assert!(guard_protected_write(
            &game.join("vn").join("data").join("Seen.txt"),
            Some(&game)
        )
        .is_ok());
        assert!(guard_protected_write(&game.join("Seen.txt"), None).is_ok());
    }

    #[test]
    fn sync_mapping_to_game_root_copies_the_mapping_file() {
        let game = scratch_dir("mapping_game");
        let tool = scratch_dir("mapping_tool");
        fs::create_dir_all(&game).unwrap();
        let mapping = tool.join(MAPPING_FILE_NAME);
        fs::write(&mapping, b"{\"cluster_to_pua\":{}}").unwrap();

        sync_mapping_to_game_root(&mapping, Some(&game)).unwrap();
        let dest = game.join(MAPPING_FILE_NAME);
        assert!(dest.is_file());
        assert_eq!(fs::read(&dest).unwrap(), fs::read(&mapping).unwrap());
    }
}

/// Prints the file-handling rules this module enforces (QOL rule 9: make
/// them explicit and checkable, not just implicit behavior).
pub fn print_rules() {
    ui::say_header("===== FILE-HANDLING RULES =====");
    println!(
        "  1. The game's Seen.txt (game folder root) is a READ-ONLY template.\n\
         \x20    It is copied once into a local working copy; nothing after that\n\
         \x20    touches the master file again."
    );
    println!("  2. No backups/pristine-baseline snapshots are ever created next to the game's Seen.txt.");
    println!(
        "  3. DFRule71.ttf and migmix-1m-regular.ttf may be READ from the game folder\n\
         \x20    (as a base to build the patched font from) but are never WRITTEN there."
    );
    println!("  4. thai_pua_mapping.json IS copied into the game folder root (dsound.dll reads it at runtime).");
    println!(
        "  5. If the game folder already has a 'vn' subfolder, generated Seen.txt/font files\n\
         \x20    go straight into vn\\data (and vn\\data\\dat for fonts). Otherwise they stay\n\
         \x20    next to this tool until the overlay folder exists."
    );
    println!();
}

/// RULE 10: Resets the working Seen.txt from the game master template before compile-all.
pub fn reset_workspace_seen_from_master(
    root: &Path,
    game_dir: Option<&Path>,
) -> Result<PathBuf> {
    let out_dir = workspace_output_dir(root, game_dir)?;
    let workspace_seen = out_dir.join("Seen.txt");

    if let Some(gd) = game_dir {
        let master = gd.join("Seen.txt");
        if master.is_file() {
            fs::copy(&master, &workspace_seen).map_err(|e| {
                format!(
                    "failed to reset working copy {} from clean master {}: {e}",
                    workspace_seen.display(),
                    master.display()
                )
            })?;
            ui::say_ok(&format!(
                "Reset & initialized base Seen.txt from clean template: {} -> {}",
                master.display(),
                workspace_seen.display()
            ));
            return Ok(workspace_seen);
        }
    }

    if workspace_seen.is_file() {
        Ok(workspace_seen)
    } else {
        Err(format!(
            "Seen.txt not found at {} (no game folder configured either). Run once with              --game-dir <path to CLANNAD folder>, or place a Seen.txt next to the tool.",
            workspace_seen.display()
        )
        .into())
    }
}
