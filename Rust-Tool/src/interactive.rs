use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use crate::{Cli, Commands, Result};

fn prompt(msg: &str, default: &str) -> String {
    if default.is_empty() {
        print!("{msg}: ");
    } else {
        print!("{msg} [{default}]: ");
    }
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_err() {
        return default.to_string();
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        default.to_string()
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

pub fn run_menu() -> Result<()> {
    crate::ui::say_header("========================================");
    crate::ui::say_header(" CLANNAD Thai Patch Tool - Interactive Menu");
    crate::ui::say_header("========================================");
    println!("(Launched with no arguments - showing a menu instead of the command line.");
    println!(" Run with --help from a terminal for the full flag-driven interface.)\n");

    loop {
        println!();
        println!("  1) Compile ALL Thai scenes (compile-all)");
        println!("  2) Compile ONE scene");
        println!("  3) Update / patch the Thai font");
        println!("  4) Full Rebuild (Update Font + Compile All)");
        println!("  5) Check mapping coverage (stats)");
        println!("  6) Fix missing mapping entries (stats --fix)");
        println!("  7) Encode a text file (Thai -> PUA)");
        println!("  8) Decode a text file (PUA -> Thai)");
        println!("  9) Show file-handling rules");
        println!("  10) Audit translated scenes (find empty dialogue slots)");
        println!("  11) Repair translated scenes (audit --fix)");
        println!("  12) Exit");
        let choice = prompt("Choose an option", "12");

        let outcome: Result<()> = match choice.as_str() {
            "1" => crate::execute(base_cli(Commands::CompileAll {
                seen: PathBuf::from("Seen.txt"),
                decompiled_dir: None,
                compiler: None,
                kprl: None,
                kfn: None,
                mapping: None,
                reference_dir: None,
                skip_audit: false,
            })),
            "2" => {
                let scene = prompt("Scene name (e.g. SEEN0415)", "");
                if scene.is_empty() {
                    crate::ui::say_warn("No scene name entered; skipping.");
                    Ok(())
                } else {
                    crate::execute(base_cli(Commands::Compile {
                        scene,
                        seen: PathBuf::from("Seen.txt"),
                        decompiled_dir: None,
                        compiler: None,
                        kprl: None,
                        kfn: None,
                        mapping: None,
                        reference_dir: None,
                        skip_audit: false,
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
                crate::ui::say_header("\n[Step 1/2] Updating Thai Font...");
                crate::execute(base_cli(Commands::UpdateFont {
                    font_in: None,
                    font_out: PathBuf::from("DFRule71.ttf"),
                    font_name: "DFRuLei-W7".to_string(),
                    thai_font: None,
                    render_scale_x: 1.25,
                    render_scale_y: 1.25,
                    adv_scale: 0.60,
                }))?;
                crate::ui::say_header("\n[Step 2/2] Compiling All Thai Scenes...");
                crate::execute(base_cli(Commands::CompileAll {
                    seen: PathBuf::from("Seen.txt"),
                    decompiled_dir: None,
                    compiler: None,
                    kprl: None,
                    kfn: None,
                    mapping: None,
                    reference_dir: None,
                    skip_audit: false,
                }))
            }
            "5" => {
                let input = prompt("File or folder to scan", "UTF/decompiled_go");
                crate::execute(base_cli(Commands::Stats {
                    input: PathBuf::from(input),
                    mapping: None,
                    fix: false,
                }))
            }
            "6" => {
                let input = prompt("File or folder to scan", "UTF/decompiled_go");
                if confirm("This will add new entries to thai_pua_mapping.json. Continue?") {
                    crate::execute(base_cli(Commands::Stats {
                        input: PathBuf::from(input),
                        mapping: None,
                        fix: true,
                    }))
                } else {
                    println!("Cancelled.");
                    Ok(())
                }
            }
            "7" => {
                let input = prompt("Input file (UTF-8 Thai text)", "");
                let output = prompt("Output file", "");
                if input.is_empty() || output.is_empty() {
                    crate::ui::say_warn("Both an input and output path are required; skipping.");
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
                let input = prompt("Input file (PUA-encoded text)", "");
                if input.is_empty() {
                    crate::ui::say_warn("No input path entered; skipping.");
                    Ok(())
                } else {
                    crate::execute(base_cli(Commands::Decode {
                        input: PathBuf::from(input),
                        mapping: None,
                    }))
                }
            }
            "9" => {
                crate::game_rules::print_rules();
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
                    println!("Cancelled.");
                    Ok(())
                }
            }
            "12" | "" | "q" | "quit" | "exit" => {
                println!("Goodbye!");
                return Ok(());
            }
            other => {
                crate::ui::say_warn(&format!("Unrecognized option: {other}"));
                Ok(())
            }
        };

        if let Err(e) = outcome {
            crate::ui::say_err(&e.to_string());
        }
    }
}

/// Keeps the console window open after a double-click launch so the user
/// can actually read the output instead of it flashing shut.
pub fn pause_before_exit() {
    println!();
    print!("Press Enter to close this window...");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
}
