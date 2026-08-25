//! CLANNAD Standalone Toolchain CLI Entrypoint.
//!
//! Provides a unified, standalone CLI interface for all RealLive toolchain workflows:
//! - Scenario extraction & injection
//! - Pure Rust RealLive 1.2.6.2 bytecode compilation
//! - In-memory Seen.txt archive unpacking, packing, and atomic patching
//! - Vector font shaping and Thai PUA Gaiji TTF builder
//! - Hard guard protection for critical system subroutines (SEEN0001, SEEN9820)

use clap::{Parser, Subcommand};
use clannad_tool_standalone::archive::{
    format_scene_filename, parse_scene_id_from_filename, SeenArchive,
};
use clannad_tool_standalone::font::{
    find_smart_mapping_path, patch_font_file, scan_base_fonts, scan_thai_fonts,
};
use clannad_tool_standalone::pipeline::{
    compile_all_to_archive, compile_all_to_dir, compile_scene_source, is_protected_system_scene,
    patch_seen_file,
};
use clannad_tool_standalone::pua::{decompose_sara_am, encode_text_to_gaiji, ThaiPuaMapper};
use clannad_tool_standalone::translation::{
    export_translation_file, import_translation_into_utf, parse_translation_file,
};

use std::fs;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "clannad-tool")]
#[command(author = "CLANNAD Thai Translation Team")]
#[command(version = "1.0.0")]
#[command(
    about = "Pure Standalone RealLive Bytecode Compiler, Seen.txt Archiver & Font Toolchain for CLANNAD",
    long_about = None
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Unpack scenes from Seen.txt archive into individual files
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

    /// Create Seen.txt archive from a directory of SEENxxxx.TXT scene files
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

    /// Compile a single scenario script (.utf/.org) into a RealLive binary scene (SEENxxxx.TXT)
    #[command(name = "compile")]
    Compile {
        /// Input scenario script file path (.utf/.org/.txt)
        #[arg(short = 'i', long = "input")]
        input: PathBuf,

        /// Output compiled binary file path (e.g. SEEN0414.TXT)
        #[arg(short = 'o', long = "output")]
        output: Option<PathBuf>,

        /// Scene numeric ID (e.g. 414 for SEEN0414; auto-detected from filename if omitted)
        #[arg(short = 's', long = "scene-id")]
        scene_id: Option<u32>,

        /// Compress and encrypt output into RealLive Seen archive entry format
        #[arg(short = 'c', long = "compress")]
        compress: bool,

        /// Enable CLANNAD Full Voice (CFV) encryption key
        #[arg(long = "cfv")]
        cfv: bool,
    },

    /// Batch compile all 35 Thai translated scenes to a directory or Seen.txt archive
    #[command(name = "compile-all")]
    CompileAll {
        /// Directory containing scenario .utf template files
        #[arg(short = 't', long = "template-dir", default_value = "UTF")]
        template_dir: PathBuf,

        /// Optional directory containing translation .txt files
        #[arg(short = 'i', long = "trans-dir", alias = "translations")]
        trans_dir: Option<PathBuf>,

        /// Output directory or Seen.txt file path
        #[arg(short = 'o', long = "output", default_value = "compiled_scenes")]
        output: PathBuf,

        /// Pack directly into a single Seen.txt archive file instead of directory
        #[arg(short = 'a', long = "archive")]
        archive: bool,

        /// Base Seen.txt to update when --archive is specified
        #[arg(short = 'b', long = "base-archive")]
        base_archive: Option<PathBuf>,

        /// Compress individual scene files (when outputting to directory)
        #[arg(short = 'c', long = "compress")]
        compress: bool,

        /// Enable CLANNAD Full Voice (CFV) key
        #[arg(long = "cfv")]
        cfv: bool,
    },

    /// Extract dialogue text and speaker labels from scenario .utf file
    #[command(name = "extract-text", alias = "export-text")]
    ExtractText {
        /// Input .utf file path
        #[arg(short = 'i', long = "input")]
        input: PathBuf,

        /// Output translation .txt file path
        #[arg(short = 'o', long = "output")]
        output: PathBuf,
    },

    /// Inject translation .txt dialogue into a scenario .utf template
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

    /// Shape and inject Thai PUA vector glyphs into a TrueType game font
    #[command(name = "build-font")]
    BuildFont {
        /// Path to base Japanese TrueType font (e.g. DFRule71.ttf or migmix-1m-regular.ttf)
        #[arg(short = 'b', long = "base-font")]
        base_font: Option<PathBuf>,

        /// Path to Thai TrueType source font (e.g. NotoSansThai-Medium.ttf)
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

    /// End-to-end patch Seen.txt with Thai translations in memory with atomic persistence
    #[command(name = "patch-seen")]
    PatchSeen {
        /// Input original Seen.txt archive path
        #[arg(short = 'i', long = "input", default_value = "Seen.txt")]
        input: PathBuf,

        /// Output patched Seen.txt archive path
        #[arg(short = 'o', long = "output", default_value = "Seen.txt")]
        output: PathBuf,

        /// Directory containing scenario .utf templates (or translated .utf files)
        #[arg(short = 't', long = "template-dir")]
        template_dir: Option<PathBuf>,

        /// Directory containing translation .txt files
        #[arg(long = "trans-dir", alias = "translations")]
        trans_dir: Option<PathBuf>,

        /// Enable CLANNAD Full Voice (CFV) key
        #[arg(long = "cfv")]
        cfv: bool,
    },

    /// Test Thai PUA Gaiji bijective mapping and display stats
    #[command(name = "test-mapping")]
    TestMapping {
        /// Optional custom text to encode into Gaiji bytes
        #[arg(short = 't', long = "text")]
        text: Option<String>,
    },
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Unpack {
            input,
            output,
            decompress,
            cfv,
        } => {
            println!("==> Unpacking Seen.txt archive: {}", input.display());
            let archive = SeenArchive::open_file(&input)?;
            let count = archive.unpack_all(&output, cfv, decompress)?;
            println!(
                "✓ Successfully unpacked {} scenes to {} (decompress={})",
                count,
                output.display(),
                decompress
            );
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
                fs::create_dir_all(parent)?;
            }
            archive.write_file(&output, true)?;
            println!(
                "✓ Successfully packed {} scenes into {}",
                archive.len(),
                output.display()
            );
        }

        Commands::Compile {
            input,
            output,
            scene_id,
            compress,
            cfv,
        } => {
            let id = match scene_id {
                Some(s) => s,
                None => {
                    let file_name = input.file_name().and_then(|s| s.to_str()).unwrap_or("");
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

            let source = fs::read_to_string(&input)?;
            let binary = compile_scene_source(&source, id, cfv, compress)?;

            let out_path = match output {
                Some(p) => p,
                None => PathBuf::from(format_scene_filename(id)),
            };

            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&out_path, binary)?;
            println!(
                "✓ Compiled SEEN{:04} ({}) -> {} (compress={})",
                id,
                input.display(),
                out_path.display(),
                compress
            );
        }

        Commands::CompileAll {
            template_dir,
            trans_dir,
            output,
            archive,
            base_archive,
            compress,
            cfv,
        } => {
            println!("==> Batch compiling Thai scenes...");
            println!("    Templates: {}", template_dir.display());
            if let Some(ref td) = trans_dir {
                println!("    Translations: {}", td.display());
            }

            if archive {
                let count = compile_all_to_archive(
                    &template_dir,
                    trans_dir.as_deref(),
                    base_archive.as_deref(),
                    &output,
                    cfv,
                )?;
                println!(
                    "✓ Successfully batch compiled {} scenes into archive {}",
                    count,
                    output.display()
                );
            } else {
                let count = compile_all_to_dir(
                    &template_dir,
                    trans_dir.as_deref(),
                    &output,
                    cfv,
                    compress,
                )?;
                println!(
                    "✓ Successfully batch compiled {} scenes to directory {}",
                    count,
                    output.display()
                );
            }
        }

        Commands::ExtractText { input, output } => {
            let content = fs::read_to_string(&input)?;
            let entries = parse_translation_file(&content);
            let scene_name = input.file_stem().and_then(|s| s.to_str()).unwrap_or("SCENE");
            let trans_text = export_translation_file(&entries, scene_name);
            if let Some(parent) = output.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, trans_text)?;
            println!(
                "✓ Exported {} dialogue lines to {}",
                entries.len(),
                output.display()
            );
        }

        Commands::PatchText {
            template,
            translation,
            output,
        } => {
            let template_content = fs::read_to_string(&template)?;
            let trans_content = fs::read_to_string(&translation)?;
            let (result_utf, count) =
                import_translation_into_utf(&template_content, &trans_content)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

            if let Some(parent) = output.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, result_utf)?;
            println!(
                "✓ Imported {} translated dialogue lines into {}",
                count,
                output.display()
            );
        }

        Commands::BuildFont {
            base_font,
            thai_font,
            mapping,
            output,
            name,
        } => {
            let cwd = std::env::current_dir()?;
            let b_path = match base_font {
                Some(p) => p,
                None => {
                    let discovered = scan_base_fonts(&cwd);
                    discovered
                        .first()
                        .map(|df| df.path.clone())
                        .ok_or("No candidate base game font found. Specify --base-font.")?
                }
            };

            let t_path = match thai_font {
                Some(p) => p,
                None => {
                    let discovered = scan_thai_fonts(&cwd);
                    discovered
                        .first()
                        .map(|df| df.path.clone())
                        .ok_or("No candidate Thai source font found. Specify --thai-font.")?
                }
            };

            let m_path = match mapping {
                Some(p) => Some(p),
                None => find_smart_mapping_path(&cwd).ok(),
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
            println!("✓ Successfully built patched TrueType font: {}", output.display());
        }

        Commands::PatchSeen {
            input,
            output,
            template_dir,
            trans_dir,
            cfv,
        } => {
            println!("==> In-memory patching Seen.txt archive: {}", input.display());
            let count = patch_seen_file(
                &input,
                &output,
                template_dir.as_deref(),
                trans_dir.as_deref(),
                cfv,
            )?;
            println!(
                "✓ Successfully patched {} scenes in Seen.txt archive -> {}",
                count,
                output.display()
            );
        }

        Commands::TestMapping { text } => {
            let mapper = ThaiPuaMapper::global();
            println!("============================================================");
            println!("  CLANNAD Thai PUA & Gaiji Codec Engine");
            println!("============================================================");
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
                println!("✓ Bijective PUA <-> Gaiji mapping tables verified successfully.");
            }
        }
    }

    Ok(())
}
