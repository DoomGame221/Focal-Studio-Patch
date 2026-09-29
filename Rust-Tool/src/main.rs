pub mod font_patcher;
pub mod game_rules;
pub mod interactive;
pub mod rlbabel_codegen;
pub mod resource_audit;
pub mod scene_tools;
pub mod ttf_builder;
pub mod ttf_glyph_composer;
pub mod ui;

use clap::{Parser, Subcommand};
use encoding_rs::SHIFT_JIS;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Scenes whose genuine bytecode is packed through untouched, because letting
/// `rlc` rebuild them produces something the VM (or the disassembler) cannot
/// read. Thai written into their `.utf` has no effect until the cause is fixed.
///
/// `SEEN0423` was on this list for one day, 2026-09-29, until the cause was
/// found and fixed in rlc: select option text was emitted unquoted, so the
/// gaiji our byte-patcher writes into it afterwards desynced the block. See
/// `emitSelectText` in rlc/pkg/codegen/codegen.go.
///
/// This list used to be written out three times -- in `compile-all`, in
/// `compile_scene` and in the `--github` build -- and adding a scene to one of
/// them silently did nothing, which is exactly what happened when SEEN0423 was
/// first blocked. Keep it in step with `scene_tools::BLOCKED`.
pub(crate) const PRESERVE_GENUINE_BYTECODE: [&str; 7] = [
    "SEEN0001", "SEEN9032", "SEEN9033", "SEEN9034", "SEEN9075", "SEEN9820",
    "SEEN9999",
];

#[derive(Parser)]
#[command(name = "clannad-thai-tool")]
#[command(about = "Standalone CLANNAD Thai script compiler & rlbabel VWF toolchain")]
struct Cli {
    /// Folder containing UTF/decompiled_go, thai_pua_mapping.json, and rldev-tools.
    #[arg(long, default_value = ".")]
    root: PathBuf,
    /// Folder that directly contains the game's own Seen.txt (e.g. the
    /// Steam CLANNAD install folder). Only needed once - the tool
    /// remembers it afterwards. The file at <game-dir>/Seen.txt is treated
    /// as a read-only template; the tool never writes to it.
    #[arg(long)]
    game_dir: Option<PathBuf>,
    /// Run automated GitHub Actions CI/CD build (verifies local assets, builds font & Seen.txt non-interactively).
    #[arg(long)]
    github: bool,
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Compile a Thai .sjs/.utf scene, byte-patch Gaiji, then add it to Seen.txt.
    Compile {
        scene: String,
        #[arg(long, default_value = "Seen.txt")]
        seen: PathBuf,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
        #[arg(long)]
        compiler: Option<PathBuf>,
        #[arg(long)]
        kprl: Option<PathBuf>,
        #[arg(long)]
        kfn: Option<PathBuf>,
        #[arg(long)]
        mapping: Option<PathBuf>,
        /// Folder with the pristine .utf/.sjs resources disassembled from the
        /// game (default: auto-detect UTF-Original/). Used to refuse a build
        /// whose dialogue slots no longer line up with the script.
        #[arg(long)]
        reference_dir: Option<PathBuf>,
        /// Compile even when the resource audit finds structural damage.
        /// Only for debugging -- the resulting scene can soft-lock the game.
        #[arg(long)]
        skip_audit: bool,
    },
    /// Compile every .sjs/.utf file which contains Thai dialogue.
    CompileAll {
        #[arg(long, default_value = "Seen.txt")]
        seen: PathBuf,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
        #[arg(long)]
        compiler: Option<PathBuf>,
        #[arg(long)]
        kprl: Option<PathBuf>,
        #[arg(long)]
        kfn: Option<PathBuf>,
        #[arg(long)]
        mapping: Option<PathBuf>,
        /// Folder with the pristine .utf/.sjs resources (default: auto-detect
        /// UTF-Original/).
        #[arg(long)]
        reference_dir: Option<PathBuf>,
        /// Compile even when the resource audit finds structural damage.
        #[arg(long)]
        skip_audit: bool,
    },
    /// Check translated .utf resources against the pristine ones and report
    /// (or repair) anything that would corrupt the compiled bytecode.
    Audit {
        /// Scene to check, e.g. SEEN6416. Omit to check every scene.
        scene: Option<String>,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
        /// Folder with the pristine resources (default: auto-detect UTF-Original/).
        #[arg(long)]
        reference_dir: Option<PathBuf>,
        /// Rewrite the files in place: refill empty dialogue slots with `\ `,
        /// restore lost `\p` page breaks, repair #character names that cannot
        /// round-trip through CP932, and normalise `\r\r\n` endings.
        #[arg(long)]
        fix: bool,
    },
    /// Compile a Thai scene using rlbabel VWF bytecode macros/subroutines.
    RlbabelCompile {
        scene: String,
        #[arg(long, default_value = "Seen.txt")]
        seen: PathBuf,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
        #[arg(long)]
        compiler: Option<PathBuf>,
        #[arg(long)]
        kprl: Option<PathBuf>,
        #[arg(long)]
        kfn: Option<PathBuf>,
        #[arg(long)]
        dict: Option<PathBuf>,
        #[arg(long, default_value = "\u{200B}")]
        break_delim: String,
    },
    /// Compile all Thai scenes using rlbabel VWF bytecode macros.
    RlbabelCompileAll {
        #[arg(long, default_value = "Seen.txt")]
        seen: PathBuf,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
        #[arg(long)]
        compiler: Option<PathBuf>,
        #[arg(long)]
        kprl: Option<PathBuf>,
        #[arg(long)]
        kfn: Option<PathBuf>,
        #[arg(long)]
        dict: Option<PathBuf>,
        #[arg(long, default_value = "\u{200B}")]
        break_delim: String,
    },
    /// Transform Thai dialogue in a .utf resource file with rlbabel dictionary segmentation.
    RlbabelTransform {
        input: PathBuf,
        output: PathBuf,
        #[arg(long)]
        dict: Option<PathBuf>,
        #[arg(long, default_value = "\u{200B}")]
        break_delim: String,
    },
    /// Pre-segment a Thai text file using the Trie dictionary.
    RlbabelSegment {
        input: PathBuf,
        output: Option<PathBuf>,
        #[arg(long)]
        dict: Option<PathBuf>,
        #[arg(long, default_value = "|")]
        delimiter: String,
    },
    /// Convert UTF-8 Thai text to the PUA representation in the mapping.
    Encode {
        input: PathBuf,
        output: PathBuf,
        #[arg(long)]
        mapping: Option<PathBuf>,
    },
    /// Convert PUA text back to Thai and print it as UTF-8.
    Decode {
        input: PathBuf,
        #[arg(long)]
        mapping: Option<PathBuf>,
    },
    /// Report Thai clusters that do not exist in the mapping. `input` may be
    /// a single .utf/.sjs file OR a directory (e.g. UTF/decompiled_go), in
    /// which case every Thai-containing .utf/.sjs scene in it is scanned.
    Stats {
        input: PathBuf,
        #[arg(long)]
        mapping: Option<PathBuf>,
        /// Automatically assign new PUA codepoints for every missing cluster
        /// found and write them back into the mapping JSON (glyphs for the
        /// new codepoints still need to be built separately, e.g. with
        /// `update-font`). A backup of the mapping file is made first.
        #[arg(long)]
        fix: bool,
    },
    /// Regenerate a scene's .org from the baseline container with `kprl -d -g`
    /// so it carries `#line` directives.
    ///
    /// Without them rlc auto-numbers the `0a <u16>` line markers from the
    /// physical .org line, the VM's line counter desyncs, and the scene either
    /// freezes at a choice or prints a lone `i`. `compile` refuses to build a
    /// scene whose .org has no `#line`, and this is the fix it points at.
    ///
    /// Dry run by default; pass --apply to replace the files.
    RegenOrg {
        /// Scenes to regenerate, e.g. SEEN1421 SEEN1504.
        #[arg(required = true)]
        scenes: Vec<String>,
        /// Actually replace the .org files (a .bak copy is made first).
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
    },
    /// List the untranslated scenes, smallest first, ranked by how many
    /// dialogue slots still need a translator.
    ///
    /// Slots holding only a variable, only punctuation or nothing at all are
    /// counted separately: a scene can look big and be almost entirely engine
    /// furniture. `SEEN9801` is 46 slots of which only 12 ever needed a
    /// translator.
    Queue {
        /// How many scenes to list.
        #[arg(long, default_value_t = 40)]
        limit: usize,
        /// List every untranslated scene.
        #[arg(long)]
        all: bool,
        /// List the finished scenes instead.
        #[arg(long)]
        done: bool,
        /// Also write the full table as JSON.
        #[arg(long)]
        json: Option<PathBuf>,
        #[arg(long)]
        decompiled_dir: Option<PathBuf>,
        #[arg(long)]
        reference_dir: Option<PathBuf>,
    },
    /// Validate mapping structure and Thai -> PUA -> Thai round trips.
    Test {
        #[arg(long)]
        mapping: Option<PathBuf>,
    },
    /// Verify a mapping file and show its metadata.  It never changes the file.
    MappingInfo {
        #[arg(long)]
        mapping: Option<PathBuf>,
    },
    /// Patch Thai glyphs into the game's base font (migmix-1m-regular.ttf / DFRule71.ttf) with HarfBuzz shaping.
    #[command(alias = "patch-font")]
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
    /// Print the file-handling rules the tool enforces (what it will/won't
    /// touch in the game folder, and where generated files go).
    Rules,
    /// Run automated GitHub Actions CI/CD build (verifies local assets, builds font & Seen.txt non-interactively).
    Github,
}

#[derive(Deserialize)]
struct MappingFile {
    #[serde(default)]
    meta: serde_json::Value,
    cluster_to_pua: HashMap<String, String>,
    #[serde(default)]
    pua_to_cluster: HashMap<String, String>,
}

#[derive(Clone)]
struct Mapping {
    cluster_to_pua: HashMap<String, char>,
    pua_to_cluster: HashMap<char, String>,
}

#[derive(Clone)]
struct CompileOptions {
    root: PathBuf,
    /// Directory holding the pristine resources disassembled from the game
    /// (`UTF-Original/`). Used to catch translated files whose structure no
    /// longer matches the script -- see `resource_audit`.
    reference_dir: Option<PathBuf>,
    /// Escape hatch for `--skip-audit`. Off by default: the audit is what
    /// stops a SEEN6416-style soft-lock from being shipped.
    skip_audit: bool,
    decompiled: PathBuf,
    compiler: PathBuf,
    kprl: PathBuf,
    kfn: PathBuf,
    seen: PathBuf,
    mapping: Mapping,
    mapping_path: PathBuf,
    game_dir: Option<PathBuf>,
    /// `Gameexe.ini` passed to `rlc -i` so it recognises the `#NAMAE` table
    /// and encodes `\{Name}` speaker tags as bare CP932 keys instead of the
    /// quoted fallback that leaks `"` bytes and soft-locks the VM.
    gameexe: Option<PathBuf>,
}

fn main() {
    ui::init();
    // Double-clicking the .exe from Explorer launches it with no arguments
    // at all. Fall into a menu-driven interactive mode in that case instead
    // of clap immediately erroring "missing subcommand" and the console
    // window flashing shut before anyone can read it.
    let launched_with_no_args = std::env::args().len() <= 1;
    let result = if launched_with_no_args {
        interactive::run_menu()
    } else {
        run()
    };
    if let Err(e) = &result {
        ui::say_err(&e.to_string());
    }
    if launched_with_no_args {
        interactive::pause_before_exit();
    }
    if result.is_err() {
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    execute(cli)
}

/// Runs a fully-populated `Cli` value. Shared by both the normal clap
/// entry point and the interactive double-click menu, so every command
/// behaves identically no matter how it was invoked.
/// Prints where this run is actually operating, so the file-handling rules
/// (never touching the game's master Seen.txt, mapping routing, etc.) are
/// visible in normal output rather than only implicit in behavior.
fn print_workspace_summary(opt: &CompileOptions) {
    match &opt.game_dir {
        Some(gd) => {
            ui::say_info(&format!("Game folder (read-only template source): {}", gd.display()));
        }
        None => {
            ui::say_warn("No game folder configured; working entirely within the local workspace.");
        }
    }
    ui::say_info(&format!("Working copy in use : {}", opt.seen.display()));
    ui::say_info(&format!("Mapping in use       : {}", opt.mapping_path.display()));
}

fn execute(cli: Cli) -> Result<()> {
    let root = absolute(&cli.root)?;
    let cli_game_dir = cli.game_dir.clone();

    if cli.github {
        return run_github_ci_build(&root);
    }

    let command = match cli.command {
        Some(cmd) => cmd,
        None => return interactive::run_menu(),
    };

    match command {
        Commands::Github => {
            return run_github_ci_build(&root);
        }
        Commands::Compile {
            scene,
            seen,
            decompiled_dir,
            compiler,
            kprl,
            kfn,
            mapping,
            reference_dir,
            skip_audit,
        } => {
            let options = compile_options(root, cli_game_dir.clone(), seen, decompiled_dir, compiler, kprl, kfn, mapping, reference_dir, skip_audit)?;
            print_workspace_summary(&options);
            let reference = ensure_reference_baseline(&options.seen, options.game_dir.as_deref())?;
            let pre_run_backup = backup_seen_pre_run(&options.seen)?;
            ui::say_ok(&format!("Pre-run backup: {}", pre_run_backup.display()));

            let mut failed: Vec<(String, String)> = Vec::new();
            let mut ok = 1;
            if let Err(e) = compile_scene(&options, &scene) {
                ok = 0;
                failed.push((scene.clone(), e.to_string()));
            }

            let verification = verify_against_reference(&options.kprl, &options.seen, &reference);
            let critical = print_seen_run_summary(
                "compile",
                1,
                ok,
                &failed,
                &pre_run_backup,
                &verification,
            );
            if critical || ok == 0 {
                return Err(format!(
                    "compile finished but failed verification -- Seen.txt was NOT confirmed \
                     safe to ship. Restore from {} if needed.",
                    pre_run_backup.display()
                )
                .into());
            }
        }
        Commands::CompileAll {
            seen,
            decompiled_dir,
            compiler,
            kprl,
            kfn,
            mapping,
            reference_dir,
            skip_audit,
        } => {
            let options =
                compile_options(root.clone(), cli_game_dir.clone(), seen, decompiled_dir, compiler, kprl, kfn, mapping.clone(), reference_dir, skip_audit)?;
            print_workspace_summary(&options);

            // RULE 10: Reset base Seen.txt from clean master template to eliminate any cumulative errors
            let _ = game_rules::reset_workspace_seen_from_master(&root, options.game_dir.as_deref());

            // RULE 4/5: Sync mapping to game root
            let _ = game_rules::sync_mapping_to_game_root(&options.mapping_path, options.game_dir.as_deref());

            let reference = ensure_reference_baseline(&options.seen, options.game_dir.as_deref())?;
            let pre_run_backup = backup_seen_pre_run(&options.seen)?;
            ui::say_ok(&format!("Pre-run backup saved to safe temp directory: {}", pre_run_backup.display()));

            let mut scenes = Vec::new();
            // SEEN0423 joined this list on 2026-09-29 for a different reason
            // than the rest: recompiling it produces a `select()` block the
            // disassembler cannot read back ("readSelect/close: expected '}'
            // (0x7d), got 0x20"), and only 261 of the genuine 1,902 line
            // markers survive. **It fails identically when compiled from the
            // pristine English**, so it is an rlc round-trip defect in this
            // scene, not a translation problem -- its Thai is finished and
            // waiting in the .utf for whenever the compiler is fixed.
            let system_subroutines = PRESERVE_GENUINE_BYTECODE;
            for entry in fs::read_dir(&options.decompiled)? {
                let path = entry?.path();
                let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or_default();
                let stem_upper = stem.to_ascii_uppercase();
                if matches!(
                    path.extension().and_then(OsStr::to_str),
                    Some("sjs") | Some("utf")
                ) && !stem.contains('_')
                    && !system_subroutines.contains(&stem_upper.as_str())
                    && contains_thai(&read_utf8_lossy(&path)?)
                {
                    scenes.push(stem.to_string());
                }
            }
            scenes.sort();
            scenes.dedup();
            let total = scenes.len();
            let mut ok = 0;
            let mut failed: Vec<(String, String)> = Vec::new();
            for scene in scenes {
                match compile_scene(&options, &scene) {
                    Ok(()) => ok += 1,
                    Err(e) => {
                        eprintln!("{scene}: {e}");
                        failed.push((scene, e.to_string()));
                    }
                }
            }
            println!("Completed {ok}/{total} scenes.");

            // RULE: verify the packed Seen.txt's scene index against the
            // pristine baseline and always print a summary of what changed.
            let verification = verify_against_reference(&options.kprl, &options.seen, &reference);
            let critical = print_seen_run_summary(
                "compile-all",
                total,
                ok,
                &failed,
                &pre_run_backup,
                &verification,
            );
            if critical {
                return Err(format!(
                    "compile-all finished but failed verification -- Seen.txt was NOT confirmed \
                     safe to ship. Restore from {} if needed.",
                    pre_run_backup.display()
                )
                .into());
            }
        }
        Commands::Audit {
            scene,
            decompiled_dir,
            reference_dir,
            fix,
        } => {
            return run_resource_audit(&root, scene, decompiled_dir, reference_dir, fix);
        }
        Commands::RlbabelCompile {
            scene,
            seen,
            decompiled_dir,
            compiler,
            kprl,
            kfn,
            dict,
            break_delim,
        } => {
            let opt = rlbabel_compile_options(
                root,
                cli_game_dir.clone(),
                seen,
                decompiled_dir,
                compiler,
                kprl,
                kfn,
                dict,
                break_delim,
            )?;
            let scene_compiler = rlbabel_codegen::RlBabelSceneCompiler::new(opt);
            let report = scene_compiler.compile_scene(&scene)?;
            println!(
                "OK: rlbabel compiled {} ({} dialogue lines transformed) -> {}",
                report.scene,
                report.dialogue_lines_transformed,
                report.binary_path.display()
            );
        }
        Commands::RlbabelCompileAll {
            seen,
            decompiled_dir,
            compiler,
            kprl,
            kfn,
            dict,
            break_delim,
        } => {
            let opt = rlbabel_compile_options(
                root,
                cli_game_dir.clone(),
                seen,
                decompiled_dir,
                compiler,
                kprl,
                kfn,
                dict,
                break_delim,
            )?;
            let reference = ensure_reference_baseline(&opt.seen, cli_game_dir.as_deref())?;
            let pre_run_backup = backup_seen_pre_run(&opt.seen)?;
            ui::say_ok(&format!("Pre-run backup: {}", pre_run_backup.display()));

            let kprl_path = opt.kprl.clone();
            let seen_path = opt.seen.clone();
            let scene_compiler = rlbabel_codegen::RlBabelSceneCompiler::new(opt);
            let report = scene_compiler.compile_all()?;
            println!(
                "Completed rlbabel compilation: {}/{} scenes succeeded.",
                report.successful_scenes, report.total_scenes
            );
            for (sc, err) in &report.failed_scenes {
                eprintln!("  FAILED {sc}: {err}");
            }

            let verification = verify_against_reference(&kprl_path, &seen_path, &reference);
            let critical = print_seen_run_summary(
                "rlbabel-compile-all",
                report.total_scenes,
                report.successful_scenes,
                &report.failed_scenes,
                &pre_run_backup,
                &verification,
            );
            if critical || !report.failed_scenes.is_empty() {
                return Err(format!(
                    "rlbabel-compile-all finished but failed verification -- Seen.txt was NOT \
                     confirmed safe to ship. Restore from {} if needed.",
                    pre_run_backup.display()
                )
                .into());
            }
        }
        Commands::RlbabelTransform {
            input,
            output,
            dict,
            break_delim,
        } => {
            let mut dictionary = rlbabel_codegen::ThaiDictionary::new_with_builtin_words();
            if let Some(dp) = dict {
                let p = absolute_from(&root, &dp)?;
                dictionary.load_file(&p)?;
            }
            let mut config = rlbabel_codegen::RlBabelCodeGenConfig::default();
            config.break_delimiter = break_delim;
            let codegen = rlbabel_codegen::RlBabelCodeGen::with_config(config, dictionary);
            let content = read_utf8_lossy(&input)?;
            let (transformed, count) = codegen.transform_resource_content(&content);
            fs::write(&output, transformed.as_bytes())?;
            println!(
                "Transformed {count} dialogue lines -> {}",
                output.display()
            );
        }
        Commands::RlbabelSegment {
            input,
            output,
            dict,
            delimiter,
        } => {
            let mut dictionary = rlbabel_codegen::ThaiDictionary::new_with_builtin_words();
            if let Some(dp) = dict {
                let p = absolute_from(&root, &dp)?;
                dictionary.load_file(&p)?;
            }
            let content = read_utf8_lossy(&input)?;
            let segmented = dictionary.insert_break_tokens(&content, &delimiter);
            if let Some(out_path) = output {
                fs::write(&out_path, segmented.as_bytes())?;
                println!("Wrote segmented text to {}", out_path.display());
            } else {
                print!("{segmented}");
                io::stdout().flush()?;
            }
        }
        Commands::Encode {
            input,
            output,
            mapping,
        } => {
            let map = load_mapping(&mapping_path(&root, mapping))?;
            let text = read_utf8_lossy(&input)?;
            let (encoded, count, missing) = encode_text(&text, &map);
            fs::write(output, encoded)?;
            println!("Encoded {count} clusters; {} unmapped.", missing.len());
        }
        Commands::Decode { input, mapping } => {
            let map = load_mapping(&mapping_path(&root, mapping))?;
            print!("{}", decode_text(&read_utf8_lossy(&input)?, &map));
            io::stdout().flush()?;
        }
        Commands::Stats { input, mapping, fix } => {
            let mapping_file_path = mapping_path(&root, mapping);
            let map = load_mapping(&mapping_file_path)?;

            // Gather the set of files to scan: either the single file the
            // user passed, or, if a directory was passed (e.g.
            // UTF/decompiled_go), every Thai-containing .utf/.sjs scene in
            // it -- mirrors the same scene-detection rule CompileAll uses.
            let mut scanned_files: Vec<PathBuf> = Vec::new();
            if input.is_dir() {
                for entry in fs::read_dir(&input)? {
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
                scanned_files.push(input.clone());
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
                for (_, cluster) in segment(&text) {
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

                let mut used_cps: HashSet<u32> = map
                    .cluster_to_pua
                    .values()
                    .map(|c| *c as u32)
                    .collect();
                let mut next_cp = used_cps.iter().max().copied().unwrap_or(0xDFFF) + 1;

                let obj = raw
                    .as_object_mut()
                    .ok_or("mapping JSON root is not an object")?;
                let c2p = obj
                    .entry("cluster_to_pua")
                    .or_insert_with(|| serde_json::json!({}))
                    .as_object_mut()
                    .ok_or("cluster_to_pua is not an object")?
                    .clone();
                let mut c2p = c2p;
                let p2c = obj
                    .entry("pua_to_cluster")
                    .or_insert_with(|| serde_json::json!({}))
                    .as_object_mut()
                    .ok_or("pua_to_cluster is not an object")?
                    .clone();
                let mut p2c = p2c;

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

                // RULE 4: thai_pua_mapping.json is the one file that IS
                // meant to be copied into the game folder root (the
                // dsound.dll proxy reads it there at runtime).
                let game_dir = game_rules::discover_game_dir(&root, cli_game_dir.clone(), true);
                if let Err(e) = game_rules::sync_mapping_to_game_root(&mapping_file_path, game_dir.as_deref()) {
                    ui::say_warn(&format!("mapping updated locally but could not sync to game folder: {e}"));
                }

                println!(
                    "\nFIX: added {} new cluster(s) to {}",
                    added.len(),
                    mapping_file_path.display()
                );
                println!("  (backup of the previous mapping saved to {})", backup_path.display());
                for (cluster, hexval, count) in &added {
                    println!("    {cluster:?} -> {hexval}  (x{count})");
                }
                println!(
                    "  NOTE: these codepoints now exist in the mapping, but the actual glyphs \
                     still need to be drawn into the font (re-run the font builder / update-font \
                     step) before they will render in-game instead of tofu boxes."
                );
            }

            println!("\n===== SUMMARY (stats{}) =====", if fix { " --fix" } else { "" });
            println!("  Files scanned      : {files_scanned}");
            println!("  Unique clusters    : {}", all.len());
            println!("  Missing before run : {}", missing.len());
            println!("  Added this run     : {}", added.len());
            println!(
                "  Still missing      : {}",
                missing.len().saturating_sub(added.len())
            );
        }
        Commands::RegenOrg {
            scenes,
            apply,
            decompiled_dir,
        } => {
            return run_regen_org(&root, scenes, apply, decompiled_dir);
        }
        Commands::Queue {
            limit,
            all,
            done,
            json,
            decompiled_dir,
            reference_dir,
        } => {
            return run_queue(&root, limit, all, done, json, decompiled_dir, reference_dir);
        }
        Commands::Test { mapping } => {
            let map = load_mapping(&mapping_path(&root, mapping))?;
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
            println!(
                "OK: {} clusters round-trip correctly.",
                map.cluster_to_pua.len()
            );
        }
        Commands::MappingInfo { mapping } => {
            let path = mapping_path(&root, mapping);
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
        Commands::UpdateFont {
            font_in,
            font_out,
            font_name,
            thai_font,
            render_scale_x,
            render_scale_y,
            adv_scale,
        } => {
            let game_dir = game_rules::discover_game_dir(&root, cli_game_dir.clone(), true);
            let routed_font_out = if font_out.is_absolute() {
                font_out
            } else if let Some(gd) = &game_dir {
                if let Some(vn) = game_rules::vn_dir_of(gd) {
                    let font_dir = vn.join("Font");
                    let _ = fs::create_dir_all(&font_dir);
                    font_dir.join("DFRule71.ttf")
                } else {
                    root.join("DFRule71.ttf")
                }
            } else {
                root.join("DFRule71.ttf")
            };
            
            // RULE 3/8: never let the patched font land directly in the game root
            game_rules::guard_protected_write(&routed_font_out, game_dir.as_deref())?;

            font_patcher::update_font(
                &root,
                font_in,
                routed_font_out.clone(),
                &font_name,
                thai_font,
                render_scale_x,
                render_scale_y,
                adv_scale,
            )?;
            ui::say_ok(&format!("Patched font written to {}", routed_font_out.display()));
        }
        Commands::Rules => {
            game_rules::print_rules();
        }
    }
    Ok(())
}

/// Resolves the Seen.txt this run should compile into, honoring RULE 2/3
/// (the game's own Seen.txt is a read-only template, never edited
/// directly). Returns `(workspace_seen, game_dir_if_known)`.
fn resolve_seen_path(
    root: &Path,
    game_dir_override: Option<PathBuf>,
    seen: PathBuf,
) -> Result<(PathBuf, Option<PathBuf>)> {
    // Prompting is fine here: every caller of this function is either a
    // console the user is watching (CLI) or the interactive menu.
    let game_dir = game_rules::discover_game_dir(root, game_dir_override, true);

    // If the user explicitly passed a custom path (not the default "Seen.txt")
    if seen != PathBuf::from("Seen.txt") && seen.is_file() {
        let abs = absolute(&seen)?;
        if !game_rules::is_game_master_seen(&abs, game_dir.as_deref()) {
            return Ok((abs, game_dir));
        }
        ui::say_warn(
            "--seen pointed directly at the game's own Seen.txt; using the local working copy \
             instead (the master is a read-only template and is never edited).",
        );
    }

    let workspace = game_rules::resolve_workspace_seen(root, game_dir.as_deref())?;
    Ok((workspace, game_dir))
}

fn rlbabel_compile_options(
    root: PathBuf,
    game_dir_override: Option<PathBuf>,
    seen: PathBuf,
    decompiled: Option<PathBuf>,
    compiler: Option<PathBuf>,
    kprl: Option<PathBuf>,
    kfn: Option<PathBuf>,
    dict: Option<PathBuf>,
    break_delim: String,
) -> Result<rlbabel_codegen::RlBabelCompileOptions> {
    let decompiled = resolve_decompiled_dir(&root, decompiled)?;
    let compiler = tool_path(compiler, &root, &["rlc2026.exe", "rlc.exe"])?;
    let kprl = tool_path(kprl, &root, &["kprl16.exe", "kprl.exe"])?;
    let kfn = tool_path(kfn, &root, &["reallive.kfn"])?;
    let (seen_path, game_dir) = resolve_seen_path(&root, game_dir_override, seen)?;
    let gameexe = game_rules::gameexe_ini_path(&root, game_dir.as_deref());
    let mut dictionary = rlbabel_codegen::ThaiDictionary::new_with_builtin_words();
    if let Some(dp) = dict {
        let p = absolute_from(&root, &dp)?;
        dictionary.load_file(&p)?;
    }
    let mut config = rlbabel_codegen::RlBabelCodeGenConfig::default();
    config.break_delimiter = break_delim;
    let codegen = rlbabel_codegen::RlBabelCodeGen::with_config(config, dictionary);
    Ok(rlbabel_codegen::RlBabelCompileOptions {
        root,
        decompiled,
        compiler,
        kprl,
        kfn,
        seen: seen_path,
        gameexe,
        codegen,
    })
}

fn resolve_decompiled_dir(root: &Path, passed: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = passed {
        let abs = absolute_from(root, &p)?;
        if abs.is_dir() {
            return Ok(abs);
        }
        return Err(format!("Specified decompiled directory not found: {}", abs.display()).into());
    }

    // 1. Direct local candidates in root
    let local_utf = root.join("UTF").join("decompiled_go");
    if local_utf.is_dir() && count_scenes_in_dir(&local_utf) > 0 {
        let clean = local_utf.canonicalize().unwrap_or(local_utf);
        println!("→ Auto-detected decompiled directory: {} ({} scenes)", clean.display(), count_scenes_in_dir(&clean));
        return Ok(clean);
    }
    let local_dec = root.join("decompiled_go");
    if local_dec.is_dir() && count_scenes_in_dir(&local_dec) > 0 {
        let clean = local_dec.canonicalize().unwrap_or(local_dec);
        println!("→ Auto-detected decompiled directory: {} ({} scenes)", clean.display(), count_scenes_in_dir(&clean));
        return Ok(clean);
    }

    // 2. Direct parent candidate if root is Rust-Tool/
    if let Some(parent) = root.parent() {
        let parent_utf = parent.join("UTF").join("decompiled_go");
        if parent_utf.is_dir() && count_scenes_in_dir(&parent_utf) > 0 {
            let clean = parent_utf.canonicalize().unwrap_or(parent_utf);
            println!("→ Auto-detected decompiled directory: {} ({} scenes)", clean.display(), count_scenes_in_dir(&clean));
            return Ok(clean);
        }
    }

    let mut candidate_paths: Vec<PathBuf> = Vec::new();
    for search_root in &[Some(root), root.parent()] {
        if let Some(base) = search_root {
            find_decompiled_dirs_recursive(base, 3, &mut candidate_paths);
        }
    }

    // Deduplicate and filter existing directories containing scenes
    let mut valid_candidates: Vec<(PathBuf, usize)> = Vec::new();
    let mut seen_canonical = std::collections::HashSet::new();

    for p in candidate_paths {
        if p.is_dir() {
            if let Ok(can) = fs::canonicalize(&p) {
                if seen_canonical.insert(can.clone()) {
                    let scene_count = count_scenes_in_dir(&can);
                    if scene_count > 0 {
                        valid_candidates.push((can, scene_count));
                    }
                }
            }
        }
    }

    // Sort by scene count descending
    valid_candidates.sort_by(|a, b| b.1.cmp(&a.1));

    if valid_candidates.is_empty() {
        return Err(
            "No 'decompiled_go' directory containing scene files found. Specify --decompiled-dir <path>"
                .into(),
        );
    }

    let clean_path = |p: &Path| -> String {
        let s = p.display().to_string();
        s.trim_start_matches(r"\\?\").to_string()
    };

    if valid_candidates.len() == 1 {
        let (dir, count) = &valid_candidates[0];
        println!("→ Auto-detected decompiled directory: {} ({} scenes)", clean_path(dir), count);
        return Ok(dir.clone());
    }

    // Multiple candidates found -> Ask the user interactively!
    println!("\nFound {} 'decompiled_go' directories in project:", valid_candidates.len());
    for (i, (dir, count)) in valid_candidates.iter().enumerate() {
        println!("  [{}] {} ({} scenes)", i + 1, clean_path(dir), count);
    }

    print!("\nSelect directory (1-{}) [Enter = 1]: ", valid_candidates.len());
    let _ = io::stdout().flush();

    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_ok() {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            let (chosen, count) = &valid_candidates[0];
            println!("→ Selected default [1]: {} ({} scenes)", clean_path(chosen), count);
            return Ok(chosen.clone());
        }
        if let Ok(choice) = trimmed.parse::<usize>() {
            if choice >= 1 && choice <= valid_candidates.len() {
                let (chosen, count) = &valid_candidates[choice - 1];
                println!("→ Selected [{choice}]: {} ({} scenes)", clean_path(chosen), count);
                return Ok(chosen.clone());
            }
        }
    }

    let (chosen, count) = &valid_candidates[0];
    println!("→ Defaulting to [1]: {} ({} scenes)", clean_path(chosen), count);
    Ok(chosen.clone())
}

fn find_decompiled_dirs_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.eq_ignore_ascii_case("target") || name.starts_with('.') {
                    continue;
                }
                if name.eq_ignore_ascii_case("decompiled_go") {
                    out.push(path);
                } else {
                    find_decompiled_dirs_recursive(&path, depth - 1, out);
                }
            }
        }
    }
}

fn count_scenes_in_dir(dir: &Path) -> usize {
    if let Ok(entries) = fs::read_dir(dir) {
        entries
            .flatten()
            .filter(|e| {
                let p = e.path();
                if let Some(ext) = p.extension().and_then(|x| x.to_str()) {
                    let ext_lower = ext.to_ascii_lowercase();
                    matches!(ext_lower.as_str(), "org" | "sjs" | "utf")
                } else {
                    false
                }
            })
            .count()
    } else {
        0
    }
}

fn compile_options(
    root: PathBuf,
    game_dir_override: Option<PathBuf>,
    seen: PathBuf,
    decompiled: Option<PathBuf>,
    compiler: Option<PathBuf>,
    kprl: Option<PathBuf>,
    kfn: Option<PathBuf>,
    mapping: Option<PathBuf>,
    reference_dir: Option<PathBuf>,
    skip_audit: bool,
) -> Result<CompileOptions> {
    let decompiled = resolve_decompiled_dir(&root, decompiled)?;
    let compiler = tool_path(compiler, &root, &["rlc2026.exe", "rlc.exe"])?;
    let kprl = tool_path(kprl, &root, &["kprl16.exe", "kprl.exe"])?;
    let kfn = tool_path(kfn, &root, &["reallive.kfn"])?;

    let (seen_path, game_dir) = resolve_seen_path(&root, game_dir_override, seen)?;
    let resolved_mapping_path = mapping_path(&root, mapping);

    let reference_dir = resource_audit::find_reference_dir(&root, reference_dir.as_deref());
    let gameexe = game_rules::gameexe_ini_path(&root, game_dir.as_deref());
    Ok(CompileOptions {
        seen: seen_path,
        mapping: load_mapping(&resolved_mapping_path)?,
        reference_dir,
        skip_audit,
        root,
        decompiled,
        compiler,
        kprl,
        kfn,
        mapping_path: resolved_mapping_path,
        game_dir,
        gameexe,
    })
}

/// Scenes compiled from a `.org` with no `#line` directives that are known
/// to play correctly anyway.
///
/// Empty, and meant to stay that way. It held 18 scenes between the
/// 2026-09-24 fix and the cleanup later the same day; all of them had their
/// `.org` regenerated and now carry a marker stream identical to the genuine
/// bytecode. Add an entry only if a scene is proven in-game to be fine with
/// auto-numbered markers, and say who proved it.
const MARKER_DRIFT_ACCEPTED: &[&str] = &[];

/// Refuse to compile a scene whose `.org` carries no `#line` directives.
///
/// Without them `rlc` numbers the `0a <u16>` line markers from the physical
/// `.org` line instead of the original source line, and emits far more than
/// the genuine bytecode has - SEEN4415 came out at 671 against a genuine 473.
/// The VM's line counter then desyncs, and the scene either stalls outright or
/// prints a lone `i` and stops. It has bitten this project twice: SEEN6416 in
/// September, and SEEN2415/3415/4415 on 2026-09-24, both times only after a
/// scene was translated and so compiled for the first time.
///
/// The fix is to regenerate the `.org` from the pristine container:
/// `python regen_org.py --apply SEEN####`. Scenes already shipping with the
/// wrong markers are listed in `MARKER_DRIFT_ACCEPTED` and pass through.
fn check_line_markers(scene: &str, org_raw: &str) -> Result<()> {
    if org_raw.contains("\n#line ") {
        return Ok(());
    }
    if MARKER_DRIFT_ACCEPTED.contains(&scene) {
        return Ok(());
    }
    if std::env::var("CLANNAD_TH_ALLOW_MARKER_DRIFT").ok().as_deref() == Some("1") {
        ui::say_warn(&format!(
            "{scene}: .org has no #line directives, so its line markers will be \
             auto-numbered and will not match the genuine bytecode \
             (CLANNAD_TH_ALLOW_MARKER_DRIFT=1 is set, compiling anyway)"
        ));
        return Ok(());
    }
    Err(format!(
        "{scene}: refusing to compile. Its .org carries no #line directives, so rlc \
         would auto-number the line markers and desync the VM's line counter \
         -- that is the freeze / lone-'i' bug. Regenerate the .org first:\n\n\
         \x20\x20\x20\x20clannad-thai-tool-rs.exe regen-org --apply {scene}\n\n\
         then check its marker count against the genuine bytecode. If the scene is \
         already known to play correctly as it is, add it to MARKER_DRIFT_ACCEPTED \
         in main.rs; CLANNAD_TH_ALLOW_MARKER_DRIFT=1 skips the check for one build."
    )
    .into())
}
fn compile_scene(opt: &CompileOptions, supplied: &str) -> Result<()> {
    let scene = supplied
        .trim()
        .to_ascii_uppercase()
        .replace(".TXT", "")
        .replace(".RL", "");

    let system_subroutines = PRESERVE_GENUINE_BYTECODE;
    if system_subroutines.contains(&scene.as_str()) {
        println!("{scene}: Preserved genuine system subroutine bytecode (skipping text recompiler to prevent crash/freeze).");
        let final_txt = opt.decompiled.join(format!("{scene}.TXT"));
        if final_txt.exists() {
            run_process(
                Command::new(&opt.kprl)
                    .arg("-a")
                    .arg(&opt.seen)
                    .arg(format!("{scene}.TXT"))
                    .current_dir(&opt.decompiled),
            )?;
            ui::say_ok(&format!("Packed \x1b[1;33m{scene}.TXT\x1b[0m into {}", opt.seen.display()));
        }
        return Ok(());
    }

    let sjs = opt.decompiled.join(format!("{scene}.sjs"));
    let (resource, is_utf) = if sjs.exists() {
        (sjs, false)
    } else {
        (opt.decompiled.join(format!("{scene}.utf")), true)
    };
    let org = opt.decompiled.join(format!("{scene}.org"));
    if !resource.exists() || !org.exists() {
        return Err(format!("missing source resource or .org for {scene}").into());
    }
    let ext = if is_utf { "utf" } else { "sjs" };
    let temp_resource_name = format!("{scene}_temp.{ext}");
    let temp_resource = opt.decompiled.join(&temp_resource_name);
    let temp_org = opt.decompiled.join(format!("{scene}_temp.org"));
    let source = read_utf8_lossy(&resource)?;

    // GUARD (SEEN6416 stray-`i` + soft-lock): a `<NNNN>` slot that is empty
    // makes rlc delete the whole text statement from the compiled bytecode,
    // silently. At a `farcall (9820, 41)` name insertion that leaves the
    // engine with no text to close the line, and the scene locks up. Compare
    // against the pristine resource and refuse to compile if the structure
    // drifted. See `resource_audit` for the full write-up.
    if !opt.skip_audit {
        let report = audit_resource(opt, &scene, ext, &source);
        report.print_warnings();
        if report.is_fatal() {
            return Err(report.fatal_message().into());
        }
    }

    // Auto-revert wrong-slot translations (SEEN6416 <0125>+ etc.) to English so
    // the scene stays playable; the wrong Thai would otherwise show as the
    // wrong line/speaker. Operates on `source` in memory only.
    let (source, reverted) = revert_mismatched_resource(opt, &scene, ext, &source);
    if !reverted.is_empty() {
        ui::say_warn(&format!(
            "{scene}: reverted {} mismatched line(s) to English (re-translate slot by slot \
             against UTF-Original/{scene}.utf): {}",
            reverted.len(),
            summarize_ranges(&reverted),
        ));
    }

    // A `-g`-regenerated `.org` (it carries `#line` directives) hoists the
    // trailing `\p` page-break out of each resource string and into the
    // bytecode as an explicit `op<0:003:00205>`. Our `.utf` still keeps the
    // `\p` inline, so without this the page-wait is emitted twice and the
    // scene stalls for a second click at every page break. Drop the trailing
    // `\p` from the resource text; the `.org` opcode already provides it.
    // Not every `-g` org hoists them, though: SEEN6416 carries six of the
    // opcodes, while SEEN2415 and SEEN6900 carry none and keep their `\p`
    // inline exactly like a non-`-g` org. Stripping on the strength of
    // `#line` alone deleted those page breaks outright, so the opcode count
    // is what decides. Zero hoisted means nothing to strip.
    let org_raw = read_utf8_lossy(&org).unwrap_or_default();
    check_line_markers(&scene, &org_raw)?;
    let org_pbreaks = org_raw.matches("op<0:003:00205, 0>").count();
    let source = if org_raw.contains("\n#line ") && org_pbreaks > 0 {
        let (stripped, n) = strip_trailing_page_breaks(&source);
        if n != org_pbreaks {
            ui::say_warn(&format!(
                "{scene}: stripped {n} trailing \\p from the resource but the -g .org has \
                 {org_pbreaks} hoisted page-break opcode(s) -- page breaks may be off",
            ));
        }
        stripped
    } else {
        source
    };

    // Player/character-name interpolation (`farcall (9820, 4X)`, usually
    // sitting right after a `#res<NNNN>`) concatenates the name into the
    // text stream with zero automatic whitespace on EITHER side (see
    // resource_audit's module doc comment for the full mechanism). A Thai
    // slot butting right up against one of these sites -- on the trailing
    // side before the name, or the leading side right after it -- needs its
    // own space typed in, exactly like the English original does it
    // naturally; auto-add whichever side is missing (an honorific-suffix
    // pattern like `-คุง` right after the name is deliberately left alone,
    // same as English `-kun`). Same "never leave the slot as the compiler
    // found it broken" spirit as the \p-stripping step above. Never touches
    // a slot that's still showing English (nothing to fix there) or already
    // has the needed whitespace.
    let name_insertion_sites = resource_audit::find_name_insertion_sites(&org_raw);
    let (source, name_spacing_fixed) =
        resource_audit::fix_name_insertion_spacing(&source, &name_insertion_sites);
    if !name_spacing_fixed.is_empty() {
        ui::say_warn(&format!(
            "{scene}: added spacing to {} slot(s) glued directly to a name interpolation \
             ({}) -- re-run the pipeline for this list to shrink as translations pick up \
             the convention themselves",
            name_spacing_fixed.len(),
            summarize_ranges(&name_spacing_fixed),
        ));
    }

    // The wrapper needs to know which resources the script continues with an
    // interpolated name, so it can keep counting the display line across the
    // pair instead of starting over at zero.
    let interpolation_openers = resource_audit::find_name_interpolation_openers(&org_raw);
    let (updated, placeholders, thai_lines) =
        replace_thai_dialogue(&source, &opt.mapping, &interpolation_openers)?;
    if is_utf {
        fs::write(&temp_resource, updated.as_bytes())?;
    } else {
        fs::write(&temp_resource, encode_sjis_lossy(&updated))?;
    }
    let (org_text, org_encoding) = decode_text_auto(&fs::read(&org)?);
    let updated_org = rewrite_org(&org_text, &scene, ext, &temp_resource_name);
    fs::write(
        &temp_org,
        match org_encoding {
            TextEncoding::Utf8 => updated_org.into_bytes(),
            TextEncoding::ShiftJis => encode_sjis_lossy(&updated_org),
        },
    )?;
    println!(
        "▶ Compiling \x1b[1;33m{scene}.utf\x1b[0m: \x1b[1;32m{thai_lines}\x1b[0m Thai lines (\x1b[1;36m{}\x1b[0m placeholders)",
        placeholders.len()
    );
    let _ = fs::remove_file(opt.decompiled.join(format!("{scene}_temp.TXT")));
    let _ = fs::remove_file(opt.decompiled.join(format!("{scene}_temp.TXT.rl")));
    let mut cmd = Command::new(&opt.compiler);
    cmd.arg("-K").arg(&opt.kfn);
    // Feed rlc the game's Gameexe.ini so its `#NAMAE` table is seen: without
    // it every `\{Name}` speaker tag is emitted through the quoted fallback
    // (`""【"古河"】`), injecting stray `"`/empty-string bytes that desync the
    // RealLive VM and soft-lock the scene at entry (the SEEN6416 "i" freeze).
    if let Some(gx) = &opt.gameexe {
        cmd.arg("-i").arg(gx);
    }
    // Genuine game scenes carry no RLdev metadata blob before the bytecode;
    // suppress it so the compiled scene matches the original byte layout.
    cmd.arg("-metadata=false");
    // Frame standalone `#res` dialogue text in quotes. Thai clusters encode
    // to SJIS gaiji (lead 0xF0-0xFC); an unquoted gaiji trail byte such as
    // 0x40 ('@') is read by the RealLive VM's opcode-stream scanner as a
    // kidoku marker and desyncs the scene thread. Quoted text is read to the
    // closing `"` and is safe -- this is how genuine English HD bytecode is
    // framed too.
    cmd.arg("-quote-res-text");
    // Line-marker handling. The `.org` sources that carry proper `#line`
    // directives (regenerated with `kprl -d -g`) compile with the full,
    // correctly-valued `0a <u16>` marker stream and need markers ON. A source
    // still lacking `#line` makes rlc auto-number markers from the physical
    // `.org` line -- far fewer than genuine, wrong values -- which desyncs the
    // VM line counter and soft-locks SEEN6416 at entry (the "i" freeze). List
    // any not-yet-regenerated scene that can't take the wrong markers in
    // CLANNAD_TH_NO_LINE_INFO; CLANNAD_TH_LINE_INFO=1 force-keeps markers
    // everywhere. (SEEN6416.org was regenerated with -g on 2026-09-10, so it is
    // no longer in the default list.)
    let no_line_info_scenes: Vec<String> = std::env::var("CLANNAD_TH_NO_LINE_INFO")
        .ok()
        .map(|s| {
            s.split(',')
                .map(|x| x.trim().to_ascii_uppercase())
                .filter(|x| !x.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let force_line_info = std::env::var("CLANNAD_TH_LINE_INFO").ok().as_deref() == Some("1");
    if !force_line_info && no_line_info_scenes.iter().any(|s| s == &scene.to_ascii_uppercase()) {
        cmd.arg("-line-info=false");
    }
    let output = run_process(
        cmd.arg("-d")
            .arg(&opt.decompiled)
            .arg(&temp_org)
            .current_dir(&opt.root),
    )?;
    let candidates = [
        format!("{scene}_temp.TXT"),
        format!("{scene}_temp.TXT.rl"),
        format!("{scene}.TXT"),
        format!("{scene}.TXT.rl"),
    ];
    let temp_binary = candidates
        .into_iter()
        .map(|n| opt.decompiled.join(n))
        .find(|p| p.exists())
        .ok_or_else(|| format!("compiler produced no binary for {scene}: {}", output))?;
    let mut binary = fs::read(&temp_binary)?;

    // BUGFIX (game freeze / garbled text like "*กระห&"): the old code did
    // find_bytes(&binary, placeholder) and patched the FIRST match blindly,
    // with no check that the match was unique. If a placeholder's bytes
    // happened to also occur elsewhere in the compiled scene (see
    // make_placeholder's doc comment), the WRONG byte range got
    // overwritten -- corrupting an unrelated opcode and breaking the
    // compiled bytecode stream, which is exactly the kind of corruption
    // that makes the RealLive VM choke / hang on that scene. We now count
    // occurrences and require EXACTLY ONE match before patching anything.
    // Ambiguous (>1) matches abort the whole scene compile LOUDLY instead
    // of silently shipping a possibly-corrupted binary.
    let ambiguous: Vec<(&Vec<u8>, usize)> = placeholders
        .keys()
        .map(|p| (p, count_bytes(&binary, p)))
        .filter(|(_, n)| *n > 1)
        .collect();
    if !ambiguous.is_empty() {
        let mut msg = format!(
            "{scene}: {} placeholder(s) are not unique in the compiled binary -- \
             refusing to byte-patch blindly (this is what causes in-game garbage \
             text / freezes). Occurrences:\n",
            ambiguous.len()
        );
        for (p, n) in ambiguous.iter().take(10) {
            msg.push_str(&format!(
                "  - {} occurs {n} times\n",
                p.iter().map(|b| format!("{b:02X}")).collect::<String>()
            ));
        }
        return Err(msg.into());
    }
    let missing = placeholders
        .keys()
        .filter(|p| count_bytes(&binary, p) == 0)
        .count();
    if missing > 0 {
        eprintln!(
            "  warning: {missing} placeholder(s) not found in the compiled binary \
             (compiler may have altered/merged bytes) -- that text will stay untranslated."
        );
    }

    let mut patched = 0;
    for (placeholder, gaiji) in &placeholders {
        if let Some(pos) = find_bytes(&binary, placeholder) {
            binary[pos..pos + placeholder.len()].copy_from_slice(gaiji);
            patched += 1;
        }
    }
    fs::write(&temp_binary, &binary)?;
    println!(
        "  ✓ Byte-patched \x1b[1;32m{patched}/{}\x1b[0m placeholders.",
        placeholders.len()
    );
    let final_txt = opt.decompiled.join(format!("{scene}.TXT"));
    let final_rl = opt.decompiled.join(format!("{scene}.TXT.rl"));
    copy_if_different(&temp_binary, &final_txt)?;
    copy_if_different(&temp_binary, &final_rl)?;
    run_process(
        Command::new(&opt.kprl)
            .arg("-a")
            .arg(&opt.seen)
            .arg(format!("{scene}.TXT"))
            .current_dir(&opt.decompiled),
    )?;
    let _ = fs::remove_file(&temp_resource);
    let _ = fs::remove_file(&temp_org);
    // ...and the compiler's own output, which was copied to `{scene}.TXT` and
    // `.TXT.rl` above and is dead from here on. Only the two SOURCE temporaries
    // used to be cleaned up, so every build left one `{scene}_temp.TXT` behind
    // per scene -- 39 of them, ~14 MB, before this was fixed on 2026-09-26.
    // `.gitignore` kept them out of the repo, which is why it went unnoticed.
    if temp_binary != final_txt && temp_binary != final_rl {
        let _ = fs::remove_file(&temp_binary);
    }
    let _ = fs::remove_file(opt.decompiled.join(format!("{scene}_temp.TXT")));
    let _ = fs::remove_file(opt.decompiled.join(format!("{scene}_temp.TXT.rl")));
    ui::say_ok(&format!("Packed \x1b[1;33m{scene}.TXT\x1b[0m into {}", opt.seen.display()));
    Ok(())
}

/// Runs the structural audit for one scene, using the pristine resource when
/// one can be located and falling back to the standalone (warning-only) check
/// otherwise.
fn audit_resource(
    opt: &CompileOptions,
    scene: &str,
    ext: &str,
    source: &str,
) -> resource_audit::AuditReport {
    let reference = opt
        .reference_dir
        .as_deref()
        .and_then(|dir| resource_audit::reference_file(dir, scene, ext))
        .and_then(|path| resource_audit::read_resource(&path).ok());
    match reference {
        Some(reference) => resource_audit::audit(scene, source, &reference),
        None => resource_audit::audit_standalone(scene, source),
    }
}

/// Collapses a sorted list of slot indices into `<a>-<b>` / `<a>` runs.
/// Removes a trailing `\p` (optionally followed by spaces) from every
/// `<NNNN> ...` resource slot. Returns the rewritten text and the count
/// stripped. A `\p` anywhere but the very end of the slot is left alone.
fn strip_trailing_page_breaks(src: &str) -> (String, usize) {
    let mut n = 0;
    let out: Vec<String> = src
        .split('\n')
        .map(|raw| {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            if resource_audit::parse_slot(line).is_none() {
                return raw.to_string();
            }
            let trimmed = line.trim_end();
            if let Some(head) = trimmed.strip_suffix("\\p") {
                // keep an escaped `\\p` (even number of backslashes before `p`)
                let bs = head.len() - head.trim_end_matches('\\').len();
                if bs % 2 == 0 {
                    n += 1;
                    let head = head.trim_end();
                    return if raw.ends_with('\r') {
                        format!("{head}\r")
                    } else {
                        head.to_string()
                    };
                }
            }
            raw.to_string()
        })
        .collect();
    (out.join("\n"), n)
}

fn summarize_ranges(indices: &[u32]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut iter = indices.iter().copied();
    if let Some(mut start) = iter.next() {
        let mut prev = start;
        for n in iter {
            if n == prev + 1 {
                prev = n;
                continue;
            }
            parts.push(if start == prev {
                format!("<{start:04}>")
            } else {
                format!("<{start:04}>-<{prev:04}>")
            });
            start = n;
            prev = n;
        }
        parts.push(if start == prev {
            format!("<{start:04}>")
        } else {
            format!("<{start:04}>-<{prev:04}>")
        });
    }
    parts.join(", ")
}

/// Replaces `#res` slots whose `\{speaker}` / marker structure no longer
/// matches the pristine English (translator pasted text from a different
/// scene version -- SEEN6416 `<0125>`-`<0319>` etc.) with the pristine text,
/// so the bakery/dinner scenes stay playable instead of showing the wrong
/// line. Operates on the in-memory source only; the checked-in
/// `decompiled_go/*.utf` is never touched. Opt out with
/// `CLANNAD_TH_NO_AUTO_REVERT=1`.
fn revert_mismatched_resource(
    opt: &CompileOptions,
    scene: &str,
    ext: &str,
    source: &str,
) -> (String, Vec<u32>) {
    if std::env::var("CLANNAD_TH_NO_AUTO_REVERT").ok().as_deref() == Some("1") {
        return (source.to_string(), Vec::new());
    }
    let reference = opt
        .reference_dir
        .as_deref()
        .and_then(|dir| resource_audit::reference_file(dir, scene, ext))
        .and_then(|path| resource_audit::read_resource(&path).ok());
    match reference {
        Some(reference) => resource_audit::revert_mismatched_lines(source, &reference),
        None => (source.to_string(), Vec::new()),
    }
}

/// Width, in engine text cells, that `s` will occupy once encoded. Every Thai
/// cluster maps to one PUA codepoint that the engine advances a full fixed
/// pitch for, so clusters count 1; ASCII stays half-width.
fn display_cells(s: &str, map: &Mapping) -> f64 {
    let (pua, _, _) = encode_text(s, map);
    pua.chars()
        .map(|ch| if ch.is_ascii() { 0.5 } else { 1.0 })
        .sum()
}

/// True when `s` opens with a sign that cannot begin a Thai syllable: a vowel,
/// a tone mark, thanthakhat, or the repetition mark. Such a character has to
/// stay on the display line of the consonant it belongs to.
fn starts_with_dependent_sign(s: &str) -> bool {
    matches!(
        s.chars().next(),
        Some('\u{0E31}'..='\u{0E3A}') | Some('\u{0E45}'..='\u{0E4E}')
    )
}

/// True when `s` ends with one of the five vowels written to the LEFT of their
/// consonant. The consonant follows in the next token, so a break after this
/// one would leave the vowel dangling at the end of a line.
fn ends_with_leading_vowel(s: &str) -> bool {
    matches!(s.chars().last(), Some('\u{0E40}'..='\u{0E44}'))
}

/// True when `s` ends on a vowel sign that cannot close a Thai syllable, so the
/// consonant it needs is still in the next token.
///
/// The mirror image of [`ends_with_leading_vowel`]: that one catches a vowel
/// written before its consonant, this one a vowel written above or below it
/// that is only ever spelled with a following consonant. Segmenting
/// "…ออกไปยังไง" can hand back `ยั | งไ | ง`, and without this rule a break
/// landed between `ยั` and `งไง` -- a line ending on a floating MAI HAN AKAT.
///
/// Only the signs that are *never* final are listed. Most Thai vowel signs can
/// end a word perfectly well (มี, ดู, ไม่, ที่), and gluing those would defeat
/// the wrapper by growing one enormous unbreakable token.
fn ends_with_dangling_vowel(s: &str) -> bool {
    matches!(
        s.chars().last(),
        // ั (mai han akat), ึ ื (sara ue/uee), ฺ (phinthu), and ํ (nikhahit,
        // which `decompose_sara_am` leaves still needing its า).
        //
        // NOT ็ (mai taikhu): ก็ is a whole word and one of the commonest in
        // the language, so treating it as dangling moved a break on dozens of
        // lines that were already correct.
        Some('\u{0E31}' | '\u{0E36}' | '\u{0E37}' | '\u{0E3A}' | '\u{0E4D}')
    )
}

/// True when `s` is punctuation that belongs to the word before it.
///
/// `segment` hands back every non-Thai, non-alphanumeric character on its own,
/// so a run like `．．．？` is four tokens and a break could land inside it -
/// seen in-game as "…กันนะ．．" on one line and "．？" on the next. Gluing these
/// back keeps a run whole and stops punctuation ever opening a line.
fn is_trailing_punctuation(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| {
            matches!(
                c,
                '.' | ',' | '!' | '?' | ':' | ';' | ')' | ']' | '}'
                    | '\u{3002}' | '\u{3001}' | '\u{FF0E}' | '\u{FF0C}'
                    | '\u{FF01}' | '\u{FF1F}' | '\u{FF1A}' | '\u{FF1B}'
                    | '\u{FF09}' | '\u{2026}' | '\u{2015}'
            )
        })
}

/// Insert explicit `\n` breaks at Thai word boundaries.
///
/// The engine's own wrap fires at exactly `MOJI_CNT` cells with no notion of
/// where a word ends, and Thai writes without spaces, so its breaks land
/// mid-word (observed: "หนึ่ง" split as "…นึ่" / "ง…"). Breaking first, at
/// boundaries a dictionary agrees with, means the engine's hard wrap is never
/// the thing that decides. Widths are counted in cells rather than characters
/// because one Thai cluster (consonant plus its stacked marks) is several
/// `char`s but a single cell.
fn wrap_thai_for_display(
    text: &str,
    map: &Mapping,
    dict: &rlbabel_codegen::ThaiDictionary,
    max_cells: f64,
    reserved_cells: f64,
) -> (String, f64) {
    let mut out = String::new();
    // `reserved_cells` is width the engine has already put on this display
    // line that is not in this string: the text of the resource before it plus
    // the protagonist's name spliced between them. The engine renders that
    // whole run as ONE line, so measuring each resource from zero let the pair
    // overrun and got hard-wrapped mid-word (seen in-game as
    // "…เป็น[Okazaki] กาแล็กซี…ยิ่งใ / หญ่…").
    let mut used = reserved_cells;

    for part in split_tags(text) {
        if part.starts_with('\\') {
            // A break already in the source resets the budget; every other
            // control code is emitted as-is and assumed to cost no width
            // (speaker tags render in their own nameplate box).
            if part == "\\n" || part == "\\r" || part == "\\p" {
                used = 0.0;
            }
            out.push_str(&part);
            continue;
        }
        if !contains_thai(&part) {
            used += display_cells(&part, map);
            out.push_str(&part);
            continue;
        }
        // Greedy longest matching can strand a dependent sign at the start of
        // a token: in "เก็บแกมาได้" the trie matches the real word "แกม" and
        // leaves a bare "า" behind. Breaking there put a vowel with no
        // consonant under it at the head of the next line. Glue any token that
        // cannot begin a syllable back onto the one before it so that no break
        // can land inside a cluster.
        let mut words: Vec<String> = Vec::new();
        for token in dict.segment(&part) {
            let joins_back = starts_with_dependent_sign(&token)
                || is_trailing_punctuation(&token)
                || words
                    .last()
                    .is_some_and(|w| ends_with_leading_vowel(w) || ends_with_dangling_vowel(w));
            match words.last_mut() {
                Some(prev) if joins_back => prev.push_str(&token),
                _ => words.push(token),
            }
        }

        for word in words {
            let w = display_cells(&word, map);
            let is_space = !word.is_empty() && word.chars().all(char::is_whitespace);
            // `>=`, not `>`: a line allowed to fill all MOJI_CNT cells makes
            // the engine wrap by itself, and our own break landing on top of
            // that one showed up in-game as an extra, blank line. Stopping one
            // cell short costs a little width and means the engine's wrap
            // never fires, so its exact semantics stop mattering.
            let overflows = used + w >= max_cells;
            // Never strand a break at the very start of a line, and never try
            // to fold a single word that is itself wider than the box - the
            // engine's hard wrap has to handle that one.
            if used > 0.0 && overflows {
                out.push_str("\\n");
                used = 0.0;
                // A space at a break is invisible at the end of the line it
                // left and a stray indent on the one it would start.
                if is_space {
                    continue;
                }
            }
            out.push_str(&word);
            used += w;
        }
    }
    (out, used)
}

/// Cells per line the wrapper targets; matches `#WINDOW.NNN.MOJI_CNT` in
/// Gameexe.ini. Override with `CLANNAD_TH_WRAP_CELLS`, or set it to `0` to
/// leave line breaking entirely to the engine.
fn wrap_cells() -> Option<f64> {
    match std::env::var("CLANNAD_TH_WRAP_CELLS") {
        Ok(v) => match v.trim().parse::<f64>() {
            Ok(n) if n > 0.0 => Some(n),
            _ => None,
        },
        Err(_) => Some(38.0),
    }
}

fn replace_thai_dialogue(
    input: &str,
    map: &Mapping,
    interpolation_openers: &BTreeMap<u32, Option<f64>>,
) -> Result<(String, HashMap<Vec<u8>, Vec<u8>>, usize)> {
    let mut counter = 0usize;
    let mut placeholders = HashMap::new();
    let mut output = String::new();
    let mut lines = 0;

    let wrap_at = wrap_cells();
    let dictionary = wrap_at.map(|_| {
        let mut d = rlbabel_codegen::ThaiDictionary::new_with_builtin_words();
        // The builtin vocabulary is only a few hundred words, far too small to
        // segment real prose; the shipped ICU list carries ~26k entries.
        for candidate in ["Rust-Tool/thai_wordlist_icu.txt", "thai_wordlist_icu.txt"] {
            let p = Path::new(candidate);
            if p.exists() {
                let _ = d.load_file(p);
                break;
            }
        }
        d
    });

    // Width the engine has already committed to the current display line.
    // Set when the previous resource looked like the opening half of a name
    // interpolation - a speaker tag with no text, or a line ending in a space.
    // The engine splices the protagonist's name between the two and renders
    // the whole run as one line, so the continuation has to keep counting from
    // where the opener left off rather than starting over at zero.
    // (width the opener's last line already used, width the splice will add).
    let mut carried_cells: Option<(f64, f64)> = None;

    for raw in input.lines() {
        if let Some((prefix, text)) = dialog_line(raw) {
            // Test the RAW line: `dialog_line` trims trailing whitespace, and
            // that trailing space is the whole signal that a name gets spliced
            // in after this resource.
            // `Some(cells)` when a splice follows this resource, carrying the
            // width it will occupy on the line.
            let opens_interpolation: Option<f64> = {
                // Test the RAW line: `dialog_line` trims trailing whitespace,
                // and that trailing space is how the English writes an opener
                // that a name gets spliced onto.
                let body = raw.trim_end_matches(['\r', '\n']);
                let trimmed = body.trim_end();
                // ...but a trailing space ALONE is not proof. Pristine lines
                // end in stray whitespace often enough -- SEEN2428 has four
                // (<0048> <0053> <0075> <0084>) that no `farcall` follows --
                // and every false positive made the wrapper reserve a phantom
                // name's width on the NEXT resource, breaking it many cells
                // early. <0085> came out "แต่โชค / ร้ายดวงตา…", split inside a
                // word. So the script has to confirm it.
                //
                // Deliberately a narrowing, not a replacement: requiring the
                // trailing space as well means no resource becomes an opener
                // that was not one before, so no already play-tested scene
                // changes. Trusting the script alone would be more correct
                // still -- it would also catch openers the English wrote
                // without a trailing space -- but it moves the wrap on ~20
                // lines across scenes that are already shipped, so that is a
                // separate change that needs its own play-test.
                let scripted_reserve = prefix
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .parse::<u32>()
                    .ok()
                    .and_then(|id| interpolation_openers.get(&id).copied());
                let confirmed_by_script = scripted_reserve.is_some();
                // A resource holding a speaker tag and NOTHING else is an
                // opener regardless: it has no text of its own, so carrying
                // its zero width forward cannot push anything off the line.
                if body.len() > trimmed.len() && confirmed_by_script {
                    // `None` inside means a player name, whose spelling the
                    // script does not hold.
                    Some(scripted_reserve.flatten().unwrap_or_else(name_cells))
                } else if speaker_tag_only(text.trim()) {
                    Some(name_cells())
                } else {
                    None
                }
            };
            if contains_thai(text) {
                let mut line = String::new();
                let mut processed = decompose_sara_am(&normalize_punctuation(
                    &pair_ascii_quotes(&collapse_thai_spaces(text)),
                ));
                let mut ended_at = 0.0f64;
                if let (Some(max), Some(dict)) = (wrap_at, dictionary.as_ref()) {
                    let reserved = carried_cells.map_or(0.0, |(used, splice)| used + splice);
                    let (wrapped, used) =
                        wrap_thai_for_display(&processed, map, dict, max, reserved);
                    processed = wrapped;
                    ended_at = used;
                }
                carried_cells = opens_interpolation.map(|splice| (ended_at, splice));
                // `CLANNAD_TH_WRAP_DEBUG=1` shows what the wrapper decided:
                // each resource's display lines with their cell widths, so a
                // break that looks wrong in-game can be traced to the line
                // that produced it without guessing.
                if std::env::var("CLANNAD_TH_WRAP_DEBUG").ok().as_deref() == Some("1") {
                    eprintln!("{prefix}");
                    let mut width = 0.0f64;
                    let mut shown = String::new();
                    let flush = |w: &mut f64, s: &mut String| {
                        if !s.is_empty() || *w > 0.0 {
                            eprintln!("    [{:5.1}] {}", *w, s);
                        }
                        s.clear();
                        *w = 0.0;
                    };
                    for part in split_tags(&processed) {
                        if part == r"\n" || part == r"\r" || part == r"\p" {
                            flush(&mut width, &mut shown);
                            continue;
                        }
                        if part.starts_with('\\') {
                            shown.push_str(&part);
                            continue;
                        }
                        width += display_cells(&part, map);
                        shown.push_str(&part);
                    }
                    flush(&mut width, &mut shown);
                }
                for part in split_tags(&processed) {
                    if part.starts_with('\\') || !contains_thai(&part) {
                        line.push_str(&part);
                        continue;
                    }
                    let (pua, _, missing) = encode_text(&part, map);
                    if !missing.is_empty() {
                        eprintln!("warning: unmapped clusters: {missing:?}");
                    }
                    let gaiji = pua_to_gaiji(&pua)?;
                    let placeholder = make_placeholder(counter, gaiji.len())?;
                    counter += 1;
                    let rendered = decode_sjis(&placeholder);
                    placeholders.insert(placeholder, gaiji);
                    line.push_str(&rendered);
                }
                output.push_str(prefix);
                output.push(' ');
                output.push_str(&line);
                output.push_str("\r\n");
                lines += 1;
                continue;
            }
            carried_cells = opens_interpolation.map(|splice| (0.0, splice));
        } else {
            carried_cells = None;
        }
        output.push_str(raw);
        output.push_str("\r\n");
    }
    Ok((output, placeholders, lines))
}

/// Cells to reserve for a name the engine splices in ahead of a continuation
/// resource. The protagonist's name is player-settable, so this is a budget
/// rather than a measurement: the shipped default "Okazaki" is 7 half-width
/// characters, and the reserve is rounded up to leave room for a longer one.
/// Override with `CLANNAD_TH_NAME_CELLS`.
fn name_cells() -> f64 {
    std::env::var("CLANNAD_TH_NAME_CELLS")
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|n| *n >= 0.0)
        .unwrap_or(5.0)
}

/// True when `s` is a speaker tag and nothing else, so the engine splices the
/// protagonist's name in after it and the next resource continues the same
/// display line.
///
/// Matching "starts with a tag AND ends with `}`" was not enough: an ordinary
/// line that happens to close on a command, such as
/// `\{Sunohara}Waaaah!!\shake{7}`, passed the test and made the resource after
/// it reserve width for a name that never arrives. SEEN0420 `<0055>` lost 19
/// cells that way and wrapped a line early.
fn speaker_tag_only(s: &str) -> bool {
    let mut parts = split_tags(s);
    parts.len() == 1 && parts.pop().is_some_and(|t| t.starts_with("\\{"))
}

fn dialog_line(line: &str) -> Option<(&str, &str)> {
    let end = line.find("> ")?;
    let prefix = &line[..=end];
    if prefix.starts_with('<') && line[1..end].chars().all(|c| c.is_ascii_digit()) {
        let text = line[end + 2..].split("//").next().unwrap_or("").trim_end();
        Some((prefix, text))
    } else {
        None
    }
}
fn split_tags(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut normal = String::new();
    let c: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i] != '\\' {
            normal.push(c[i]);
            i += 1;
            continue;
        }
        if !normal.is_empty() {
            out.push(std::mem::take(&mut normal));
        }
        let start = i;
        i += 1;
        if i < c.len() && c[i] == '{' {
            let mut depth = 0;
            while i < c.len() {
                if c[i] == '{' {
                    depth += 1;
                    i += 1;
                } else if c[i] == '}' {
                    depth -= 1;
                    i += 1;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else {
            // `\n`, `\r` and `\p` are complete on their own, and no
            // longer command starts with those letters, so they end here.
            // Reading on through the letters would make the `\n` the
            // wrapper inserts swallow an English word that happens to
            // follow it, emitting the whole run as one unknown tag.
            if i < c.len() && matches!(c[i], 'n' | 'r' | 'p') {
                i += 1;
            } else {
                while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                    i += 1;
                }
            }
            if i < c.len() && c[i] == '{' {
                let mut depth = 0;
                while i < c.len() {
                    if c[i] == '{' {
                        depth += 1;
                        i += 1;
                    } else if c[i] == '}' {
                        depth -= 1;
                        i += 1;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
            }
        }
        out.push(c[start..i].iter().collect());
    }
    if !normal.is_empty() {
        out.push(normal);
    }
    out
}
fn rewrite_org(org: &str, scene: &str, ext: &str, temp: &str) -> String {
    let base = format!("{scene}.{ext}");
    let mut s = org.replace(
        &format!("#resource '{base}'"),
        &format!("#resource '{temp}'"),
    );
    s = s.replace(
        &format!("#file '{scene}.TXT.rl'"),
        &format!("#file '{scene}_temp.TXT.rl'"),
    );
    s.replace(
        &format!("#file '{scene}.TXT'"),
        &format!("#file '{scene}_temp.TXT'"),
    )
}
fn mapping_path(root: &Path, passed: Option<PathBuf>) -> PathBuf {
    if let Some(p) = passed {
        return p;
    }
    font_patcher::find_smart_mapping_path(root).unwrap_or_else(|_| root.join("thai_pua_mapping.json"))
}
fn load_mapping(path: &Path) -> Result<Mapping> {
    let raw: MappingFile = serde_json::from_slice(&fs::read(path)?)?;
    let mut c2p = HashMap::new();
    let mut p2c = HashMap::new();
    for (cluster, hex) in raw.cluster_to_pua {
        let cp = u32::from_str_radix(hex.trim_start_matches("0x"), 16)?;
        let ch = char::from_u32(cp).ok_or("invalid PUA value")?;
        p2c.insert(ch, cluster.clone());
        c2p.insert(cluster, ch);
    }
    for (hex, cluster) in raw.pua_to_cluster {
        if let Ok(cp) = u32::from_str_radix(hex.trim_start_matches("0x"), 16) {
            if let Some(ch) = char::from_u32(cp) {
                p2c.insert(ch, cluster);
            }
        }
    }
    Ok(Mapping {
        cluster_to_pua: c2p,
        pua_to_cluster: p2c,
    })
}
fn encode_text(text: &str, map: &Mapping) -> (String, usize, Vec<String>) {
    let mut result = String::new();
    let mut count = 0;
    let mut missing = Vec::new();
    for (_, piece) in segment(text) {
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
fn decompose_sara_am(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if is_consonant(chars[i]) && i + 1 < chars.len() {
            // Case 1: Consonant + Tone + ำ (e.g. น + ้ + ำ -> น + ํ + ้ + า)
            if is_tone(chars[i + 1]) && i + 2 < chars.len() && chars[i + 2] == '\u{0E33}' {
                out.push(chars[i]);
                out.push('\u{0E4D}'); // Nikhahit
                out.push(chars[i + 1]); // Tone
                out.push('\u{0E32}'); // Sara Aa
                i += 3;
                continue;
            }
            // Case 2: Consonant + ำ + Tone (e.g. น + ำ + ้ -> น + ํ + ้ + า)
            if chars[i + 1] == '\u{0E33}' && i + 2 < chars.len() && is_tone(chars[i + 2]) {
                out.push(chars[i]);
                out.push('\u{0E4D}'); // Nikhahit
                out.push(chars[i + 2]); // Tone
                out.push('\u{0E32}'); // Sara Aa
                i += 3;
                continue;
            }
            // Case 3: Consonant + ำ (e.g. ก + ำ -> ก + ํ + า)
            if chars[i + 1] == '\u{0E33}' {
                out.push(chars[i]);
                out.push('\u{0E4D}'); // Nikhahit
                out.push('\u{0E32}'); // Sara Aa
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn segment(text: &str) -> Vec<(bool, String)> {
    let decomposed = decompose_sara_am(text);
    let chars: Vec<char> = decomposed.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !is_thai(chars[i]) {
            out.push((false, chars[i].to_string()));
            i += 1;
            continue;
        }
        let start = i;
        if is_consonant(chars[i]) {
            i += 1;
            if i < chars.len() && is_above(chars[i]) {
                i += 1;
                if i < chars.len() && is_tone(chars[i]) {
                    i += 1;
                }
            }
            if i < chars.len() && is_below(chars[i]) {
                i += 1;
            }
            if i < chars.len() && (is_tone(chars[i]) || chars[i] == '\u{0E4C}') {
                i += 1;
            }
        } else {
            i += 1;
        }
        out.push((true, chars[start..i].iter().collect()));
    }
    out
}
fn is_thai(c: char) -> bool {
    // BUGFIX (tofu boxes in the built font): U+0E00..=U+0E7F is the whole
    // Thai Unicode *block*, but large parts of it (U+0E3B..=U+0E3E and
    // U+0E5C..=U+0E7F) are unassigned/reserved code points with no glyph in
    // any real font. The old blanket range let stray/garbage bytes that
    // happen to decode into that block (e.g. binary files misread as UTF-8
    // text elsewhere in the pipeline) be treated as "Thai clusters", get a
    // PUA slot, and get baked into the font as an empty .notdef box.
    // Restrict matching to the actually-assigned Thai code points.
    matches!(c, '\u{0E01}'..='\u{0E3A}' | '\u{0E3F}'..='\u{0E5B}')
}
fn is_thai_cluster(s: &str) -> bool {
    s.chars().next().map(is_thai).unwrap_or(false)
}
pub(crate) fn contains_thai(s: &str) -> bool {
    s.chars().any(is_thai)
}
fn is_consonant(c: char) -> bool {
    ('\u{0E01}'..='\u{0E2E}').contains(&c)
}
fn is_above(c: char) -> bool {
    matches!(c, '\u{0E31}' | '\u{0E34}'..='\u{0E37}' | '\u{0E47}' | '\u{0E4C}'..='\u{0E4E}')
}
fn is_below(c: char) -> bool {
    matches!(c, '\u{0E38}'..='\u{0E3A}')
}
fn is_tone(c: char) -> bool {
    matches!(c, '\u{0E48}'..='\u{0E4B}')
}
fn normalize_punctuation(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '!' => '！',
            '?' => '？',
            ',' => '，',
            '.' => '．',
            ':' => '：',
            ';' => '；',
            '(' => '（',
            ')' => '）',
            '—' | '–' | '―' => '―',
            // NEVER fold the fullwidth quotes down to ASCII 0x22: a raw 0x22
            // inside a Thai run is byte-patched straight into the compiled
            // string, where the VM reads it as that string's CLOSING quote.
            // `pair_ascii_quotes` converts ASCII quotes to these instead.
            '‘' | '’' => '\'',
            _ => c,
        })
        .collect()
}
/// Turns ASCII double quotes into the fullwidth pair `“ ”`, alternating open
/// and close across the line, and drops a backslash written in front of one.
///
/// # Why (the "stray glyph then soft-lock" bug)
///
/// A `"` inside a Thai run never reaches rlc: the run is replaced by a kanji
/// placeholder, compiled, and then byte-patched with the real gaiji. So rlc
/// cannot escape it, and the raw `0x22` lands *inside* the quoted string it
/// emitted. The RealLive VM reads that byte as the closing quote, and every
/// byte after it -- the rest of the Thai text -- is executed as bytecode.
///
/// Confirmed on SEEN0416 <0071> (the "cutlet sandwich" line, April 16
/// classroom) and in 9 other scenes, 28 occurrences in total:
///
/// ```text
///  ... f0 c6  20  22     f1 54 f0 59 ...   <- 0x22 closes the string early
///  ... f0 c6  20  81 68  f1 54 f0 59 ...   <- fullwidth ” : safe
/// ```
///
/// `\"` is handled too: the Rust side passes a lone `\` through untouched and
/// rlc then drops it, so the quote still ends up raw.
fn pair_ascii_quotes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut open = true;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'"') {
            // Drop the backslash: `\"` is not an escape rlc understands, it
            // just leaves the quote raw.
            continue;
        }
        if ch == '"' {
            out.push(if open { '\u{201C}' } else { '\u{201D}' });
            open = !open;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Bytes that must never appear raw inside a byte-patched Thai run, mapped to
/// a visually equivalent CP932 double-byte character.
///
/// `0x22` would close the string the VM is reading; `0x5C` would escape the
/// next byte (usually the string's real closing quote). Both desync the VM.
fn sanitise_gaiji_byte(b: u8) -> Option<[u8; 2]> {
    match b {
        0x22 => Some([0x81, 0x68]), // ” FULLWIDTH RIGHT DOUBLE QUOTATION MARK
        0x5C => Some([0x81, 0x5F]), // ＼ FULLWIDTH REVERSE SOLIDUS
        _ => None,
    }
}

fn collapse_thai_spaces(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if is_thai(chars[i]) {
            out.push(chars[i]);
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j > i + 1 && j < chars.len() && is_thai(chars[j]) {
                i = j;
                continue;
            }
            i += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}
fn pua_to_gaiji(s: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for ch in s.chars() {
        let cp = ch as u32;
        if (0xE000..=0xF8FF).contains(&cp) {
            let n = cp - 0xE000;
            let lead = 0xF0 + n / 188;
            let r = n % 188;
            let trail = if r < 63 { 0x40 + r } else { 0x80 + r - 63 };
            out.extend_from_slice(&[lead as u8, trail as u8]);
        } else {
            // Non-Thai punctuation in a dialogue (for example U+2014 em dash)
            // is normalized to valid Shift-JIS or fallback without leaking HTML
            // entities.
            //
            // GUARD: these bytes are patched into the compiled scene *after*
            // rlc ran, so rlc never gets the chance to escape them. A raw 0x22
            // or 0x5C here silently ends (or escapes past) the bytecode string
            // and hangs the VM -- see `pair_ascii_quotes`.
            for byte in encode_sjis_lossy(&ch.to_string()) {
                match sanitise_gaiji_byte(byte) {
                    Some(safe) => out.extend_from_slice(&safe),
                    None => out.push(byte),
                }
            }
        }
    }
    Ok(out)
}
/// Generates a valid CP932 Kanji placeholder byte sequence for `counter`.
///
/// BUGFIX: the old version always padded with the same constant filler pair
/// (`0x9A 0xFC` repeated). Since `0x9A` is itself a valid CP932 lead byte, a
/// long run of "9A FC 9A FC..." is a periodic pattern -- when several
/// placeholders of different lengths sit back-to-back in the same compiled
/// dialogue line (common for CLANNAD lines with multiple tag-separated Thai
/// runs, e.g. `\{\m{B}}...กระหาย...`), one placeholder's head+filler bytes
/// can accidentally reappear as a byte-exact substring elsewhere in that
/// same run purely because of the homogeneous filler. `find_bytes` then
/// finds the WRONG offset for that placeholder and the byte-patch corrupts
/// unrelated bytes, breaking the compiled opcode stream -- this is the
/// direct cause of in-game garbage/freezes such as "*กระห&" and the game
/// refusing to advance.
///
/// Deriving the filler pair from `counter` as well (not just the head)
/// makes every placeholder's full byte sequence far less likely to alias
/// with another one. This is a mitigation, not a proof of uniqueness --
/// `compile_scene` still verifies each placeholder occurs EXACTLY ONCE in
/// the compiled binary before patching, and aborts loudly instead of
/// guessing if that's ever not true.
fn make_placeholder(counter: usize, byte_len: usize) -> Result<Vec<u8>> {
    if byte_len < 2 {
        return Err("placeholder length must be at least 2".into());
    }
    // Heads and fillers are drawn from DISJOINT pools, split on whether the
    // trail byte falls in the lead-byte range. That buys two guarantees at
    // once, and both are needed for the uniqueness check downstream to pass:
    //
    //  * a short (single-pair) placeholder can never match the filler bytes
    //    padding out a longer one, because the pools share no pair;
    //  * a head can never match a pair straddling two adjacent pairs either,
    //    since such a pair reads (trail, lead) and every head's trail byte is
    //    deliberately outside the lead range.
    //
    // Before this split both pools were the same list, so a 2-byte placeholder
    // routinely collided with filler inside other placeholders - "8AB4 occurs
    // 35 times". It only became common once word wrapping started splitting
    // lines into short runs, which produce far more single-pair placeholders.
    let mut heads = Vec::new();
    let mut fillers = Vec::new();
    for lead in 0x88..=0x9Eu8 {
        for trail in 0x40..=0xFCu8 {
            if trail == 0x7F {
                continue;
            }
            let bytes = [lead, trail];
            if decode_sjis(&bytes).contains('\u{FFFD}') {
                continue;
            }
            if (0x88..=0x9E).contains(&trail) {
                fillers.push(bytes);
            } else {
                heads.push(bytes);
            }
        }
    }
    if heads.is_empty() || fillers.is_empty() {
        return Err("no usable placeholder byte pairs".into());
    }

    let mut out = heads[counter % heads.len()].to_vec();
    let filler = fillers[(counter * 7 + 13) % fillers.len()];
    let remain = byte_len - 2;
    for _ in 0..remain / 2 {
        out.extend_from_slice(&filler);
    }
    if remain % 2 == 1 {
        out.push(0xA1);
    }
    Ok(out)
}
/// Match Python's `errors='replace'` behaviour for legacy .sjs files while
/// strictly preventing HTML entity leakage (e.g. `&#8212;` or `&#3621;`)
/// into the RealLive bytecode stream.
fn encode_sjis_lossy(s: &str) -> Vec<u8> {
    let normalized = normalize_punctuation(s);
    let (bytes, _, _) = SHIFT_JIS.encode(&normalized);
    let raw = bytes.into_owned();
    if raw.windows(2).any(|w| w == b"&#") {
        let mut clean = Vec::new();
        let mut i = 0;
        while i < raw.len() {
            if raw[i] == b'&' && i + 1 < raw.len() && raw[i + 1] == b'#' {
                if let Some(semi) = raw[i..].iter().position(|&b| b == b';') {
                    clean.push(b'?');
                    i += semi + 1;
                    continue;
                }
            }
            clean.push(raw[i]);
            i += 1;
        }
        return clean;
    }
    raw
}

#[derive(Clone, Copy)]
enum TextEncoding {
    Utf8,
    ShiftJis,
}

/// `.org` files in a project can be either UTF-8 (the Go disassembler's
/// format) or legacy CP932.  Preserve the encoding of the file being edited.
pub(crate) fn decode_text_auto(bytes: &[u8]) -> (String, TextEncoding) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), TextEncoding::Utf8),
        Err(_) => (decode_sjis(bytes), TextEncoding::ShiftJis),
    }
}
fn decode_sjis(bytes: &[u8]) -> String {
    let (s, _, _) = SHIFT_JIS.decode(bytes);
    s.into_owned()
}
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}
/// Counts ALL (overlapping) occurrences of `needle` in `haystack`. Used to
/// verify a placeholder is unique before byte-patching it -- see the
/// uniqueness check in `compile_scene`.
// ============================================================================
// Seen.txt safety net: pristine-baseline comparison + pre-run backups.
//
// RULE (added per project request): every compile-all / compile run that
// packs translated scenes into the game's Seen.txt must (1) keep a pristine,
// never-overwritten copy of the *original* Seen.txt to compare against, (2)
// take a fresh timestamped backup immediately before touching the live file
// this run, and (3) after packing, diff the resulting Seen.txt's scene index
// against the pristine original and flag anything that looks wrong (a scene
// that disappeared from the container, or came out empty/corrupt). None of
// this existed before -- compile_scene / compile_all only checked that a
// given scene's *own* placeholder bytes patched cleanly; nothing ever
// verified the Seen.txt *container* itself against a known-good baseline.
// ============================================================================

pub(crate) fn timestamp_tag() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}


/// Creates the pristine reference copy the FIRST time this ever runs against
/// a given Seen.txt. If it already exists it is left untouched forever, so
/// it always reflects the file as it was before this tool ever wrote to it.
fn ensure_reference_baseline(seen: &Path, game_dir: Option<&Path>) -> Result<PathBuf> {
    if let Some(gd) = game_dir {
        let master = gd.join("Seen.txt");
        if master.is_file() {
            return Ok(master);
        }
    }
    let temp_ref_dir = std::env::temp_dir().join("clannad_seen_backups");
    let _ = fs::create_dir_all(&temp_ref_dir);
    let reference = temp_ref_dir.join("Seen.txt.pristine-original.bak");
    if !reference.is_file() && seen.is_file() {
        let _ = fs::copy(seen, &reference);
    }
    Ok(reference)
}

/// Timestamped last-known-good snapshot, taken fresh before every run.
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

/// Extracts a Seen.txt container with `kprl -x` into a scratch directory and
/// returns each contained scene's compiled-binary filename -> byte size, so
/// two containers' contents can be diffed without needing a native parser
/// for kprl's archive format.
fn extract_scene_index(kprl: &Path, seen: &Path, tag: &str) -> Result<HashMap<String, u64>> {
    let scratch = std::env::temp_dir().join(format!("clannad_seen_check_{tag}"));
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch)?;

    let mut cmd = Command::new(kprl);
    cmd.arg("-x").arg("-o").arg(&scratch).arg(seen);
    let result = run_process(&mut cmd);

    let mut index = HashMap::new();
    if result.is_ok() {
        if let Ok(entries) = fs::read_dir(&scratch) {
            for entry in entries.flatten() {
                let path = entry.path();
                let ext = path.extension().and_then(OsStr::to_str).unwrap_or("");
                if ext.eq_ignore_ascii_case("TXT") {
                    if let (Some(name), Ok(meta)) =
                        (path.file_name().and_then(OsStr::to_str), entry.metadata())
                    {
                        index.insert(name.to_ascii_uppercase(), meta.len());
                    }
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&scratch);
    result?;
    Ok(index)
}

/// Result of comparing the freshly packed Seen.txt against the pristine
/// baseline: what's missing (critical), what's new (informational), and
/// which scenes came out at 0 bytes (a hard corruption signal).
struct SeenVerification {
    reference: PathBuf,
    missing_scenes: Vec<String>,
    new_scenes: Vec<String>,
    empty_scenes: Vec<String>,
    checked: bool,
    skip_reason: Option<String>,
}

fn verify_against_reference(kprl: &Path, seen: &Path, reference: &Path) -> SeenVerification {
    let before = extract_scene_index(kprl, reference, "before");
    let after = extract_scene_index(kprl, seen, "after");
    match (before, after) {
        (Ok(before), Ok(after)) => {
            let before_keys: HashSet<&String> = before.keys().collect();
            let after_keys: HashSet<&String> = after.keys().collect();
            let mut missing_scenes: Vec<String> = before_keys
                .difference(&after_keys)
                .map(|s| (*s).clone())
                .collect();
            let mut new_scenes: Vec<String> = after_keys
                .difference(&before_keys)
                .map(|s| (*s).clone())
                .collect();
            let mut empty_scenes: Vec<String> = after
                .iter()
                .filter(|(_, size)| **size == 0)
                .map(|(name, _)| name.clone())
                .collect();
            missing_scenes.sort();
            new_scenes.sort();
            empty_scenes.sort();
            SeenVerification {
                reference: reference.to_path_buf(),
                missing_scenes,
                new_scenes,
                empty_scenes,
                checked: true,
                skip_reason: None,
            }
        }
        (Err(e), _) | (_, Err(e)) => SeenVerification {
            reference: reference.to_path_buf(),
            missing_scenes: Vec::new(),
            new_scenes: Vec::new(),
            empty_scenes: Vec::new(),
            checked: false,
            skip_reason: Some(format!(
                "could not extract Seen.txt with kprl to verify ({e}); \
                 skipping container-level comparison this run"
            )),
        },
    }
}

/// Prints the mandatory end-of-run "what changed" summary for any command
/// that packs scenes into Seen.txt. Returns true if a CRITICAL issue was
/// found that should make the run fail loudly instead of appearing to
/// succeed.
fn print_seen_run_summary(
    label: &str,
    total: usize,
    ok: usize,
    failed: &[(String, String)],
    pre_run_backup: &Path,
    verification: &SeenVerification,
) -> bool {
    println!("\n===== SUMMARY ({label}) =====");
    println!("  Scenes attempted    : {total}");
    println!("  Scenes packed OK    : {ok}");
    println!("  Scenes failed       : {}", failed.len());
    for (scene, err) in failed {
        println!("    - {scene}: {err}");
    }
    println!("  Pre-run backup      : {}", pre_run_backup.display());
    println!("  Pristine baseline   : {}", verification.reference.display());

    let mut critical = !failed.is_empty();
    if !verification.checked {
        println!(
            "  Container check     : SKIPPED - {}",
            verification.skip_reason.as_deref().unwrap_or("unknown reason")
        );
    } else {
        println!(
            "  Container check     : {} scene(s) missing vs. original, {} new, {} empty",
            verification.missing_scenes.len(),
            verification.new_scenes.len(),
            verification.empty_scenes.len()
        );
        if !verification.missing_scenes.is_empty() {
            critical = true;
            println!(
                "  CRITICAL: these scenes exist in the original Seen.txt but are GONE from \
                 the patched one -- the game will likely crash/softlock hitting them:"
            );
            for s in &verification.missing_scenes {
                println!("    - {s}");
            }
        }
        if !verification.empty_scenes.is_empty() {
            critical = true;
            println!(
                "  CRITICAL: these scenes packed as 0 bytes (corrupt) in the patched Seen.txt:"
            );
            for s in &verification.empty_scenes {
                println!("    - {s}");
            }
        }
        if !verification.new_scenes.is_empty() {
            println!("  New scenes not in the original (expected the first time a scene is added):");
            for s in &verification.new_scenes {
                println!("    - {s}");
            }
        }
    }
    println!(
        "  Result              : {}",
        if critical { "FAILED - see CRITICAL items above" } else { "OK" }
    );
    critical
}

fn count_bytes(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || haystack.len() < needle.len() {
        return 0;
    }
    haystack.windows(needle.len()).filter(|w| *w == needle).count()
}
fn copy_if_different(from: &Path, to: &Path) -> Result<()> {
    if same_path(from, to)? {
        return Ok(());
    }
    fs::copy(from, to)?;
    Ok(())
}
fn same_path(a: &Path, b: &Path) -> Result<bool> {
    if !a.exists() || !b.exists() {
        return Ok(false);
    }
    Ok(fs::canonicalize(a)? == fs::canonicalize(b)?)
}
fn run_process(command: &mut Command) -> Result<String> {
    let Output {
        status,
        stdout,
        stderr,
    } = command.output()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
    if !status.success() {
        return Err(format!("external tool exited with {status}: {text}").into());
    }
    Ok(text)
}
pub(crate) fn read_utf8_lossy(path: &Path) -> Result<String> {
    Ok(String::from_utf8_lossy(&fs::read(path)?).into_owned())
}
fn absolute(p: &Path) -> Result<PathBuf> {
    Ok(if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()?.join(p)
    })
}
fn absolute_from(root: &Path, p: &Path) -> Result<PathBuf> {
    Ok(if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    })
}
fn tool_path(passed: Option<PathBuf>, root: &Path, names: &[&str]) -> Result<PathBuf> {
    if let Some(path) = passed {
        return Ok(absolute_from(root, &path)?);
    }
    for name in names {
        let mut candidates = Vec::new();
        // Check relative to root
        candidates.push(root.join("rldev-tools").join(name));
        candidates.push(root.join("rldev-tools").join("bin").join(name));
        candidates.push(root.join("rldev-tools").join("KFN").join(name));
        candidates.push(root.join("Build-Font").join("rldev-tools").join(name));
        candidates.push(root.join("Build-Font").join("rldev-tools").join("bin").join(name));
        candidates.push(root.join("Build-Font").join("rldev-tools").join("KFN").join(name));
        candidates.push(root.join(name));

        // Check relative to parent directory
        if let Some(parent) = root.parent() {
            candidates.push(parent.join("rldev-tools").join(name));
            candidates.push(parent.join("rldev-tools").join("bin").join(name));
            candidates.push(parent.join("rldev-tools").join("KFN").join(name));
            candidates.push(parent.join("Build-Font").join("rldev-tools").join(name));
            candidates.push(parent.join("Build-Font").join("rldev-tools").join("bin").join(name));
            candidates.push(parent.join("Build-Font").join("rldev-tools").join("KFN").join(name));
            candidates.push(parent.join(name));
        }

        for p in candidates {
            if p.exists() {
                return Ok(p);
            }
        }
    }
    Err(format!(
        "tool not found: {} (pass its path explicitly)",
        names.join(" or ")
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_dialogue_prefix_without_losing_digits() {
        assert_eq!(dialog_line("<1001> ภาษาไทย"), Some(("<1001>", "ภาษาไทย")));
        assert_eq!(dialog_line("<abc> not dialogue"), None);
    }

    /// Regression test for the "stray glyph then soft-lock" bug: an ASCII `"`
    /// inside a Thai run is byte-patched into the compiled string after rlc has
    /// already closed it, so the VM reads the 0x22 as the closing quote and
    /// executes the rest of the line as bytecode. SEEN0416 <0071> was the live
    /// repro; 28 slots across 10 scenes carried the same hazard.
    #[test]
    fn ascii_quotes_never_reach_the_gaiji_stream() {
        assert_eq!(pair_ascii_quotes("say \"hi\""), "say \u{201C}hi\u{201D}");
        assert_eq!(pair_ascii_quotes("say \\\"hi\\\""), "say \u{201C}hi\u{201D}");
        assert_eq!(pair_ascii_quotes("no quotes"), "no quotes");

        // The fullwidth pair encodes as two safe CP932 bytes, never 0x22.
        let map = Mapping {
            cluster_to_pua: HashMap::new(),
            pua_to_cluster: HashMap::new(),
        };
        let (pua, _, _) = encode_text(&pair_ascii_quotes("\"x\""), &map);
        let gaiji = pua_to_gaiji(&pua).unwrap();
        assert!(!gaiji.contains(&0x22), "raw quote leaked: {gaiji:02X?}");
        assert!(!gaiji.contains(&0x5C), "raw backslash leaked: {gaiji:02X?}");
    }

    /// Belt and braces: even if a raw quote or backslash somehow reaches
    /// `pua_to_gaiji`, it must be widened rather than written through.
    #[test]
    fn gaiji_guard_widens_string_breaking_bytes() {
        assert_eq!(sanitise_gaiji_byte(0x22), Some([0x81, 0x68]));
        assert_eq!(sanitise_gaiji_byte(0x5C), Some([0x81, 0x5F]));
        assert_eq!(sanitise_gaiji_byte(0x20), None);
        let gaiji = pua_to_gaiji("\"\\").unwrap();
        assert_eq!(gaiji, vec![0x81, 0x68, 0x81, 0x5F]);
    }

    #[test]
    fn converts_pua_to_expected_gaiji_bytes() {
        assert_eq!(pua_to_gaiji("\u{E000}").unwrap(), vec![0xF0, 0x40]);
        assert_eq!(pua_to_gaiji("\u{E03F}").unwrap(), vec![0xF0, 0x80]);
        assert!(pua_to_gaiji("—").is_ok());
    }

    #[test]
    fn same_path_is_safe_for_compiler_output_already_at_destination() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(same_path(&manifest, &manifest).unwrap());
    }

    #[test]
    fn preserves_utf8_org_files_instead_of_reencoding_them_as_cp932() {
        let input = "#resource 'SEEN0414.utf'\nSetLocalName (0, '日本語')";
        let (decoded, encoding) = decode_text_auto(input.as_bytes());
        assert_eq!(decoded, input);
        assert!(matches!(encoding, TextEncoding::Utf8));
    }

    /// Regression test for the tofu-box bug: U+0E5C..=U+0E7F and
    /// U+0E3B..=U+0E3E are unassigned Unicode code points with no glyph in
    /// any real font. If a garbage/binary byte sequence happens to decode
    /// into one of these, it must NOT be treated as a Thai character, or it
    /// ends up as a PUA-mapped ".notdef" box baked into the shipped font.
    #[test]
    fn rejects_unassigned_thai_code_points() {
        for cp in 0x0E5Cu32..=0x0E7F {
            let c = char::from_u32(cp).unwrap();
            assert!(!is_thai(c), "U+{cp:04X} is unassigned and must not be treated as Thai");
        }
        for cp in 0x0E3Bu32..=0x0E3E {
            let c = char::from_u32(cp).unwrap();
            assert!(!is_thai(c), "U+{cp:04X} is unassigned and must not be treated as Thai");
        }
        // Sanity: real, assigned Thai characters must still match.
        assert!(is_thai('ก')); // U+0E01
        assert!(is_thai('฿')); // U+0E3F Baht sign
        assert!(is_thai('๛')); // U+0E5B Khomut
    }

    /// Regression test for the "*กระห&" freeze bug: two different
    /// placeholders of different lengths must never produce a byte sequence
    /// where one is a substring of a longer run built from other
    /// placeholders' filler bytes. This test doesn't prove that in general
    /// (impossible without knowing final layout), but it does verify the
    /// concrete fix: filler bytes are no longer the same constant pair for
    /// every placeholder, so two placeholders of different counters produce
    /// different filler patterns.
    #[test]
    fn placeholder_filler_varies_by_counter() {
        let p1 = make_placeholder(0, 8).unwrap();
        let p2 = make_placeholder(1, 8).unwrap();
        // Heads differ (guaranteed by construction) ...
        assert_ne!(p1[0..2], p2[0..2]);
        // ... and with the fix, filler bytes differ across placeholders too,
        // instead of both being the constant `9A FC 9A FC` run from before.
        assert_ne!(
            p1[2..], p2[2..],
            "filler bytes must vary by counter to avoid cross-placeholder byte collisions"
        );
    }

    /// Regression test for the collision-safe byte-patch guard: a
    /// placeholder appearing more than once in the "compiled binary" must
    /// be detected so compile_scene can abort instead of patching blindly.
    #[test]
    fn count_bytes_detects_ambiguous_placeholder_matches() {
        let haystack = b"\x88\x40AAAA\x88\x40BBBB";
        let needle = b"\x88\x40";
        assert_eq!(count_bytes(haystack, needle), 2);
        assert_eq!(count_bytes(haystack, b"AAAA"), 1);
        assert_eq!(count_bytes(haystack, b"ZZZZ"), 0);
    }

    #[test]
    fn test_rlbabel_codegen_integration() {
        let codegen = rlbabel_codegen::RlBabelCodeGen::new();
        let input = "<0002> \\{\\m{B}}เธออีกแล้วเหรอ...?";
        let transformed = codegen.transform_dialogue_line(input).unwrap();
        assert!(transformed.starts_with("<0002> \\{\\m{B}}"));
        assert!(transformed.contains("เธอ"));
        assert!(transformed.contains("อีก"));
    }

    #[test]
    fn test_rlbabel_subroutine_generation() {
        let codegen = rlbabel_codegen::RlBabelCodeGen::new();
        let sub = codegen.generate_bytecode_subroutine();
        assert!(sub.contains("__rlb_go_textoutdisplay__"));
        assert!(sub.contains("CallDLL(1, 12,"));
        assert!(sub.contains("strout __rlb_buffer"));
    }

    #[test]
    fn test_rlbabel_org_transformation() {
        let codegen = rlbabel_codegen::RlBabelCodeGen::new();
        let org = "#resource 'SEEN0415.utf'\r\n#file 'SEEN0415.TXT'\r\n";
        let out = codegen.transform_org_content(org, "SEEN0415", "utf", "SEEN0415_temp.utf");
        assert!(out.contains("#load 'rlBabel'"));
        assert!(out.contains("#resource 'SEEN0415_temp.utf'"));
        assert!(out.contains("#file 'SEEN0415_temp.TXT'"));
    }

    #[test]
    fn test_rlbabel_dictionary_custom_insertion() {
        let mut dict = rlbabel_codegen::ThaiDictionary::new();
        dict.insert("สวัสดี");
        dict.insert("ชาวโลก");
        assert_eq!(dict.len(), 2);
        let tokens = dict.segment("สวัสดีชาวโลก");
        assert_eq!(tokens, vec!["สวัสดี", "ชาวโลก"]);
        let formatted = dict.insert_break_tokens("สวัสดีชาวโลก", "/");
        assert_eq!(formatted, "สวัสดี/ชาวโลก");
    }
}


/// Automated CI/CD build routine for GitHub Actions workflows.
/// Validates assets in the local workspace, builds font and Seen.txt non-interactively,
/// and exits with a clean status code without opening prompts or touching external Steam paths.
/// `audit [SCENE] [--fix]` -- structural check of the translated resources.
///
/// Without `--fix` it only reports. With `--fix` it rewrites each damaged file
/// in place after saving a `.pre-audit.bak` next to it.
/// `regen-org`: rebuild the named scenes' `.org` so they carry `#line`.
fn run_regen_org(
    root: &Path,
    scenes: Vec<String>,
    apply: bool,
    decompiled_dir: Option<PathBuf>,
) -> Result<()> {
    let decompiled = resolve_decompiled_dir(root, decompiled_dir)?;
    let kprl = tool_path(None, root, &["kprl16.exe", "kprl.exe"])?;
    let kfn = tool_path(None, root, &["reallive.kfn"])?;
    // Always the pristine container: regenerating from our own Seen.txt would
    // disassemble the Thai we just compiled into it.
    let baseline = root.join("UTF").join("backup").join("Seen.txt");
    if !baseline.exists() {
        return Err(format!(
            "baseline container not found at {} - it is the build baseline every \
             regeneration reads from",
            baseline.display()
        )
        .into());
    }

    let mut refused = 0usize;
    for name in &scenes {
        let scene = name.trim().to_ascii_uppercase();
        let outcome = scene_tools::regen_org(
            &scene, &kprl, &kfn, &baseline, &decompiled, root, apply,
        )?;
        match outcome.refused {
            Some(reason) => {
                refused += 1;
                ui::say_warn(&format!("{}: {reason}", outcome.scene));
            }
            None => {
                let note = if outcome.font_changes.is_empty() {
                    String::new()
                } else {
                    let mut seen: Vec<(u32, u32)> = outcome.font_changes.clone();
                    seen.sort_unstable();
                    seen.dedup();
                    format!(
                        ", font size {}",
                        seen.iter()
                            .map(|(a, b)| format!("{a}->{b}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                println!(
                    "  {}: {}{} #line directive(s){note}",
                    outcome.scene,
                    if apply { "replaced, " } else { "OK, would add " },
                    outcome.line_directives
                );
            }
        }
    }
    println!("\n{}", if apply { "APPLIED" } else { "DRY RUN" });
    if refused > 0 {
        return Err(format!("{refused} scene(s) refused - nothing was replaced for those").into());
    }
    Ok(())
}

/// `queue`: list the untranslated scenes, smallest first.
#[allow(clippy::too_many_arguments)]
fn run_queue(
    root: &Path,
    limit: usize,
    all: bool,
    done: bool,
    json: Option<PathBuf>,
    decompiled_dir: Option<PathBuf>,
    reference_dir: Option<PathBuf>,
) -> Result<()> {
    let _ = reference_dir; // kept for CLI compatibility; no reference is needed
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
        println!(
            "BLOCKED - the compiler packs these through untouched, so translating them does nothing:"
        );
        println!(
            "  {}",
            blocked.iter().map(|r| r.scene.as_str()).collect::<Vec<_>>().join(", ")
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
                "no pristine resource folder found (looked for UTF-Original/ under {}). \
                 Pass --reference-dir.",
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
                    "{scene}: {} empty dialogue slot(s) {:?} -- rlc would delete those text \
statements",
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
                    "{scene}: {} slot(s) {:?} end with a dangling `\\` -- rlc emits a raw 0x5C \
that escapes the string's closing quote and desyncs the VM",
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
            "resource audit failed -- run the same command with --fix, or repair the listed \
slots by hand (put `\\ ` in them)"
                .into(),
        );
    }
    Ok(())
}

pub fn run_github_ci_build(root: &Path) -> Result<()> {
    ui::say_header("============================================================");
    ui::say_header("  CLANNAD Thai Patch — Automated GitHub Actions CI/CD Build");
    ui::say_header("============================================================");

    let seen_template = root.join("Seen.txt");
    let base_font = if root.join("Rust-Tool").join("migmix-1m-regular.ttf").is_file() {
        root.join("Rust-Tool").join("migmix-1m-regular.ttf")
    } else if root.join("migmix-1m-regular.ttf").is_file() {
        root.join("migmix-1m-regular.ttf")
    } else {
        root.join("Build-Font").join("migmix-1m-regular.ttf")
    };
    let mapping_file = root.join("Rust-Tool").join("thai_pua_mapping.json");
    let decompiled_dir = root.join("UTF").join("decompiled_go");

    ui::say_info(&format!("Checking repository root: {}", root.display()));

    // Always start from the pristine baseline, overwriting any Seen.txt left
    // by a previous run. Reusing that output as the template made the build
    // non-idempotent: run one patched the baseline, run two patched run one's
    // result, and the file drifted a little further every time. CI never
    // noticed because each job starts from a fresh checkout, but the drift is
    // real for anyone building locally.
    let backup_seen = root.join("UTF").join("backup").join("Seen.txt");
    if !backup_seen.is_file() {
        return Err(format!(
            "Baseline Seen.txt required for the build is missing: {}",
            backup_seen.display()
        )
        .into());
    }
    fs::copy(&backup_seen, &seen_template)?;
    ui::say_ok(&format!(
        "Baseline Seen.txt: {} ({} bytes)",
        backup_seen.display(),
        fs::metadata(&backup_seen)?.len()
    ));

    if !base_font.is_file() {
        return Err(format!("Base font not found at: {}", base_font.display()).into());
    } else {
        ui::say_ok(&format!("Found base game font: {}", base_font.display()));
    }

    if !mapping_file.is_file() {
        return Err(format!("Mapping table not found at: {}", mapping_file.display()).into());
    } else {
        ui::say_ok(&format!("Found PUA mapping table: {}", mapping_file.display()));
    }

    if !decompiled_dir.is_dir() {
        return Err(format!("Decompiled scenes directory not found at: {}", decompiled_dir.display()).into());
    } else {
        ui::say_ok(&format!("Found decompiled scenes directory: {}", decompiled_dir.display()));
    }

    // Step 1: Update/Build Font
    ui::say_header("\n[CI Step 1/3] Generating Thai Vector Font (DFRule71.ttf)...");
    let output_font = root.join("DFRule71.ttf");
    // Prefer the Thai face bundled with the repository. CI runs on a clean
    // Windows image with no game and no extra fonts installed, so anything not
    // committed here simply is not available to it - and until this lookup
    // existed the build silently fell back to Tahoma, shipping releases drawn
    // in a different typeface from the one actually play-tested (the project
    // moved to Sainaka Bold on 2026-09-11, calibrated at 1.378x). Redistributing
    // it is allowed: see Rust-Tool/FONT-LICENSE-Sainaka.txt (SIL OFL 1.1).
    let thai_font = [
        root.join("Rust-Tool").join("Sainaka-Bold.ttf"),
        root.join("Sainaka-Bold.ttf"),
        PathBuf::from(r"C:\Windows\Fonts\Sainaka-Bold.ttf"),
        PathBuf::from(r"C:\Windows\Fonts\tahoma.ttf"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .ok_or("no Thai source font found (expected Rust-Tool/Sainaka-Bold.ttf)")?;
    ui::say_info(&format!("Thai source font: {}", thai_font.display()));
    font_patcher::update_font(
        root,
        Some(base_font),
        output_font.clone(),
        "DFRuLei-W7",
        Some(thai_font),
        1.25,
        1.25,
        0.60,
    )?;
    ui::say_ok(&format!("Generated CI font artifact: {}", output_font.display()));

    // Step 2: Compile Scenes
    ui::say_header("\n[CI Step 2/3] Compiling All Translated Scenes into Seen.txt...");
    let compiler = tool_path(None, root, &["rlc2026.exe", "rlc.exe"])?;
    let kprl = tool_path(None, root, &["kprl16.exe", "kprl.exe"])?;
    let kfn = tool_path(None, root, &["reallive.kfn"])?;

    let opt = CompileOptions {
        root: root.to_path_buf(),
        decompiled: decompiled_dir.clone(),
        compiler,
        kprl,
        kfn,
        seen: seen_template.clone(),
        mapping: load_mapping(&mapping_file)?,
        mapping_path: mapping_file,
        game_dir: None,
        // CI has the pristine resources checked out next to the project, so the
        // structural audit runs there too -- a broken slot must fail the build.
        reference_dir: resource_audit::find_reference_dir(root, None),
        skip_audit: false,
        gameexe: game_rules::gameexe_ini_path(root, None),
    };

    let mut scenes = Vec::new();
    let system_subroutines = PRESERVE_GENUINE_BYTECODE;
    for entry in fs::read_dir(&opt.decompiled)? {
        let path = entry?.path();
        let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or_default();
        let stem_upper = stem.to_ascii_uppercase();
        if matches!(
            path.extension().and_then(OsStr::to_str),
            Some("sjs") | Some("utf")
        ) && !stem.contains('_')
            && !system_subroutines.contains(&stem_upper.as_str())
            && contains_thai(&read_utf8_lossy(&path)?)
        {
            scenes.push(stem.to_string());
        }
    }
    scenes.sort();
    scenes.dedup();

    let total = scenes.len();
    let mut ok = 0;
    let mut failed = Vec::new();
    for scene in scenes {
        match compile_scene(&opt, &scene) {
            Ok(()) => ok += 1,
            Err(e) => {
                ui::say_err(&format!("{scene}: {e}"));
                failed.push((scene, e.to_string()));
            }
        }
    }

    // Step 3: Verification
    ui::say_header("\n[CI Step 3/3] Verification & Artifact Validation...");
    println!("  Compiled: {ok}/{total} translated scenes.");
    if ok != total || !failed.is_empty() {
        return Err(format!("{}/{} scenes failed CI build", failed.len(), total).into());
    }

    ui::say_ok("CI/CD Build Finished Successfully with 0 errors!");
    println!("============================================================\n");
    Ok(())
}
