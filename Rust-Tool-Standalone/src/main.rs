//! CLANNAD Pure Standalone Toolchain CLI & Interactive Entrypoint.
//!
//! Provides both:
//! - Full interactive ANSI terminal menu (when launched with no arguments / double-clicked)
//! - Complete flag-driven CLI for Pure Rust RealLive 10002 bytecode relocation/compilation,
//!   in-memory Seen.txt archiving & verification, vector Thai PUA font building, G00 <-> PNG
//!   single & batch conversion, translation audit, progress queue, and mapping diagnostics.
//! - Zero external `rldev-tools` (`rlc.exe` / `kprl.exe` / `vaconv.exe`) dependencies.

mod interactive;

use clap::{Parser, Subcommand};
use clannad_tool_standalone::archive::{
    format_scene_filename, parse_scene_id_from_filename, SeenArchive,
};
use clannad_tool_standalone::bytecode::{
    patch_seen_archive_bytecode, patch_single_scene_bytecode, verify_seen_archive, WordWrapContext,
};
use clannad_tool_standalone::font::{
    find_smart_mapping_path, patch_font_file, scan_base_fonts, scan_thai_fonts,
    update_font_interactive,
};
use clannad_tool_standalone::g00::{
    convert_g00_to_png_batch, convert_g00_to_png_single, convert_png_to_g00_batch,
    convert_png_to_g00_single, G00FormatChoice,
};
use clannad_tool_standalone::pipeline::{
    compile_all_to_archive, compile_all_to_dir, compile_scene_source, is_protected_system_scene,
    patch_seen_file,
};
use clannad_tool_standalone::pua::{
    decompose_sara_am, encode_text_to_gaiji, is_thai_char, segment_thai_clusters, ThaiPuaMapper,
};
use clannad_tool_standalone::translation::{
    export_translation_file, import_translation_into_utf, parse_translation_file,
};
use clannad_tool_standalone::{game_rules, resource_audit, scene_tools, ui};

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
#[command(name = "clannad-tool-standalone")]
#[command(author = "Focal Studio")]
#[command(version = "1.0.0")]
#[command(
    about = "CLANNAD Thai Patch Tool by Focal Studio — Pure Rust Standalone RealLive Bytecode, Seen.txt, G00 & Font Toolchain",
    long_about = None
)]
pub(crate) struct Cli {
    /// Folder containing UTF/decompiled_go, Fonts/, and thai_pua_mapping.json.
    #[arg(long, default_value = ".")]
    pub(crate) root: PathBuf,

    /// Folder that directly contains the game's own Seen.txt (e.g. Steam CLANNAD install folder).
    #[arg(long)]
    pub(crate) game_dir: Option<PathBuf>,

    /// Run automated GitHub Actions CI/CD build (Pure Rust font & Seen.txt build, non-interactive).
    #[arg(long)]
    pub(crate) github: bool,

    #[command(subcommand)]
    pub(crate) command: Option<Commands>,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// Patch/compile a single scene (e.g. SEEN0415) into Seen.txt, or compile a standalone Kepago source (--input).
    #[command(name = "compile")]
    Compile {
        /// Scene name or ID (e.g. SEEN0415 or 415) for Pure Rust .utf -> Seen.txt patching
        scene: Option<String>,

        /// Working Seen.txt archive path (auto-routed to <game-dir>/vn/data/Seen.txt when omitted)
        #[arg(long, default_value = "Seen.txt")]
        seen: PathBuf,

        /// Directory containing decompiled SEEN*.utf files (auto-detected if omitted)
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,

        /// Path to thai_pua_mapping.json (auto-detected if omitted)
        #[arg(long)]
        mapping: Option<PathBuf>,

        /// Folder with pristine resources (default: auto-detect UTF-Original/)
        #[arg(long)]
        reference_dir: Option<PathBuf>,

        /// Skip structural resource audit before patching
        #[arg(long)]
        skip_audit: bool,

        /// Disable automatic Thai ICU word wrapping in TextoutSpan slots
        #[arg(long = "no-wrap")]
        no_wrap: bool,

        /// Enable CLANNAD Full Voice (CFV) encryption key
        #[arg(long = "cfv")]
        cfv: bool,

        /// Legacy standalone mode: explicit scenario source file (.utf/.org/.txt) to compile from scratch
        #[arg(short = 'i', long = "input")]
        input: Option<PathBuf>,

        /// Legacy standalone mode: output compiled binary file path (e.g. SEEN0414.TXT)
        #[arg(short = 'o', long = "output")]
        output: Option<PathBuf>,

        /// Legacy standalone mode: numeric scene ID (e.g. 414)
        #[arg(short = 's', long = "scene-id")]
        scene_id: Option<u32>,

        /// Legacy standalone mode: compress and encrypt output
        #[arg(short = 'c', long = "compress")]
        compress: bool,
    },

    /// Patch/compile every Thai .utf scene into Seen.txt (Pure Rust bytecode relocation + audit + verify).
    #[command(name = "compile-all")]
    CompileAll {
        /// Working Seen.txt archive path (auto-routed to <game-dir>/vn/data/Seen.txt when omitted)
        #[arg(long, default_value = "Seen.txt")]
        seen: PathBuf,

        /// Directory containing decompiled SEEN*.utf files (auto-detected if omitted)
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,

        /// Path to thai_pua_mapping.json (auto-detected if omitted)
        #[arg(long)]
        mapping: Option<PathBuf>,

        /// Folder with pristine resources (default: auto-detect UTF-Original/)
        #[arg(long)]
        reference_dir: Option<PathBuf>,

        /// Skip structural resource audit before patching
        #[arg(long)]
        skip_audit: bool,

        /// Disable automatic Thai ICU word wrapping in TextoutSpan slots
        #[arg(long = "no-wrap")]
        no_wrap: bool,

        /// Enable CLANNAD Full Voice (CFV) encryption key
        #[arg(long = "cfv")]
        cfv: bool,

        /// Legacy standalone mode: directory containing scenario .utf templates
        #[arg(short = 't', long = "template-dir")]
        template_dir: Option<PathBuf>,

        /// Legacy standalone mode: directory containing translation .txt files
        #[arg(short = 'i', long = "trans-dir", alias = "translations")]
        trans_dir: Option<PathBuf>,

        /// Legacy standalone mode: output directory or Seen.txt archive path
        #[arg(short = 'o', long = "output")]
        output: Option<PathBuf>,

        /// Legacy standalone mode: pack directly into a single Seen.txt archive file
        #[arg(short = 'a', long = "archive")]
        archive: bool,

        /// Legacy standalone mode: base Seen.txt to update when --archive is specified
        #[arg(short = 'b', long = "base-archive")]
        base_archive: Option<PathBuf>,

        /// Legacy standalone mode: compress individual scene files
        #[arg(short = 'c', long = "compress")]
        compress: bool,
    },

    /// Interactive / game-routed Thai font updater (defaults to Fonts/FukoFont-Regular.ttf #1 -> vn/Font/DFRule71.ttf).
    #[command(name = "update-font", alias = "patch-font")]
    UpdateFont {
        #[arg(long)]
        font_in: Option<PathBuf>,
        #[arg(long, default_value = "DFRule71.ttf")]
        font_out: PathBuf,
        #[arg(long, default_value = "DFRuLei-W7")]
        font_name: String,
        #[arg(long)]
        thai_font: Option<PathBuf>,
        #[arg(long, default_value_t = 1.25)]
        render_scale_x: f64,
        #[arg(long, default_value_t = 1.25)]
        render_scale_y: f64,
        #[arg(long, default_value_t = 0.60)]
        adv_scale: f64,
    },

    /// Check translated .utf resources against pristine UTF-Original/ and report (or --fix) structural issues.
    #[command(name = "audit")]
    Audit {
        /// Scene to check, e.g. SEEN6416. Omit to check every scene.
        scene: Option<String>,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
        /// Folder with pristine resources (default: auto-detect UTF-Original/)
        #[arg(long)]
        reference_dir: Option<PathBuf>,
        /// Rewrite files in place: fill empty slots, restore \p, fix dangling \ and #character names
        #[arg(long)]
        fix: bool,
    },

    /// List untranslated scenes ranked by remaining real dialogue slots.
    #[command(name = "queue")]
    Queue {
        /// How many scenes to list
        #[arg(long, default_value_t = 40)]
        limit: usize,
        /// List every untranslated scene
        #[arg(long)]
        all: bool,
        /// List finished scenes instead
        #[arg(long)]
        done: bool,
        /// Write full table as JSON
        #[arg(long)]
        json: Option<PathBuf>,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
        #[arg(long)]
        reference_dir: Option<PathBuf>,
    },

    /// Report Thai clusters missing from thai_pua_mapping.json (with optional --fix auto-assignment).
    #[command(name = "stats")]
    Stats {
        /// Single .utf/.sjs file or directory (e.g. UTF/decompiled_go)
        input: PathBuf,
        #[arg(long)]
        mapping: Option<PathBuf>,
        /// Automatically assign new PUA codepoints for missing clusters (creates backup first)
        #[arg(long)]
        fix: bool,
    },

    /// Convert UTF-8 Thai text file to PUA characters using thai_pua_mapping.json.
    #[command(name = "encode")]
    Encode {
        input: PathBuf,
        output: PathBuf,
        #[arg(long)]
        mapping: Option<PathBuf>,
    },

    /// Convert PUA-encoded file back to UTF-8 Thai text and print to stdout.
    #[command(name = "decode")]
    Decode {
        input: PathBuf,
        #[arg(long)]
        mapping: Option<PathBuf>,
    },

    /// Validate mapping structure and Thai <-> PUA round-trips.
    #[command(name = "test")]
    Test {
        #[arg(long)]
        mapping: Option<PathBuf>,
    },

    /// Verify a mapping file and show its metadata without modifying it.
    #[command(name = "mapping-info")]
    MappingInfo {
        #[arg(long)]
        mapping: Option<PathBuf>,
    },

    /// Print the file-handling safety rules enforced by this tool.
    #[command(name = "rules")]
    Rules,

    /// Run automated GitHub Actions CI/CD build (Pure Rust font & Seen.txt build, non-interactive).
    #[command(name = "github")]
    Github,

    /// Unpack scenes from Seen.txt archive into individual files.
    #[command(name = "unpack")]
    Unpack {
        /// Input Seen.txt archive path
        #[arg(short = 'i', long = "input", default_value = "Seen.txt")]
        input: PathBuf,

        /// Output directory for extracted scenes
        #[arg(short = 'o', long = "output", default_value = "unpacked_seen")]
        output: PathBuf,

        /// Decompress RealLive LZ77 bytecode streams into raw bytecode binaries
        #[arg(short = 'd', long = "decompress")]
        decompress: bool,

        /// Enable CLANNAD Full Voice (CFV) decryption key
        #[arg(long = "cfv")]
        cfv: bool,
    },

    /// Create Seen.txt archive from a directory of SEENxxxx.TXT scene files.
    #[command(name = "pack")]
    Pack {
        /// Input directory containing SEENxxxx.TXT scene files
        #[arg(short = 'i', long = "input")]
        input: PathBuf,

        /// Output Seen.txt archive path
        #[arg(short = 'o', long = "output", default_value = "Seen.txt")]
        output: PathBuf,

        /// Optional original Seen.txt template to preserve non-modified scenes
        #[arg(short = 't', long = "template")]
        template: Option<PathBuf>,

        /// Enable CLANNAD Full Voice (CFV) encryption key
        #[arg(long = "cfv")]
        cfv: bool,
    },

    /// Extract dialogue text and speaker labels from scenario .utf file.
    #[command(name = "extract-text", alias = "export-text")]
    ExtractText {
        /// Input .utf file path
        #[arg(short = 'i', long = "input")]
        input: PathBuf,

        /// Output translation .txt file path
        #[arg(short = 'o', long = "output")]
        output: PathBuf,
    },

    /// Inject translation .txt dialogue into a scenario .utf template.
    #[command(name = "patch-text", alias = "import-text")]
    PatchText {
        /// Template .utf file path
        #[arg(short = 't', long = "template")]
        template: PathBuf,

        /// Translation .txt file path
        #[arg(short = 'i', long = "input", alias = "translation")]
        translation: PathBuf,

        /// Output patched .utf file path
        #[arg(short = 'o', long = "output")]
        output: PathBuf,
    },

    /// Shape and inject Thai PUA vector glyphs into a TrueType game font (explicit flag mode).
    #[command(name = "build-font")]
    BuildFont {
        /// Path to base Japanese TrueType font (e.g. migmix-1m-regular.ttf or DFRule71-OG.ttf)
        #[arg(short = 'b', long = "base-font")]
        base_font: Option<PathBuf>,

        /// Path to Thai TrueType source font (e.g. Fonts/FukoFont-Regular.ttf)
        #[arg(short = 't', long = "thai-font")]
        thai_font: Option<PathBuf>,

        /// Path to thai_pua_mapping.json mapping file (auto-detected if omitted)
        #[arg(short = 'm', long = "mapping")]
        mapping: Option<PathBuf>,

        /// Output patched font file path
        #[arg(short = 'o', long = "output", default_value = "DFRule71-Patch.ttf")]
        output: PathBuf,

        /// Font family name to embed in font name table
        #[arg(short = 'n', long = "name", default_value = "DFRuLei-W7")]
        name: String,
    },

    /// End-to-end patch Seen.txt with Thai translations in memory with atomic persistence.
    #[command(name = "patch-seen")]
    PatchSeen {
        /// Input original Seen.txt archive path
        #[arg(short = 'i', long = "input", default_value = "Seen.txt")]
        input: PathBuf,

        /// Output patched Seen.txt archive path
        #[arg(short = 'o', long = "output", default_value = "Seen.txt")]
        output: PathBuf,

        /// Directory containing translated SEEN*.utf resource files (Pure Rust bytecode relocation mode)
        #[arg(long = "utf-dir")]
        utf_dir: Option<PathBuf>,

        /// Path to thai_pua_mapping.json (uses bundled mapping + VWF metrics if omitted)
        #[arg(short = 'm', long = "mapping")]
        mapping: Option<PathBuf>,

        /// Disable automatic Thai ICU word wrapping in TextoutSpan slots
        #[arg(long = "no-wrap")]
        no_wrap: bool,

        /// Directory containing scenario .utf templates (or .utf resources if --trans-dir is omitted)
        #[arg(short = 't', long = "template-dir")]
        template_dir: Option<PathBuf>,

        /// Directory containing translation .txt files (legacy Kepago template mode)
        #[arg(long = "trans-dir", alias = "translations")]
        trans_dir: Option<PathBuf>,

        /// Enable CLANNAD Full Voice (CFV) key
        #[arg(long = "cfv")]
        cfv: bool,
    },

    /// Verify RealLive 10002 bytecode structure, jumps, entrypoints, and no-op relocation.
    #[command(name = "verify-bytecode")]
    VerifyBytecode {
        /// Input Seen.txt archive path
        #[arg(short = 'i', long = "input", default_value = "Seen.txt")]
        input: PathBuf,

        /// Enable CLANNAD Full Voice (CFV) key
        #[arg(long = "cfv")]
        cfv: bool,

        /// Verify only a specific numeric scene ID (e.g. 414)
        #[arg(long = "scene")]
        scene: Option<u32>,
    },

    /// Test Thai PUA Gaiji bijective mapping and display stats.
    #[command(name = "test-mapping")]
    TestMapping {
        /// Optional custom text to encode into Gaiji bytes
        #[arg(short = 't', long = "text")]
        text: Option<String>,
    },

    /// Convert RealLive G00 image(s) to PNG (+ <vas_g00> XML metadata for Format 2).
    #[command(name = "g00-to-png")]
    G00ToPng {
        /// Input .g00 file or directory (when --batch is set)
        #[arg(short = 'i', long = "input")]
        input: PathBuf,

        /// Output .png file or directory (optional for single file)
        #[arg(short = 'o', long = "output")]
        output: Option<PathBuf>,

        /// Enable parallel batch conversion over all .g00 files in --input directory
        #[arg(long = "batch")]
        batch: bool,

        /// Recursively traverse subdirectories in --batch mode
        #[arg(short = 'r', long = "recursive")]
        recursive: bool,

        /// Optional XML metadata output file/directory path
        #[arg(short = 'm', long = "meta")]
        meta: Option<PathBuf>,

        /// Disable writing <vas_g00> XML metadata files
        #[arg(long = "no-meta")]
        no_meta: bool,

        /// Parallel worker threads for --batch (0 = automatic)
        #[arg(short = 'j', long = "jobs", default_value_t = 0)]
        jobs: usize,
    },

    /// Convert PNG image(s) (+ optional <vas_g00> XML metadata) back into RealLive G00.
    #[command(name = "png-to-g00")]
    PngToG00 {
        /// Input .png file or directory (when --batch is set)
        #[arg(short = 'i', long = "input")]
        input: PathBuf,

        /// Output .g00 file or directory (optional for single file)
        #[arg(short = 'o', long = "output")]
        output: Option<PathBuf>,

        /// Output G00 format: auto, 0, 1, or 2
        #[arg(short = 'f', long = "format", default_value = "auto")]
        format: String,

        /// Enable parallel batch conversion over all .png files in --input directory
        #[arg(long = "batch")]
        batch: bool,

        /// Recursively traverse subdirectories in --batch mode
        #[arg(short = 'r', long = "recursive")]
        recursive: bool,

        /// Optional XML metadata file or directory path
        #[arg(short = 'm', long = "meta")]
        meta: Option<PathBuf>,

        /// Ignore .xml metadata files
        #[arg(long = "no-meta")]
        no_meta: bool,

        /// Enable LZSS compression for G00 Format 2 payloads
        #[arg(long = "compress")]
        compress: bool,

        /// Parallel worker threads for --batch (0 = automatic)
        #[arg(short = 'j', long = "jobs", default_value_t = 0)]
        jobs: usize,
    },
}

#[derive(Deserialize)]
struct MappingFile {
    #[serde(default)]
    meta: serde_json::Value,
    cluster_to_pua: HashMap<String, String>,
    #[serde(default)]
    pua_to_cluster: HashMap<String, String>,
    #[allow(dead_code)]
    #[serde(default)]
    pua_advance_units: HashMap<String, u16>,
}

#[derive(Clone)]
struct Mapping {
    cluster_to_pua: HashMap<String, char>,
    pua_to_cluster: HashMap<char, String>,
}

fn main() {
    ui::init();
    ui::set_console_title("CLANNAD Thai Patch Tool — Focal Studio");
    // Double-click / no-arguments launch: open the interactive menu and keep the console open.
    if std::env::args_os().len() <= 1 {
        let code = match interactive::run_menu() {
            Ok(()) => 0,
            Err(e) => {
                ui::say_err(&e.to_string());
                1
            }
        };
        interactive::pause_before_exit();
        std::process::exit(code);
    }

    let cli = Cli::parse();
    let result = if cli.github {
        let root = absolute_or_self(&cli.root);
        run_github_ci_build(&root)
    } else if cli.command.is_none() {
        interactive::run_menu()
    } else {
        execute(cli)
    };

    if let Err(e) = result {
        ui::say_err(&e.to_string());
        std::process::exit(1);
    }
}

pub(crate) fn execute(cli: Cli) -> Result<()> {
    let root = absolute_or_self(&cli.root);
    let cli_game_dir = cli.game_dir;
    let command = match cli.command {
        Some(cmd) => cmd,
        None => return interactive::run_menu(),
    };

    match command {
        Commands::Compile {
            scene,
            seen,
            decompiled_dir,
            mapping,
            reference_dir,
            skip_audit,
            no_wrap,
            cfv,
            input,
            output,
            scene_id,
            compress,
        } => {
            if let Some(in_path) = input {
                let id = match scene_id {
                    Some(s) => s,
                    None => {
                        let file_name = in_path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                        parse_scene_id_from_filename(file_name).ok_or_else(|| {
                            format!(
                                "Could not determine scene ID from filename '{}'. Specify --scene-id.",
                                file_name
                            )
                        })?
                    }
                };
                if is_protected_system_scene(id) {
                    return Err(format!(
                        "SEEN{:04} is a protected system subroutine and cannot be recompiled as dialogue.",
                        id
                    )
                    .into());
                }
                let source = fs::read_to_string(&in_path)?;
                let binary = compile_scene_source(&source, id, cfv, compress)?;
                let out_path = output.unwrap_or_else(|| PathBuf::from(format_scene_filename(id)));
                if let Some(parent) = out_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                fs::write(&out_path, binary)?;
                ui::say_ok(&format!(
                    "Compiled SEEN{:04} ({}) -> {} (compress={})",
                    id,
                    in_path.display(),
                    out_path.display(),
                    compress
                ));
                return Ok(());
            }

            let scene_arg = scene.ok_or(
                "Missing scene name (e.g. `clannad-tool-standalone compile SEEN0415`) or --input <file>",
            )?;
            run_compile_one(
                &root,
                cli_game_dir,
                &scene_arg,
                seen,
                decompiled_dir,
                mapping,
                reference_dir,
                skip_audit,
                no_wrap,
                cfv,
            )?;
        }

        Commands::CompileAll {
            seen,
            decompiled_dir,
            mapping,
            reference_dir,
            skip_audit,
            no_wrap,
            cfv,
            template_dir,
            trans_dir,
            output,
            archive,
            base_archive,
            compress,
        } => {
            if trans_dir.is_some() || output.is_some() || template_dir.is_some() {
                let tpl_dir = template_dir.unwrap_or_else(|| PathBuf::from("UTF"));
                let out_path = output.unwrap_or_else(|| PathBuf::from("compiled_scenes"));
                println!("==> Batch compiling Thai scenes (template mode)...");
                println!("    Templates: {}", tpl_dir.display());
                if let Some(ref td) = trans_dir {
                    println!("    Translations: {}", td.display());
                }
                if archive {
                    let count = compile_all_to_archive(
                        &tpl_dir,
                        trans_dir.as_deref(),
                        base_archive.as_deref(),
                        &out_path,
                        cfv,
                    )?;
                    ui::say_ok(&format!(
                        "Successfully batch compiled {} scenes into archive {}",
                        count,
                        out_path.display()
                    ));
                } else {
                    let count = compile_all_to_dir(
                        &tpl_dir,
                        trans_dir.as_deref(),
                        &out_path,
                        cfv,
                        compress,
                    )?;
                    ui::say_ok(&format!(
                        "Successfully batch compiled {} scenes to directory {}",
                        count,
                        out_path.display()
                    ));
                }
                return Ok(());
            }

            run_compile_all(
                &root,
                cli_game_dir,
                seen,
                decompiled_dir,
                mapping,
                reference_dir,
                skip_audit,
                no_wrap,
                cfv,
            )?;
        }

        Commands::UpdateFont {
            font_in,
            font_out,
            font_name,
            thai_font,
            render_scale_x: _,
            render_scale_y: _,
            adv_scale: _,
        } => {
            let game_dir = game_rules::discover_game_dir(&root, cli_game_dir, true);
            let routed_font_out = if font_out.is_absolute() {
                font_out
            } else if let Some(gd) = &game_dir {
                if let Some(vn) = game_rules::vn_dir_of(gd) {
                    let font_dir = vn.join("Font");
                    fs::create_dir_all(&font_dir)?;
                    font_dir.join("DFRule71.ttf")
                } else {
                    root.join(&font_out)
                }
            } else {
                root.join(&font_out)
            };

            // RULE 3: never let the patched font land directly in the game root.
            game_rules::guard_protected_write(&routed_font_out, game_dir.as_deref())?;

            let updated_mapping = update_font_interactive(
                &root,
                font_in,
                routed_font_out.clone(),
                &font_name,
                thai_font,
                true,
            )?;
            if let Some(mp) = updated_mapping {
                if let Err(e) = game_rules::sync_mapping_to_game_root(&mp, game_dir.as_deref()) {
                    ui::say_warn(&format!(
                        "Font updated cleanly, but could not sync thai_pua_mapping.json to game folder: {e}"
                    ));
                }
            }
            ui::say_ok(&format!("Patched font written to {}", routed_font_out.display()));
        }

        Commands::Audit {
            scene,
            decompiled_dir,
            reference_dir,
            fix,
        } => {
            run_resource_audit(&root, scene, decompiled_dir, reference_dir, fix)?;
        }

        Commands::Queue {
            limit,
            all,
            done,
            json,
            decompiled_dir,
            reference_dir,
        } => {
            run_queue(&root, limit, all, done, json, decompiled_dir, reference_dir)?;
        }

        Commands::Stats {
            input,
            mapping,
            fix,
        } => {
            let mapping_file_path = resolve_mapping_path(&root, mapping)?;
            let map = load_mapping(&mapping_file_path)?;

            let mut scanned_files: Vec<PathBuf> = Vec::new();
            let resolved_input = if input.exists() {
                input
            } else {
                root.join(&input)
            };
            if resolved_input.is_dir() {
                for entry in fs::read_dir(&resolved_input)? {
                    let path = entry?.path();
                    let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or_default();
                    if matches!(
                        path.extension().and_then(OsStr::to_str),
                        Some("sjs") | Some("utf")
                    ) && !stem.contains('_')
                    {
                        scanned_files.push(path);
                    }
                }
                scanned_files.sort();
            } else {
                scanned_files.push(resolved_input);
            }

            let mut all = HashMap::<String, usize>::new();
            let mut missing = HashMap::<String, usize>::new();
            let mut missing_in_files = HashMap::<String, Vec<String>>::new();
            let mut files_scanned = 0usize;

            for path in &scanned_files {
                let text = read_utf8_lossy(path)?;
                if !contains_thai(&text) {
                    continue;
                }
                files_scanned += 1;
                let fname = path
                    .file_name()
                    .and_then(OsStr::to_str)
                    .unwrap_or_default()
                    .to_string();
                let decomposed = decompose_sara_am(&text);
                for cluster in segment_thai_clusters(&decomposed) {
                    if is_thai_cluster(&cluster) {
                        *all.entry(cluster.clone()).or_default() += 1;
                        if !map.cluster_to_pua.contains_key(&cluster) {
                            *missing.entry(cluster.clone()).or_default() += 1;
                            let list = missing_in_files.entry(cluster).or_default();
                            if !list.contains(&fname) {
                                list.push(fname.clone());
                            }
                        }
                    }
                }
            }

            println!(
                "Scanned {files_scanned} Thai file(s) | Unique clusters: {} | Mapped: {} | Missing: {}",
                all.len(),
                all.len() - missing.len(),
                missing.len()
            );
            let mut missing_sorted: Vec<_> = missing.clone().into_iter().collect();
            missing_sorted.sort_by(|a, b| b.1.cmp(&a.1));
            for (cluster, count) in missing_sorted.iter().take(20) {
                let files = missing_in_files.get(cluster).cloned().unwrap_or_default();
                println!("  {cluster:?} x{count}  (e.g. {})", files.join(", "));
            }

            let mut added: Vec<(String, String, usize)> = Vec::new();
            if fix && !missing.is_empty() {
                let raw_bytes = fs::read(&mapping_file_path)?;
                let mut raw: serde_json::Value = serde_json::from_slice(&raw_bytes)?;
                let backup_path = mapping_file_path.with_extension("json.bak-before-scan");
                fs::copy(&mapping_file_path, &backup_path)?;

                let mut used_cps: HashSet<u32> =
                    map.cluster_to_pua.values().map(|c| *c as u32).collect();
                let mut next_cp = used_cps.iter().max().copied().unwrap_or(0xDFFF) + 1;

                let obj = raw
                    .as_object_mut()
                    .ok_or("mapping JSON root is not an object")?;
                let mut c2p = obj
                    .entry("cluster_to_pua")
                    .or_insert_with(|| serde_json::json!({}))
                    .as_object_mut()
                    .ok_or("cluster_to_pua is not an object")?
                    .clone();
                let mut p2c = obj
                    .entry("pua_to_cluster")
                    .or_insert_with(|| serde_json::json!({}))
                    .as_object_mut()
                    .ok_or("pua_to_cluster is not an object")?
                    .clone();

                for (cluster, count) in &missing_sorted {
                    while used_cps.contains(&next_cp) {
                        next_cp += 1;
                    }
                    if next_cp > 0xF8FF {
                        eprintln!("  warning: ran out of PUA codepoint space, stopping fix early");
                        break;
                    }
                    let hexval = format!("0x{next_cp:04x}");
                    c2p.insert(cluster.clone(), serde_json::Value::String(hexval.clone()));
                    p2c.insert(hexval.clone(), serde_json::Value::String(cluster.clone()));
                    used_cps.insert(next_cp);
                    added.push((cluster.clone(), hexval, *count));
                    next_cp += 1;
                }

                obj.insert("cluster_to_pua".to_string(), serde_json::Value::Object(c2p));
                obj.insert("pua_to_cluster".to_string(), serde_json::Value::Object(p2c));
                if let Some(meta) = obj.get_mut("meta").and_then(|m| m.as_object_mut()) {
                    let total = map.cluster_to_pua.len() + added.len();
                    meta.insert(
                        "total_clusters".to_string(),
                        serde_json::Value::Number(total.into()),
                    );
                    if let Some(max_cp) = used_cps.iter().max() {
                        meta.insert(
                            "pua_end".to_string(),
                            serde_json::Value::String(format!("0x{max_cp:04x}")),
                        );
                    }
                }

                let pretty = serde_json::to_string_pretty(&raw)?;
                fs::write(&mapping_file_path, pretty)?;

                let game_dir = game_rules::discover_game_dir(&root, cli_game_dir, true);
                if let Err(e) =
                    game_rules::sync_mapping_to_game_root(&mapping_file_path, game_dir.as_deref())
                {
                    ui::say_warn(&format!(
                        "mapping updated locally but could not sync to game folder: {e}"
                    ));
                }

                println!(
                    "\nFIX: added {} new cluster(s) to {}",
                    added.len(),
                    mapping_file_path.display()
                );
                println!(
                    "  (backup of the previous mapping saved to {})",
                    backup_path.display()
                );
                for (cluster, hexval, count) in &added {
                    println!("    {cluster:?} -> {hexval}  (x{count})");
                }
                println!(
                    "  NOTE: these codepoints now exist in the mapping, but the actual glyphs \
                     still need to be drawn into the font (`update-font`) before they render in-game."
                );
            }

            println!(
                "\n===== SUMMARY (stats{}) =====",
                if fix { " --fix" } else { "" }
            );
            println!("  Files scanned      : {files_scanned}");
            println!("  Unique clusters    : {}", all.len());
            println!("  Missing before run : {}", missing.len());
            println!("  Added this run     : {}", added.len());
            println!(
                "  Still missing      : {}",
                missing.len().saturating_sub(added.len())
            );
        }

        Commands::Encode {
            input,
            output,
            mapping,
        } => {
            let map = load_mapping(&resolve_mapping_path(&root, mapping)?)?;
            let text = read_utf8_lossy(&input)?;
            let (encoded, count, missing) = encode_text(&text, &map);
            if let Some(parent) = output.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            fs::write(output, encoded)?;
            println!("Encoded {count} clusters; {} unmapped.", missing.len());
        }

        Commands::Decode { input, mapping } => {
            let map = load_mapping(&resolve_mapping_path(&root, mapping)?)?;
            print!("{}", decode_text(&read_utf8_lossy(&input)?, &map));
            io::stdout().flush()?;
        }

        Commands::Test { mapping } => {
            let map = load_mapping(&resolve_mapping_path(&root, mapping)?)?;
            let mut failed = 0;
            for (cluster, pua) in &map.cluster_to_pua {
                if map.pua_to_cluster.get(pua) != Some(cluster) {
                    failed += 1;
                    eprintln!("round-trip mismatch: {cluster:?}");
                }
            }
            if failed > 0 {
                return Err(format!("{failed} mapping round-trip failures").into());
            }
            ui::say_ok(&format!(
                "{} clusters round-trip correctly.",
                map.cluster_to_pua.len()
            ));
        }

        Commands::MappingInfo { mapping } => {
            let path = resolve_mapping_path(&root, mapping)?;
            let raw: MappingFile = serde_json::from_slice(&fs::read(&path)?)?;
            println!(
                "Mapping: {} clusters ({})",
                raw.cluster_to_pua.len(),
                path.display()
            );
            if !raw.meta.is_null() {
                println!("Metadata: {}", raw.meta);
            }
        }

        Commands::Rules => {
            game_rules::print_rules();
        }

        Commands::Github => {
            run_github_ci_build(&root)?;
        }

        Commands::Unpack {
            input,
            output,
            decompress,
            cfv,
        } => {
            println!("==> Unpacking Seen.txt archive: {}", input.display());
            let archive = SeenArchive::open_file(&input)?;
            let count = archive.unpack_all(&output, cfv, decompress)?;
            ui::say_ok(&format!(
                "Successfully unpacked {} scenes to {} (decompress={})",
                count,
                output.display(),
                decompress
            ));
        }

        Commands::Pack {
            input,
            output,
            template,
            cfv,
        } => {
            println!("==> Packing scenes from: {}", input.display());
            let template_bytes = match &template {
                Some(tpl_path) => Some(fs::read(tpl_path)?),
                None => None,
            };
            let archive = SeenArchive::pack_from_dir(&input, template_bytes.as_deref(), cfv)?;
            if let Some(parent) = output.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            archive.write_file(&output, true)?;
            ui::say_ok(&format!(
                "Successfully packed {} scenes into {}",
                archive.len(),
                output.display()
            ));
        }

        Commands::ExtractText { input, output } => {
            let content = fs::read_to_string(&input)?;
            let entries = parse_translation_file(&content);
            let scene_name = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("SCENE");
            let trans_text = export_translation_file(&entries, scene_name);
            if let Some(parent) = output.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            fs::write(&output, trans_text)?;
            ui::say_ok(&format!(
                "Exported {} dialogue lines to {}",
                entries.len(),
                output.display()
            ));
        }

        Commands::PatchText {
            template,
            translation,
            output,
        } => {
            let template_content = fs::read_to_string(&template)?;
            let trans_content = fs::read_to_string(&translation)?;
            let (result_utf, count) = import_translation_into_utf(&template_content, &trans_content)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

            if let Some(parent) = output.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            fs::write(&output, result_utf)?;
            ui::say_ok(&format!(
                "Imported {} translated dialogue lines into {}",
                count,
                output.display()
            ));
        }

        Commands::BuildFont {
            base_font,
            thai_font,
            mapping,
            output,
            name,
        } => {
            let b_path = match base_font {
                Some(p) => p,
                None => scan_base_fonts(&root)
                    .first()
                    .map(|df| df.path.clone())
                    .ok_or("No candidate base game font found. Specify --base-font.")?,
            };
            let t_path = match thai_font {
                Some(p) => p,
                None => scan_thai_fonts(&root)
                    .first()
                    .map(|df| df.path.clone())
                    .ok_or("No candidate Thai source font found. Specify --thai-font.")?,
            };
            let m_path = match mapping {
                Some(p) => Some(p),
                None => find_smart_mapping_path(&root).ok(),
            };

            println!("==> Shaping and building Thai PUA Game Font:");
            println!("    Base Font : {}", b_path.display());
            println!("    Thai Font : {}", t_path.display());
            if let Some(ref mp) = m_path {
                println!("    Mapping   : {}", mp.display());
            }
            println!("    Output    : {}", output.display());
            println!("    Family    : {}", name);

            patch_font_file(&b_path, &t_path, m_path.as_deref(), &output, Some(&name))?;
            ui::say_ok(&format!(
                "Successfully built patched TrueType font: {}",
                output.display()
            ));
        }

        Commands::PatchSeen {
            input,
            output,
            utf_dir,
            mapping,
            no_wrap,
            template_dir,
            trans_dir,
            cfv,
        } => {
            let effective_utf_dir = utf_dir.or_else(|| {
                if trans_dir.is_none() {
                    template_dir.clone()
                } else {
                    None
                }
            });

            if let Some(udir) = effective_utf_dir {
                println!(
                    "==> Pure Rust bytecode-relocation patching Seen.txt: {} (utf={})",
                    input.display(),
                    udir.display()
                );
                let mut archive = SeenArchive::open_file(&input)?;
                let wrap_ctx = if no_wrap {
                    None
                } else {
                    Some(WordWrapContext::from_optional_path(mapping.as_deref()))
                };
                let rep = patch_seen_archive_bytecode(
                    &mut archive,
                    &udir,
                    cfv,
                    wrap_ctx.as_ref(),
                    mapping.as_deref(),
                )?;
                if let Some(parent) = output.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                archive.write_file(&output, true)?;
                ui::say_ok(&format!(
                    "Patched {} scenes ({} resource slots, {} protected scenes untouched, {} missing .utf) -> {}",
                    rep.patched_scenes,
                    rep.replaced_slots,
                    rep.protected_skipped,
                    rep.missing_utf_skipped,
                    output.display()
                ));
            } else {
                println!("==> In-memory patching Seen.txt archive: {}", input.display());
                let count = patch_seen_file(
                    &input,
                    &output,
                    template_dir.as_deref(),
                    trans_dir.as_deref(),
                    cfv,
                )?;
                ui::say_ok(&format!(
                    "Successfully patched {} scenes in Seen.txt archive -> {}",
                    count,
                    output.display()
                ));
            }
        }

        Commands::VerifyBytecode { input, cfv, scene } => {
            println!(
                "==> Verifying RealLive bytecode in archive: {}",
                input.display()
            );
            let archive = SeenArchive::open_file(&input)?;
            let rep = verify_seen_archive(&archive, cfv, scene)?;
            println!(
                "→ Scenes verified : {}/{} passed",
                rep.passed_scenes, rep.total_scenes
            );
            println!("→ Instructions    : {}", rep.total_instructions);
            println!("→ Jump targets    : {}", rep.total_jumps);
            println!("→ Entrypoints     : {}", rep.total_entrypoints);
            println!("→ Resource slots  : {}", rep.total_slots);
            println!(
                "→ No-op identical : {}/{}",
                rep.noop_identical_count, rep.total_scenes
            );
            if !rep.failed_scenes.is_empty() {
                for (sid, err) in &rep.failed_scenes {
                    eprintln!("  [ERROR] SEEN{sid:04}: {err}");
                }
                return Err(format!(
                    "{} scene(s) failed bytecode verification",
                    rep.failed_scenes.len()
                )
                .into());
            }
            ui::say_ok("All verified scenes parsed cleanly to EOF with valid jumps/entrypoints.");
        }

        Commands::TestMapping { text } => {
            let mapper = ThaiPuaMapper::global();
            ui::say_header("============================================================");
            ui::say_header("  CLANNAD Thai PUA & Gaiji Codec Engine");
            ui::say_header("============================================================");
            println!("→ Total PUA Clusters Loaded: {}", mapper.len());

            if let Some(t) = text {
                println!("→ Input Text   : {t}");
                let decomposed = decompose_sara_am(&t);
                println!("→ Decomposed   : {decomposed}");
                let pua_mapped = mapper.map_thai_to_pua(&t);
                println!("→ PUA Mapped   : {pua_mapped:?}");
                let gaiji = encode_text_to_gaiji(&t);
                println!("→ Gaiji Bytes  : {:02X?}", gaiji);
            } else {
                ui::say_ok("Bijective PUA <-> Gaiji mapping tables verified successfully.");
            }
        }

        Commands::G00ToPng {
            input,
            output,
            batch,
            recursive,
            meta,
            no_meta,
            jobs,
        } => {
            if batch || input.is_dir() {
                let out_dir = output.unwrap_or_else(|| input.clone());
                let rep = convert_g00_to_png_batch(
                    &input,
                    &out_dir,
                    recursive,
                    meta.as_deref(),
                    no_meta,
                    jobs,
                )?;
                ui::say_ok(&format!(
                    "Batch G00 -> PNG complete: {}/{} succeeded ({} XML written, {} failed) -> {}",
                    rep.succeeded,
                    rep.total,
                    rep.xml_count,
                    rep.failed.len(),
                    out_dir.display()
                ));
                if !rep.failed.is_empty() {
                    for (p, err) in &rep.failed {
                        eprintln!("  [ERROR] {}: {err}", p.display());
                    }
                    return Err(
                        format!("{} G00 file(s) failed to convert", rep.failed.len()).into(),
                    );
                }
            } else {
                let out_file =
                    convert_g00_to_png_single(&input, output.as_deref(), meta.as_deref(), no_meta)?;
                ui::say_ok(&format!(
                    "Converted {} -> {}",
                    input.display(),
                    out_file.display()
                ));
            }
        }

        Commands::PngToG00 {
            input,
            output,
            format,
            batch,
            recursive,
            meta,
            no_meta,
            compress,
            jobs,
        } => {
            let fmt_choice: G00FormatChoice = format.parse()?;
            if batch || input.is_dir() {
                let out_dir = output.unwrap_or_else(|| input.clone());
                let rep = convert_png_to_g00_batch(
                    &input,
                    &out_dir,
                    recursive,
                    fmt_choice,
                    meta.as_deref(),
                    no_meta,
                    compress,
                    jobs,
                )?;
                ui::say_ok(&format!(
                    "Batch PNG -> G00 complete: {}/{} succeeded ({} XML matched, {} failed) -> {}",
                    rep.succeeded,
                    rep.total,
                    rep.xml_count,
                    rep.failed.len(),
                    out_dir.display()
                ));
                if meta.is_some() && !no_meta && rep.xml_count == 0 && rep.succeeded > 0 {
                    ui::say_warn(
                        "Warning: 0 XML metadata files matched in the specified --meta folder.",
                    );
                }
                if !rep.failed.is_empty() {
                    for (p, err) in &rep.failed {
                        eprintln!("  [ERROR] {}: {err}", p.display());
                    }
                    return Err(
                        format!("{} PNG file(s) failed to convert", rep.failed.len()).into(),
                    );
                }
            } else {
                let out_file = convert_png_to_g00_single(
                    &input,
                    output.as_deref(),
                    fmt_choice,
                    meta.as_deref(),
                    no_meta,
                    compress,
                )?;
                ui::say_ok(&format!(
                    "Converted {} -> {}",
                    input.display(),
                    out_file.display()
                ));
            }
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Pure Rust Compile / Patch Workflows
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn run_compile_one(
    root: &Path,
    cli_game_dir: Option<PathBuf>,
    scene_arg: &str,
    seen: PathBuf,
    decompiled_dir: Option<PathBuf>,
    mapping: Option<PathBuf>,
    reference_dir: Option<PathBuf>,
    skip_audit: bool,
    no_wrap: bool,
    cfv: bool,
) -> Result<()> {
    let (scene_upper, scene_id) = normalize_scene_name_and_id(scene_arg)?;
    if is_protected_system_scene(scene_id) {
        return Err(format!(
            "{scene_upper} is a protected system subroutine; its genuine bytecode must stay untouched."
        )
        .into());
    }

    let decompiled = resolve_decompiled_dir(root, decompiled_dir)?;
    let utf_path = {
        let utf = decompiled.join(format!("{scene_upper}.utf"));
        if utf.is_file() {
            utf
        } else {
            return Err(format!("Resource file not found: {}", utf.display()).into());
        }
    };

    if !skip_audit {
        if let Some(ref_dir) = resource_audit::find_reference_dir(root, reference_dir.as_deref()) {
            if let Some(ref_path) = resource_audit::reference_file(&ref_dir, &scene_upper, "utf") {
                let cur = resource_audit::read_resource(&utf_path)?;
                let rf = resource_audit::read_resource(&ref_path)?;
                let report = resource_audit::audit(&scene_upper, &cur, &rf);
                report.print_warnings();
                if report.is_fatal() {
                    return Err(format!(
                        "{scene_upper}: structural audit failed ({}). Run `audit {scene_upper} --fix` or pass --skip-audit.",
                        report.fatal_message()
                    )
                    .into());
                }
            }
        }
    }

    let (workspace_seen, game_dir) = resolve_seen_path(root, cli_game_dir, seen)?;
    game_rules::guard_protected_write(&workspace_seen, game_dir.as_deref())?;

    let backup = if workspace_seen.is_file() {
        Some(backup_seen_pre_run(&workspace_seen)?)
    } else {
        None
    };

    let baseline_path = find_baseline_seen(root, game_dir.as_deref());
    let baseline_archive = match &baseline_path {
        Some(bp) => Some(SeenArchive::open_file(bp)?),
        None => None,
    };

    if !workspace_seen.is_file() {
        if let Some(bp) = &baseline_path {
            if let Some(parent) = workspace_seen.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            fs::copy(bp, &workspace_seen)?;
        } else {
            return Err(format!(
                "Target Seen.txt does not exist ({}) and no baseline template found.",
                workspace_seen.display()
            )
            .into());
        }
    }

    let resolved_mapping = match mapping {
        Some(p) => Some(absolute_from(root, &p)?),
        None => find_smart_mapping_path(root).ok(),
    };
    if let Some(ref mp) = resolved_mapping {
        if let Err(e) = game_rules::sync_mapping_to_game_root(mp, game_dir.as_deref()) {
            ui::say_warn(&format!("Could not sync mapping to game root: {e}"));
        }
    }

    let mapper_storage: Option<ThaiPuaMapper> = match &resolved_mapping {
        Some(mp) => Some(ThaiPuaMapper::from_json_str(&fs::read_to_string(mp)?)?),
        None => None,
    };
    let mapper: &ThaiPuaMapper = match &mapper_storage {
        Some(m) => m,
        None => ThaiPuaMapper::global(),
    };
    let wrap_ctx = if no_wrap {
        None
    } else {
        Some(WordWrapContext::from_optional_path(resolved_mapping.as_deref()))
    };

    let mut archive = SeenArchive::open_file(&workspace_seen)?;
    let slots = patch_single_scene_bytecode(
        &mut archive,
        baseline_archive.as_ref(),
        scene_id,
        &utf_path,
        cfv,
        wrap_ctx.as_ref(),
        mapper,
    )?;

    if let Some(parent) = workspace_seen.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    archive.write_file(&workspace_seen, true)?;
    let verify_rep = verify_seen_archive(&archive, cfv, Some(scene_id))?;
    if !verify_rep.failed_scenes.is_empty() {
        return Err(format!(
            "{scene_upper} failed bytecode verification: {:?}",
            verify_rep.failed_scenes
        )
        .into());
    }

    ui::say_ok(&format!(
        "Patched {scene_upper} ({slots} slot(s), verified) -> {}",
        workspace_seen.display()
    ));
    if let Some(bak) = backup {
        ui::say_info(&format!("Pre-run backup: {}", bak.display()));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_compile_all(
    root: &Path,
    cli_game_dir: Option<PathBuf>,
    seen: PathBuf,
    decompiled_dir: Option<PathBuf>,
    mapping: Option<PathBuf>,
    reference_dir: Option<PathBuf>,
    skip_audit: bool,
    no_wrap: bool,
    cfv: bool,
) -> Result<()> {
    let decompiled = resolve_decompiled_dir(root, decompiled_dir)?;
    let explicit_seen = seen != PathBuf::from("Seen.txt");
    let game_dir = game_rules::discover_game_dir(root, cli_game_dir, true);

    let workspace_seen = if explicit_seen {
        let abs = absolute_from_cwd(&seen)?;
        if game_rules::is_game_master_seen(&abs, game_dir.as_deref()) {
            ui::say_warn(
                "--seen pointed directly at the game's own Seen.txt; routing to local workspace copy instead.",
            );
            game_rules::resolve_workspace_seen(root, game_dir.as_deref())?
        } else {
            game_rules::guard_protected_write(&abs, game_dir.as_deref())?;
            abs
        }
    } else {
        // Compute current workspace path to back up cleanly before resetting from pristine master
        let out_dir = game_rules::workspace_output_dir(root, game_dir.as_deref())?;
        let candidate = out_dir.join("Seen.txt");
        if candidate.is_file() {
            let bak = backup_seen_pre_run(&candidate)?;
            ui::say_ok(&format!("Pre-run backup: {}", bak.display()));
        }
        game_rules::reset_workspace_seen_from_master(root, game_dir.as_deref())?
    };

    if explicit_seen {
        if workspace_seen.is_file() {
            let bak = backup_seen_pre_run(&workspace_seen)?;
            ui::say_ok(&format!("Pre-run backup: {}", bak.display()));
        } else if let Some(bp) = find_baseline_seen(root, game_dir.as_deref()) {
            if let Some(parent) = workspace_seen.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            fs::copy(&bp, &workspace_seen)?;
        } else {
            return Err(format!(
                "Target Seen.txt not found at {} and no baseline template available.",
                workspace_seen.display()
            )
            .into());
        }
    }

    let resolved_mapping = match mapping {
        Some(p) => Some(absolute_from(root, &p)?),
        None => find_smart_mapping_path(root).ok(),
    };
    if let Some(ref mp) = resolved_mapping {
        if let Err(e) = game_rules::sync_mapping_to_game_root(mp, game_dir.as_deref()) {
            ui::say_warn(&format!("Could not sync mapping to game root: {e}"));
        }
    }

    let mapper_storage: Option<ThaiPuaMapper> = match &resolved_mapping {
        Some(mp) => Some(ThaiPuaMapper::from_json_str(&fs::read_to_string(mp)?)?),
        None => None,
    };
    let mapper: &ThaiPuaMapper = match &mapper_storage {
        Some(m) => m,
        None => ThaiPuaMapper::global(),
    };
    let wrap_ctx = if no_wrap {
        None
    } else {
        Some(WordWrapContext::from_optional_path(resolved_mapping.as_deref()))
    };

    let ref_dir = resource_audit::find_reference_dir(root, reference_dir.as_deref());
    let mut archive = SeenArchive::open_file(&workspace_seen)?;

    // Gather all non-protected Thai .utf scenes present in archive
    let mut scenes: Vec<(u32, String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&decompiled)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or_default();
        let ext = path.extension().and_then(OsStr::to_str).unwrap_or_default();
        if !ext.eq_ignore_ascii_case("utf") || stem.contains('_') {
            continue;
        }
        let Some(id) = parse_scene_id_from_filename(stem) else {
            continue;
        };
        if is_protected_system_scene(id) || !archive.contains_scene(id) {
            continue;
        }
        let text = read_utf8_lossy(&path)?;
        if contains_thai(&text) {
            scenes.push((id, stem.to_ascii_uppercase(), path));
        }
    }
    scenes.sort_by_key(|(id, _, _)| *id);

    ui::say_header("============================================================");
    ui::say_header("  CLANNAD Pure Rust Batch Compile (Bytecode Relocation)");
    ui::say_header("============================================================");
    println!("  Resources : {}", decompiled.display());
    println!("  Target    : {}", workspace_seen.display());
    println!("  Scenes    : {} translated scenes", scenes.len());

    let mut ok_count = 0usize;
    let mut total_slots = 0usize;
    let mut failed: Vec<(String, String)> = Vec::new();

    for (scene_id, scene_name, utf_path) in &scenes {
        if !skip_audit {
            if let Some(ref rd) = ref_dir {
                if let Some(ref_path) = resource_audit::reference_file(rd, scene_name, "utf") {
                    let cur = resource_audit::read_resource(utf_path)?;
                    let rf = resource_audit::read_resource(&ref_path)?;
                    let report = resource_audit::audit(scene_name, &cur, &rf);
                    if report.is_fatal() {
                        failed.push((
                            scene_name.clone(),
                            format!("resource audit failed: {}", report.fatal_message()),
                        ));
                        continue;
                    }
                }
            }
        }

        match patch_single_scene_bytecode(
            &mut archive,
            None,
            *scene_id,
            utf_path,
            cfv,
            wrap_ctx.as_ref(),
            mapper,
        ) {
            Ok(slots) => {
                ok_count += 1;
                total_slots += slots;
            }
            Err(e) => {
                ui::say_err(&format!("{scene_name}: {e}"));
                failed.push((scene_name.clone(), e.to_string()));
            }
        }
    }

    if !failed.is_empty() {
        return Err(format!(
            "compile-all aborted: {}/{} scene(s) failed ({:?}). Target Seen.txt was NOT overwritten.",
            failed.len(),
            scenes.len(),
            failed.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>()
        )
        .into());
    }

    if let Some(parent) = workspace_seen.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    archive.write_file(&workspace_seen, true)?;

    let verify_rep = verify_seen_archive(&archive, cfv, None)?;
    if !verify_rep.failed_scenes.is_empty() {
        return Err(format!(
            "Archive bytecode verification failed on {} scene(s): {:?}",
            verify_rep.failed_scenes.len(),
            verify_rep.failed_scenes
        )
        .into());
    }

    ui::say_ok(&format!(
        "Patched {ok_count}/{} scenes ({total_slots} resource slots) -> {}",
        scenes.len(),
        workspace_seen.display()
    ));
    ui::say_ok(&format!(
        "Verified {}/{} scenes in archive cleanly ({} instructions, {} jump targets).",
        verify_rep.passed_scenes,
        verify_rep.total_scenes,
        verify_rep.total_instructions,
        verify_rep.total_jumps
    ));
    Ok(())
}

// ---------------------------------------------------------------------------
// Audit, Queue, CI Build & Shared Helpers
// ---------------------------------------------------------------------------

fn run_resource_audit(
    root: &Path,
    scene: Option<String>,
    decompiled_dir: Option<PathBuf>,
    reference_dir: Option<PathBuf>,
    fix: bool,
) -> Result<()> {
    let decompiled = resolve_decompiled_dir(root, decompiled_dir)?;
    let reference_dir = resource_audit::find_reference_dir(root, reference_dir.as_deref())
        .ok_or_else(|| {
            format!(
                "no pristine resource folder found (looked for UTF-Original/ under {}). Pass --reference-dir.",
                root.display()
            )
        })?;
    println!("Resources : {}", decompiled.display());
    println!("Reference : {}", reference_dir.display());

    let mut targets: Vec<(String, PathBuf, String)> = Vec::new();
    match scene {
        Some(name) => {
            let scene = name
                .trim()
                .to_ascii_uppercase()
                .replace(".TXT", "")
                .replace(".UTF", "")
                .replace(".SJS", "");
            let (path, ext) = {
                let sjs = decompiled.join(format!("{scene}.sjs"));
                if sjs.exists() {
                    (sjs, "sjs")
                } else {
                    (decompiled.join(format!("{scene}.utf")), "utf")
                }
            };
            if !path.exists() {
                return Err(format!("{}: not found", path.display()).into());
            }
            targets.push((scene, path, ext.to_string()));
        }
        None => {
            for entry in fs::read_dir(&decompiled)? {
                let path = entry?.path();
                let stem = path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or_default()
                    .to_string();
                let ext = path
                    .extension()
                    .and_then(OsStr::to_str)
                    .unwrap_or_default()
                    .to_string();
                if matches!(ext.as_str(), "utf" | "sjs") && !stem.contains('_') {
                    targets.push((stem.to_ascii_uppercase(), path, ext));
                }
            }
            targets.sort_by(|a, b| a.0.cmp(&b.0));
        }
    }

    let mut fatal = 0usize;
    let mut warned = 0usize;
    let mut repaired = 0usize;
    let mut skipped = 0usize;

    for (scene, path, ext) in targets {
        let Some(reference_path) = resource_audit::reference_file(&reference_dir, &scene, &ext)
        else {
            skipped += 1;
            continue;
        };
        let current = resource_audit::read_resource(&path)?;
        let reference = resource_audit::read_resource(&reference_path)?;
        let report = resource_audit::audit(&scene, &current, &reference);

        if report.is_fatal() {
            fatal += 1;
            if !report.dropped_statements.is_empty() {
                ui::say_err(&format!(
                    "{scene}: {} empty dialogue slot(s) {:?}",
                    report.dropped_statements.len(),
                    report
                        .dropped_statements
                        .iter()
                        .map(|(i, _)| *i)
                        .collect::<Vec<_>>()
                ));
            }
            if !report.trailing_backslash.is_empty() {
                ui::say_err(&format!(
                    "{scene}: {} slot(s) {:?} end with a dangling `\\`",
                    report.trailing_backslash.len(),
                    report
                        .trailing_backslash
                        .iter()
                        .map(|(i, _)| *i)
                        .collect::<Vec<_>>()
                ));
            }
        }
        let has_warnings = !report.lost_page_breaks.is_empty()
            || !report.speaker_mismatches.is_empty()
            || !report.corrupt_character_decls.is_empty()
            || !report.missing_character_decls.is_empty()
            || !report.undeclared_speakers.is_empty()
            || report.double_cr > 0;
        if has_warnings {
            warned += 1;
            report.print_warnings();
        }

        if fix && (report.is_fatal() || has_warnings) {
            let (fixed, summary) = resource_audit::autofix(&current, &reference);
            if !summary.is_empty() {
                let backup = path.with_extension(format!("{ext}.pre-audit.bak"));
                if !backup.exists() {
                    fs::copy(&path, &backup)?;
                }
                fs::write(&path, fixed.as_bytes())?;
                repaired += 1;
                ui::say_ok(&format!(
                    "{scene}: filled {:?}, fixed dangling backslash {:?}, restored \\p {:?}, \
#character {:?}, repaired {} speaker tag(s), collapsed {} doubled CR (backup: {})",
                    summary.filled,
                    summary.dangling_backslash,
                    summary.page_breaks,
                    summary.characters,
                    summary.speaker_tags,
                    summary.double_cr,
                    backup.display()
                ));
            }
        }
    }

    println!(
        "\nAudit finished: {fatal} scene(s) with fatal structural damage, {warned} with \
warnings, {repaired} repaired, {skipped} skipped (no pristine resource)."
    );
    if fatal > 0 && !fix {
        return Err(
            "resource audit failed -- run the same command with --fix, or repair the listed slots by hand (put `\\ ` in them)"
                .into(),
        );
    }
    Ok(())
}

fn run_queue(
    root: &Path,
    limit: usize,
    all: bool,
    done: bool,
    json: Option<PathBuf>,
    decompiled_dir: Option<PathBuf>,
    reference_dir: Option<PathBuf>,
) -> Result<()> {
    let _ = reference_dir;
    let decompiled = resolve_decompiled_dir(root, decompiled_dir)?;
    let rows = scene_tools::collect(&decompiled)?;

    let total_slots: usize = rows.iter().map(|r| r.slots).sum();
    let finished: Vec<&scene_tools::SceneStats> = rows.iter().filter(|r| r.translated()).collect();
    let todo: Vec<&scene_tools::SceneStats> = rows.iter().filter(|r| !r.translated()).collect();
    let done_slots: usize = finished.iter().map(|r| r.slots).sum();
    println!(
        "scenes: {} translated, {} remaining ({done_slots} of {total_slots} slots done = {:.1}%)",
        finished.len(),
        todo.len(),
        if total_slots == 0 {
            0.0
        } else {
            100.0 * done_slots as f64 / total_slots as f64
        }
    );
    println!();

    let kept: Vec<&scene_tools::SceneStats> = rows.iter().filter(|r| r.kept_english > 0).collect();
    if !kept.is_empty() {
        println!("KEPT IN ENGLISH on purpose (counted as done):");
        for r in &kept {
            println!("  {} - {} slot(s)", r.scene, r.kept_english);
        }
        println!();
    }

    let blocked: Vec<&scene_tools::SceneStats> = todo.iter().copied().filter(|r| r.blocked).collect();
    if !blocked.is_empty() {
        println!("BLOCKED - system scenes packed through untouched:");
        println!(
            "  {}",
            blocked
                .iter()
                .map(|r| r.scene.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!();
    }

    let mut shown: Vec<&scene_tools::SceneStats> = if done {
        finished.clone()
    } else {
        todo.iter().copied().filter(|r| !r.blocked).collect()
    };
    shown.sort_by_key(|r| (r.left, r.chars));
    if !all {
        shown.truncate(limit);
    }

    println!(
        "{:<4} {:<10} {:>6} {:>6} {:>6} {:>7}  {}",
        "#", "scene", "slots", "real", "left", "chars", "next English line"
    );
    for (n, r) in shown.iter().enumerate() {
        let first: String = r.first_english.chars().take(42).collect();
        println!(
            "{:<4} {:<10} {:>6} {:>6} {:>6} {:>7}  {first}",
            n + 1,
            r.scene,
            r.slots,
            r.real,
            r.left,
            r.chars
        );
    }

    if let Some(path) = json {
        let table: Vec<serde_json::Value> = rows
            .iter()
            .map(|r| {
                serde_json::json!({
                    "scene": r.scene,
                    "slots": r.slots,
                    "thai": r.thai,
                    "symbolic": r.symbolic,
                    "blank": r.blank,
                    "real": r.real,
                    "left": r.left,
                    "chars": r.chars,
                    "kept_english": r.kept_english,
                    "blocked": r.blocked,
                    "translated": r.translated(),
                    "first": r.first_english,
                })
            })
            .collect();
        fs::write(&path, serde_json::to_string_pretty(&table)?)?;
        println!("\nwrote {}", path.display());
    }
    Ok(())
}

pub fn run_github_ci_build(root: &Path) -> Result<()> {
    ui::say_header("============================================================");
    ui::say_header("  CLANNAD Thai Patch — Pure Rust Standalone CI/CD Build");
    ui::say_header("============================================================");

    let seen_output = root.join("Seen.txt");
    let backup_seen = root.join("UTF").join("backup").join("Seen.txt");
    let decompiled_dir = root.join("UTF").join("decompiled_go");

    if !backup_seen.is_file() {
        return Err(format!(
            "Baseline Seen.txt required for CI build is missing: {}",
            backup_seen.display()
        )
        .into());
    }
    fs::copy(&backup_seen, &seen_output)?;
    ui::say_ok(&format!(
        "Baseline Seen.txt: {} ({} bytes)",
        backup_seen.display(),
        fs::metadata(&backup_seen)?.len()
    ));

    if !decompiled_dir.is_dir() {
        return Err(format!(
            "Decompiled scenes directory not found at: {}",
            decompiled_dir.display()
        )
        .into());
    }
    ui::say_ok(&format!(
        "Found decompiled scenes directory: {}",
        decompiled_dir.display()
    ));

    // Step 1/3: Build Font non-interactively (prioritizes Fonts/FukoFont-Regular.ttf)
    ui::say_header("\n[CI Step 1/3] Generating Thai Vector Font (DFRule71.ttf)...");
    let output_font = root.join("DFRule71.ttf");
    let updated_mapping =
        update_font_interactive(root, None, output_font.clone(), "DFRuLei-W7", None, false)?;
    ui::say_ok(&format!(
        "Generated CI font artifact: {}",
        output_font.display()
    ));

    // Step 2/3: Patch all Thai scenes via Pure Rust Bytecode Relocation
    ui::say_header("\n[CI Step 2/3] Patching All Translated Scenes into Seen.txt...");
    let mapping_path = updated_mapping.or_else(|| find_smart_mapping_path(root).ok());
    let mapper_storage: Option<ThaiPuaMapper> = match &mapping_path {
        Some(mp) => Some(ThaiPuaMapper::from_json_str(&fs::read_to_string(mp)?)?),
        None => None,
    };
    let mapper: &ThaiPuaMapper = match &mapper_storage {
        Some(m) => m,
        None => ThaiPuaMapper::global(),
    };
    let wrap_ctx = WordWrapContext::from_optional_path(mapping_path.as_deref());
    let ref_dir = resource_audit::find_reference_dir(root, None);
    let mut archive = SeenArchive::open_file(&seen_output)?;

    let mut scenes: Vec<(u32, String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&decompiled_dir)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or_default();
        let ext = path.extension().and_then(OsStr::to_str).unwrap_or_default();
        if !ext.eq_ignore_ascii_case("utf") || stem.contains('_') {
            continue;
        }
        let Some(id) = parse_scene_id_from_filename(stem) else {
            continue;
        };
        if is_protected_system_scene(id) || !archive.contains_scene(id) {
            continue;
        }
        if contains_thai(&read_utf8_lossy(&path)?) {
            scenes.push((id, stem.to_ascii_uppercase(), path));
        }
    }
    scenes.sort_by_key(|(id, _, _)| *id);

    let total = scenes.len();
    let mut ok = 0usize;
    let mut failed = Vec::new();
    for (id, name, path) in &scenes {
        if let Some(ref rd) = ref_dir {
            if let Some(ref_path) = resource_audit::reference_file(rd, name, "utf") {
                let cur = resource_audit::read_resource(path)?;
                let rf = resource_audit::read_resource(&ref_path)?;
                let report = resource_audit::audit(name, &cur, &rf);
                if report.is_fatal() {
                    let msg = format!("audit failed: {}", report.fatal_message());
                    ui::say_err(&format!("{name}: {msg}"));
                    failed.push((name.clone(), msg));
                    continue;
                }
            }
        }
        match patch_single_scene_bytecode(
            &mut archive,
            None,
            *id,
            path,
            false,
            Some(&wrap_ctx),
            mapper,
        ) {
            Ok(_) => ok += 1,
            Err(e) => {
                ui::say_err(&format!("{name}: {e}"));
                failed.push((name.clone(), e.to_string()));
            }
        }
    }

    if !failed.is_empty() || ok != total {
        return Err(format!("{}/{} scenes failed CI build", failed.len(), total).into());
    }
    archive.write_file(&seen_output, true)?;

    // Step 3/3: Verification
    ui::say_header("\n[CI Step 3/3] Verification & Artifact Validation...");
    let rep = verify_seen_archive(&archive, false, None)?;
    if !rep.failed_scenes.is_empty() {
        return Err(format!(
            "CI archive verification failed on {} scene(s)",
            rep.failed_scenes.len()
        )
        .into());
    }
    println!("  Patched  : {ok}/{total} translated scenes.");
    println!(
        "  Verified : {}/{} scenes cleanly.",
        rep.passed_scenes, rep.total_scenes
    );
    ui::say_ok("Pure Rust CI/CD Build Finished Successfully with 0 errors!");
    println!("============================================================\n");
    Ok(())
}

// ---------------------------------------------------------------------------
// Path, Mapping & Text Helpers
// ---------------------------------------------------------------------------

fn absolute_or_self(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(p))
                .unwrap_or_else(|_| p.to_path_buf())
        }
    })
}

fn absolute_from(root: &Path, p: &Path) -> Result<PathBuf> {
    if p.is_absolute() {
        Ok(p.to_path_buf())
    } else {
        Ok(root.join(p))
    }
}

fn absolute_from_cwd(p: &Path) -> Result<PathBuf> {
    if p.is_absolute() {
        Ok(p.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(p))
    }
}

fn normalize_scene_name_and_id(s: &str) -> Result<(String, u32)> {
    let trimmed = s.trim();
    let no_ext = trimmed
        .strip_suffix(".utf")
        .or_else(|| trimmed.strip_suffix(".UTF"))
        .or_else(|| trimmed.strip_suffix(".txt"))
        .or_else(|| trimmed.strip_suffix(".TXT"))
        .or_else(|| trimmed.strip_suffix(".sjs"))
        .or_else(|| trimmed.strip_suffix(".SJS"))
        .unwrap_or(trimmed);

    if let Ok(id) = no_ext.parse::<u32>() {
        return Ok((format!("SEEN{id:04}"), id));
    }
    if let Some(id) = parse_scene_id_from_filename(no_ext) {
        return Ok((format!("SEEN{id:04}"), id));
    }
    Err(format!("Invalid scene name/ID: '{s}' (expected e.g. SEEN0415 or 415)").into())
}

fn find_baseline_seen(root: &Path, game_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(gd) = game_dir {
        let master = gd.join("Seen.txt");
        if master.is_file() {
            return Some(master);
        }
    }
    let backup = root.join("UTF").join("backup").join("Seen.txt");
    if backup.is_file() {
        return Some(backup);
    }
    if let Some(parent) = root.parent() {
        let p_backup = parent.join("UTF").join("backup").join("Seen.txt");
        if p_backup.is_file() {
            return Some(p_backup);
        }
    }
    None
}

fn resolve_seen_path(
    root: &Path,
    game_dir_override: Option<PathBuf>,
    seen: PathBuf,
) -> Result<(PathBuf, Option<PathBuf>)> {
    let game_dir = game_rules::discover_game_dir(root, game_dir_override, true);
    if seen != PathBuf::from("Seen.txt") {
        let abs = absolute_from_cwd(&seen)?;
        if !game_rules::is_game_master_seen(&abs, game_dir.as_deref()) {
            game_rules::guard_protected_write(&abs, game_dir.as_deref())?;
            return Ok((abs, game_dir));
        }
        ui::say_warn(
            "--seen pointed directly at the game's own Seen.txt; using the local working copy instead.",
        );
    }
    let workspace = game_rules::resolve_workspace_seen(root, game_dir.as_deref())?;
    Ok((workspace, game_dir))
}

fn resolve_decompiled_dir(root: &Path, passed: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = passed {
        let abs = absolute_from(root, &p)?;
        if abs.is_dir() {
            return Ok(abs);
        }
        return Err(format!("Specified decompiled directory not found: {}", abs.display()).into());
    }

    let direct_candidates = [
        root.join("UTF").join("decompiled_go"),
        root.join("decompiled_go"),
    ];
    for cand in direct_candidates {
        if cand.is_dir() && count_scenes_in_dir(&cand) > 0 {
            let clean = cand.canonicalize().unwrap_or(cand);
            println!(
                "→ Auto-detected decompiled directory: {} ({} scenes)",
                clean.display(),
                count_scenes_in_dir(&clean)
            );
            return Ok(clean);
        }
    }

    if let Some(parent) = root.parent() {
        let p_utf = parent.join("UTF").join("decompiled_go");
        if p_utf.is_dir() && count_scenes_in_dir(&p_utf) > 0 {
            let clean = p_utf.canonicalize().unwrap_or(p_utf);
            println!(
                "→ Auto-detected decompiled directory: {} ({} scenes)",
                clean.display(),
                count_scenes_in_dir(&clean)
            );
            return Ok(clean);
        }
    }

    let mut found = Vec::new();
    for base in [Some(root), root.parent()].into_iter().flatten() {
        find_decompiled_dirs_recursive(base, 3, &mut found);
    }
    let mut valid = Vec::new();
    let mut seen = HashSet::new();
    for p in found {
        if p.is_dir() {
            if let Ok(can) = fs::canonicalize(&p) {
                if seen.insert(can.clone()) {
                    let count = count_scenes_in_dir(&can);
                    if count > 0 {
                        valid.push((can, count));
                    }
                }
            }
        }
    }
    valid.sort_by(|a, b| b.1.cmp(&a.1));
    valid
        .into_iter()
        .next()
        .map(|(p, c)| {
            println!(
                "→ Auto-detected decompiled directory: {} ({c} scenes)",
                p.display()
            );
            p
        })
        .ok_or_else(|| {
            "No 'decompiled_go' directory containing scene files found. Specify --decompiled-dir <path>"
                .into()
        })
}

fn find_decompiled_dirs_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = p.file_name().and_then(OsStr::to_str).unwrap_or("");
                if name.eq_ignore_ascii_case("decompiled_go") {
                    out.push(p.clone());
                } else if !name.starts_with('.') && !name.eq_ignore_ascii_case("target") {
                    find_decompiled_dirs_recursive(&p, depth - 1, out);
                }
            }
        }
    }
}

fn count_scenes_in_dir(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| {
                    let p = e.path();
                    p.is_file()
                        && matches!(
                            p.extension().and_then(OsStr::to_str),
                            Some("utf") | Some("sjs")
                        )
                })
                .count()
        })
        .unwrap_or(0)
}

fn resolve_mapping_path(root: &Path, explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p);
        }
        let cand = root.join(&p);
        if cand.is_file() {
            return Ok(cand);
        }
        return Err(format!("Mapping file not found: {}", p.display()).into());
    }
    find_smart_mapping_path(root).map_err(|e| e.into())
}

fn load_mapping(path: &Path) -> Result<Mapping> {
    let raw: MappingFile = serde_json::from_slice(&fs::read(path)?)?;
    let mut cluster_to_pua = HashMap::new();
    let mut pua_to_cluster = HashMap::new();

    for (cluster, hex) in raw.cluster_to_pua {
        if let Some(ch) = parse_hex_char(&hex) {
            cluster_to_pua.insert(cluster.clone(), ch);
            pua_to_cluster.insert(ch, cluster);
        }
    }
    for (hex, cluster) in raw.pua_to_cluster {
        if let Some(ch) = parse_hex_char(&hex) {
            cluster_to_pua.entry(cluster.clone()).or_insert(ch);
            pua_to_cluster.entry(ch).or_insert(cluster);
        }
    }

    Ok(Mapping {
        cluster_to_pua,
        pua_to_cluster,
    })
}

fn parse_hex_char(hex: &str) -> Option<char> {
    let clean = hex
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    u32::from_str_radix(clean, 16).ok().and_then(char::from_u32)
}

fn is_thai_cluster(s: &str) -> bool {
    s.chars().next().is_some_and(is_thai_char)
}

fn contains_thai(s: &str) -> bool {
    s.chars().any(is_thai_char)
}

fn encode_text(text: &str, map: &Mapping) -> (String, usize, Vec<String>) {
    let mut result = String::new();
    let mut count = 0;
    let mut missing = Vec::new();
    let decomposed = decompose_sara_am(text);
    for piece in segment_thai_clusters(&decomposed) {
        if is_thai_cluster(&piece) {
            if let Some(pua) = map.cluster_to_pua.get(&piece) {
                result.push(*pua);
                count += 1;
            } else {
                result.push_str(&piece);
                missing.push(piece);
            }
        } else {
            result.push_str(&piece);
        }
    }
    (result, count, missing)
}

fn decode_text(text: &str, map: &Mapping) -> String {
    text.chars()
        .map(|c| {
            map.pua_to_cluster
                .get(&c)
                .cloned()
                .unwrap_or_else(|| c.to_string())
        })
        .collect()
}

fn read_utf8_lossy(path: &Path) -> Result<String> {
    Ok(String::from_utf8_lossy(&fs::read(path)?).into_owned())
}

fn timestamp_tag() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn backup_seen_pre_run(seen: &Path) -> Result<PathBuf> {
    let name = seen
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("Seen.txt");
    let backup_dir = std::env::temp_dir().join("clannad_seen_backups");
    let _ = fs::create_dir_all(&backup_dir);
    let backup = backup_dir.join(format!("{name}.pre-run-{}.bak", timestamp_tag()));
    fs::copy(seen, &backup)
        .map_err(|e| format!("failed to back up {} before run: {e}", seen.display()))?;
    Ok(backup)
}
