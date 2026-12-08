use std::ffi::OsStr;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use clannad_tool_standalone::font::{find_smart_mapping_path, scan_thai_fonts};
use clannad_tool_standalone::pua::ThaiPuaMapper;
use clannad_tool_standalone::{game_rules, ui};

use crate::{Cli, Commands, Result};

fn prompt(msg: &str, default: &str) -> String {
    if default.is_empty() {
        print!("  {} ", ui::bold(&format!("{msg}:")));
    } else {
        print!(
            "  {} {} ",
            ui::bold(msg),
            ui::muted(&format!("[{default}]:"))
        );
    }
    let _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => return default.to_string(),
        Ok(_) => {}
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        default.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Prompts for a file/folder path and strips matching surrounding quotes
/// (so drag-and-drop paths from Windows Explorer work directly).
fn prompt_path(msg: &str, default: &str) -> String {
    let raw = prompt(msg, default);
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed[1..trimmed.len() - 1].trim().to_string()
    } else {
        trimmed.to_string()
    }
}

fn confirm(msg: &str) -> bool {
    let ans = prompt(&format!("{msg} (y/N)"), "n");
    matches!(ans.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn base_cli(command: Commands) -> Cli {
    Cli {
        root: PathBuf::from("."),
        game_dir: None,
        github: false,
        command: Some(command),
    }
}

fn default_seen_display() -> String {
    let root = PathBuf::from(".");
    if let Some(gd) = game_rules::discover_game_dir(&root, None, false) {
        if let Ok(out_dir) = game_rules::workspace_output_dir(&root, Some(&gd)) {
            let candidate = out_dir.join("Seen.txt");
            if candidate.is_file() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    "Seen.txt".to_string()
}

fn count_utf_scenes(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| {
                    let p = e.path();
                    p.is_file()
                        && p.extension()
                            .and_then(OsStr::to_str)
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("utf"))
                })
                .count()
        })
        .unwrap_or(0)
}

fn clean_display(p: &Path) -> String {
    let s = p.display().to_string();
    s.trim_start_matches(r"\\?\").to_string()
}

fn print_banner() {
    println!();
    println!(
        "{}",
        ui::brand("╔══════════════════════════════════════════════════════════════════╗")
    );
    println!(
        "{}  {}  {}",
        ui::brand("║"),
        ui::bold("CLANNAD Thai Patch Tool  ·  Pure Rust Standalone v1.0.0       "),
        ui::brand("║")
    );
    println!(
        "{}  {}  {}",
        ui::brand("║"),
        ui::accent("Created by Focal Studio                                       "),
        ui::brand("║")
    );
    println!(
        "{}  {}  {}",
        ui::brand("║"),
        ui::muted("Zero rldev-tools · Native Bytecode, Font & G00 Image Engine   "),
        ui::brand("║")
    );
    println!(
        "{}",
        ui::brand("╚══════════════════════════════════════════════════════════════════╝")
    );
}

fn print_workspace_status() {
    let root = PathBuf::from(".");
    let game_dir = game_rules::discover_game_dir(&root, None, false);
    let game_label = match &game_dir {
        Some(gd) => ui::ok(&clean_display(gd)),
        None => ui::warn("Not detected (set via --game-dir when ready)"),
    };

    let utf_dir = if root.join("UTF").join("decompiled_go").is_dir() {
        Some(root.join("UTF").join("decompiled_go"))
    } else if root.join("decompiled_go").is_dir() {
        Some(root.join("decompiled_go"))
    } else {
        None
    };
    let scripts_label = match utf_dir {
        Some(dir) => ui::ok(&format!(
            "{} ({} .utf scenes)",
            clean_display(&dir),
            count_utf_scenes(&dir)
        )),
        None => ui::muted("Not present in current directory"),
    };

    let thai_font = scan_thai_fonts(&root).into_iter().next();
    let font_label = match thai_font {
        Some(f) => format!(
            "{} {}",
            ui::ok(&f.name),
            ui::muted(&format!("({})", clean_display(&f.path)))
        ),
        None => ui::warn("No Thai source font found"),
    };

    let mapping_label = match find_smart_mapping_path(&root) {
        Ok(mp) => {
            let count = fs::read_to_string(&mp)
                .ok()
                .and_then(|s| ThaiPuaMapper::from_json_str(&s).ok())
                .map(|m| m.len())
                .unwrap_or_else(|| ThaiPuaMapper::global().len());
            format!(
                "{} {}",
                ui::ok(&format!("{count} clusters")),
                ui::muted(&format!("({})", clean_display(&mp)))
            )
        }
        Err(_) => ui::info(&format!(
            "Bundled ({} clusters)",
            ThaiPuaMapper::global().len()
        )),
    };

    println!("  {} {}", ui::muted("Game Dir :"), game_label);
    println!("  {} {}", ui::muted("Scripts  :"), scripts_label);
    println!("  {} {}", ui::muted("Thai Font:"), font_label);
    println!("  {} {}", ui::muted("Mapping  :"), mapping_label);
    println!(
        "  {}",
        ui::muted("Tip: Drag & drop files/folders at prompts · Run with --help for CLI flags")
    );
}

fn menu_item(n: &str, label: &str, hint: &str) {
    println!(
        "    {} {:<36} {}",
        ui::num(&format!("[{:>2}]", n)),
        label,
        ui::muted(hint)
    );
}

fn print_menu() {
    println!();
    println!(
        "  {}",
        ui::section("── Build & Font ──────────────────────────────────────────────────")
    );
    menu_item("1", "Compile ALL Thai scenes", "(compile-all)");
    menu_item("2", "Compile ONE scene", "(compile SEENxxxx)");
    menu_item(
        "3",
        "Update / patch Thai font",
        "(FukoFont-Regular #1 -> vn\\Font)",
    );
    menu_item("4", "Full Rebuild", "(Update Font + Compile All)");

    println!();
    println!(
        "  {}",
        ui::section("── Mapping & Text Tools ──────────────────────────────────────────")
    );
    menu_item("5", "Check mapping coverage", "(stats)");
    menu_item("6", "Fix missing mapping entries", "(stats --fix)");
    menu_item("7", "Encode a text file", "(Thai -> PUA)");
    menu_item("8", "Decode a text file", "(PUA -> Thai)");
    menu_item("9", "Show file-handling safety rules", "(rules)");

    println!();
    println!(
        "  {}",
        ui::section("── Translation QA & Progress ─────────────────────────────────────")
    );
    menu_item("10", "Audit translated scenes", "(audit)");
    menu_item("11", "Repair translated scenes", "(audit --fix)");
    menu_item("12", "Translation progress queue", "(queue)");

    println!();
    println!(
        "  {}",
        ui::section("── Image (G00 <-> PNG) & Verification ────────────────────────────")
    );
    menu_item("13", "Convert G00 -> PNG", "(Single / Batch + XML out)");
    menu_item("14", "Convert PNG -> G00", "(Single / Batch + XML folder)");
    menu_item("15", "Verify Seen.txt bytecode", "(verify-bytecode)");

    println!();
    println!(
        "    {} {} {}",
        ui::num("[16]"),
        ui::bold("Exit"),
        ui::muted("(or 'q' · 'cls' to clear screen)")
    );
    println!();
}

pub fn run_menu() -> Result<()> {
    print_banner();
    print_workspace_status();

    loop {
        print_menu();
        let choice = prompt("Select an option (1-16)", "16");
        println!();

        let outcome: Result<()> = match choice.trim().to_ascii_lowercase().as_str() {
            "1" => crate::execute(base_cli(Commands::CompileAll {
                seen: PathBuf::from("Seen.txt"),
                decompiled_dir: None,
                mapping: None,
                reference_dir: None,
                skip_audit: false,
                no_wrap: false,
                cfv: false,
                template_dir: None,
                trans_dir: None,
                output: None,
                archive: false,
                base_archive: None,
                compress: false,
            })),
            "2" => {
                let scene = prompt("Scene name or ID (e.g. SEEN0415)", "");
                if scene.is_empty() {
                    ui::say_warn("No scene name entered; skipping.");
                    Ok(())
                } else {
                    crate::execute(base_cli(Commands::Compile {
                        scene: Some(scene),
                        seen: PathBuf::from("Seen.txt"),
                        decompiled_dir: None,
                        mapping: None,
                        reference_dir: None,
                        skip_audit: false,
                        no_wrap: false,
                        cfv: false,
                        input: None,
                        output: None,
                        scene_id: None,
                        compress: false,
                    }))
                }
            }
            "3" => crate::execute(base_cli(Commands::UpdateFont {
                font_in: None,
                font_out: PathBuf::from("DFRule71.ttf"),
                font_name: "DFRuLei-W7".to_string(),
                thai_font: None,
                render_scale_x: 1.25,
                render_scale_y: 1.25,
                adv_scale: 0.60,
            })),
            "4" => {
                ui::say_header("\n[Step 1/2] Updating Thai Font...");
                crate::execute(base_cli(Commands::UpdateFont {
                    font_in: None,
                    font_out: PathBuf::from("DFRule71.ttf"),
                    font_name: "DFRuLei-W7".to_string(),
                    thai_font: None,
                    render_scale_x: 1.25,
                    render_scale_y: 1.25,
                    adv_scale: 0.60,
                }))?;
                ui::say_header("\n[Step 2/2] Compiling All Thai Scenes...");
                crate::execute(base_cli(Commands::CompileAll {
                    seen: PathBuf::from("Seen.txt"),
                    decompiled_dir: None,
                    mapping: None,
                    reference_dir: None,
                    skip_audit: false,
                    no_wrap: false,
                    cfv: false,
                    template_dir: None,
                    trans_dir: None,
                    output: None,
                    archive: false,
                    base_archive: None,
                    compress: false,
                }))
            }
            "5" => {
                let input = prompt_path("File or folder to scan", "UTF/decompiled_go");
                crate::execute(base_cli(Commands::Stats {
                    input: PathBuf::from(input),
                    mapping: None,
                    fix: false,
                }))
            }
            "6" => {
                let input = prompt_path("File or folder to scan", "UTF/decompiled_go");
                if confirm("This will add new entries to thai_pua_mapping.json. Continue?") {
                    crate::execute(base_cli(Commands::Stats {
                        input: PathBuf::from(input),
                        mapping: None,
                        fix: true,
                    }))
                } else {
                    println!("  Cancelled.");
                    Ok(())
                }
            }
            "7" => {
                let input = prompt_path("Input file (UTF-8 Thai text)", "");
                let output = prompt_path("Output file", "");
                if input.is_empty() || output.is_empty() {
                    ui::say_warn("Both an input and output path are required; skipping.");
                    Ok(())
                } else {
                    crate::execute(base_cli(Commands::Encode {
                        input: PathBuf::from(input),
                        output: PathBuf::from(output),
                        mapping: None,
                    }))
                }
            }
            "8" => {
                let input = prompt_path("Input file (PUA-encoded text)", "");
                if input.is_empty() {
                    ui::say_warn("No input path entered; skipping.");
                    Ok(())
                } else {
                    crate::execute(base_cli(Commands::Decode {
                        input: PathBuf::from(input),
                        mapping: None,
                    }))
                }
            }
            "9" => {
                game_rules::print_rules();
                Ok(())
            }
            "10" => {
                let scene = prompt("Scene to audit (blank = every scene)", "");
                crate::execute(base_cli(Commands::Audit {
                    scene: (!scene.is_empty()).then_some(scene),
                    decompiled_dir: None,
                    reference_dir: None,
                    fix: false,
                }))
            }
            "11" => {
                let scene = prompt("Scene to repair (blank = every scene)", "");
                if confirm(
                    "This rewrites the .utf resource(s) in place (a .pre-audit.bak is kept). \
Continue?",
                ) {
                    crate::execute(base_cli(Commands::Audit {
                        scene: (!scene.is_empty()).then_some(scene),
                        decompiled_dir: None,
                        reference_dir: None,
                        fix: true,
                    }))
                } else {
                    println!("  Cancelled.");
                    Ok(())
                }
            }
            "12" => crate::execute(base_cli(Commands::Queue {
                limit: 40,
                all: false,
                done: false,
                json: None,
                decompiled_dir: None,
                reference_dir: None,
            })),
            "13" => {
                ui::say_header("── Convert G00 -> PNG ──");
                let input = prompt_path("Input .g00 file or folder", "");
                if input.is_empty() {
                    ui::say_warn("No input path entered; skipping.");
                    Ok(())
                } else {
                    let in_path = PathBuf::from(&input);
                    let is_dir = in_path.is_dir();
                    let recursive = if is_dir {
                        confirm("Include subdirectories (recursive)?")
                    } else {
                        false
                    };
                    let output = prompt_path(
                        "Output .png file or folder (Enter = same location)",
                        "",
                    );
                    let out_opt = (!output.is_empty()).then(|| PathBuf::from(&output));
                    let xml_ans = prompt_path(
                        "XML metadata folder/file (Enter = next to PNG, 'xml' = <out>/xml, 'none' = skip)",
                        "",
                    );
                    let (no_meta, meta) = if xml_ans.eq_ignore_ascii_case("none") {
                        (true, None)
                    } else if xml_ans.eq_ignore_ascii_case("xml") {
                        let base_out = if is_dir {
                            out_opt.clone().unwrap_or_else(|| in_path.clone())
                        } else {
                            out_opt
                                .as_deref()
                                .and_then(|p| if p.is_dir() { Some(p) } else { p.parent() })
                                .map(Path::to_path_buf)
                                .unwrap_or_else(|| {
                                    in_path
                                        .parent()
                                        .unwrap_or_else(|| Path::new("."))
                                        .to_path_buf()
                                })
                        };
                        (false, Some(base_out.join("xml")))
                    } else if xml_ans.is_empty() {
                        (false, None)
                    } else {
                        (false, Some(PathBuf::from(&xml_ans)))
                    };

                    println!(
                        "  {} {} | XML: {}",
                        ui::info("Mode:"),
                        if is_dir { "Batch" } else { "Single" },
                        if no_meta {
                            "Disabled".to_string()
                        } else {
                            meta.as_ref()
                                .map(|p| clean_display(p))
                                .unwrap_or_else(|| "Next to PNG".to_string())
                        }
                    );
                    crate::execute(base_cli(Commands::G00ToPng {
                        input: in_path,
                        output: out_opt,
                        batch: is_dir,
                        recursive,
                        meta,
                        no_meta,
                        jobs: 0,
                    }))
                }
            }
            "14" => {
                ui::say_header("── Convert PNG -> G00 ──");
                let input = prompt_path("Input .png file or folder", "");
                if input.is_empty() {
                    ui::say_warn("No input path entered; skipping.");
                    Ok(())
                } else {
                    let in_path = PathBuf::from(&input);
                    let is_dir = in_path.is_dir();
                    let recursive = if is_dir {
                        confirm("Include subdirectories (recursive)?")
                    } else {
                        false
                    };
                    let output = prompt_path(
                        "Output .g00 file or folder (Enter = same location)",
                        "",
                    );
                    let default_xml_dir = if is_dir {
                        let sub = in_path.join("xml");
                        if sub.is_dir() {
                            Some(clean_display(&sub))
                        } else {
                            None
                        }
                    } else {
                        in_path.parent().and_then(|p| {
                            let sub = p.join("xml");
                            sub.is_dir().then(|| clean_display(&sub))
                        })
                    };
                    let xml_default = default_xml_dir.as_deref().unwrap_or("auto");
                    let xml_ans = prompt_path(
                        "XML metadata folder/file (drag & drop path, 'auto', or 'none')",
                        xml_default,
                    );
                    let (no_meta, meta) = if xml_ans.eq_ignore_ascii_case("none") {
                        (true, None)
                    } else if xml_ans.is_empty() || xml_ans.eq_ignore_ascii_case("auto") {
                        (false, None)
                    } else {
                        (false, Some(PathBuf::from(&xml_ans)))
                    };
                    let format = prompt("G00 format (auto / 0 / 1 / 2)", "auto");
                    let compress = confirm("Enable LZSS compression for Format 2?");

                    println!(
                        "  {} {} | Format: {} | XML: {}",
                        ui::info("Mode:"),
                        if is_dir { "Batch" } else { "Single" },
                        format,
                        if no_meta {
                            "Disabled".to_string()
                        } else {
                            meta.as_ref()
                                .map(|p| clean_display(p))
                                .unwrap_or_else(|| "Auto (sibling or <dir>\\xml)".to_string())
                        }
                    );
                    crate::execute(base_cli(Commands::PngToG00 {
                        input: in_path,
                        output: (!output.is_empty()).then_some(PathBuf::from(output)),
                        format,
                        batch: is_dir,
                        recursive,
                        meta,
                        no_meta,
                        compress,
                        jobs: 0,
                    }))
                }
            }
            "15" => {
                let def_seen = default_seen_display();
                let input = prompt_path("Seen.txt archive path", &def_seen);
                let scene_str = prompt("Specific scene number (blank = all scenes)", "");
                let scene = if scene_str.is_empty() {
                    None
                } else {
                    match scene_str
                        .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                        .parse::<u32>()
                    {
                        Ok(id) => Some(id),
                        Err(_) => {
                            ui::say_warn("Invalid scene number; verifying all scenes.");
                            None
                        }
                    }
                };
                crate::execute(base_cli(Commands::VerifyBytecode {
                    input: PathBuf::from(input),
                    cfv: false,
                    scene,
                }))
            }
            "cls" | "clear" => {
                print!("\u{1b}[2J\u{1b}[H");
                let _ = io::stdout().flush();
                print_banner();
                print_workspace_status();
                Ok(())
            }
            "16" | "" | "q" | "quit" | "exit" => {
                println!(
                    "  {} — {}",
                    ui::brand("Thank you for using CLANNAD Thai Patch Tool"),
                    ui::accent("Focal Studio")
                );
                return Ok(());
            }
            other => {
                ui::say_warn(&format!("Unrecognized option: {other}"));
                Ok(())
            }
        };

        if let Err(e) = outcome {
            ui::say_err(&e.to_string());
        }
    }
}

/// Keeps the console window open after a double-click launch so the user
/// can actually read the output instead of it flashing shut.
pub fn pause_before_exit() {
    println!();
    print!("  {}", ui::muted("Press Enter to close this window..."));
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
}
