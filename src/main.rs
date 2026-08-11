use clap::{Parser, Subcommand};
use encoding_rs::SHIFT_JIS;
use serde::Deserialize;
use std::collections::HashMap;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(name = "clannad-thai-tool")]
#[command(about = "Standalone CLANNAD Thai script compiler (does not start Python)")]
struct Cli {
    /// Folder containing UTF/decompiled_go, thai_pua_mapping.json, and rldev-tools.
    #[arg(long, default_value = ".")]
    root: PathBuf,
    #[command(subcommand)]
    command: Commands,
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
    /// Report Thai clusters that do not exist in the mapping.
    Stats {
        input: PathBuf,
        #[arg(long)]
        mapping: Option<PathBuf>,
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
    decompiled: PathBuf,
    compiler: PathBuf,
    kprl: PathBuf,
    kfn: PathBuf,
    seen: PathBuf,
    mapping: Mapping,
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let root = absolute(&cli.root)?;
    match cli.command {
        Commands::Compile {
            scene,
            seen,
            decompiled_dir,
            compiler,
            kprl,
            kfn,
            mapping,
        } => {
            compile_scene(
                &compile_options(root, seen, decompiled_dir, compiler, kprl, kfn, mapping)?,
                &scene,
            )?;
        }
        Commands::CompileAll {
            seen,
            decompiled_dir,
            compiler,
            kprl,
            kfn,
            mapping,
        } => {
            let options =
                compile_options(root, seen, decompiled_dir, compiler, kprl, kfn, mapping)?;
            let mut scenes = Vec::new();
            for entry in fs::read_dir(&options.decompiled)? {
                let path = entry?.path();
                let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or_default();
                if matches!(
                    path.extension().and_then(OsStr::to_str),
                    Some("sjs") | Some("utf")
                ) && !stem.contains('_')
                    && contains_thai(&read_utf8_lossy(&path)?)
                {
                    scenes.push(stem.to_string());
                }
            }
            scenes.sort();
            scenes.dedup();
            let total = scenes.len();
            let mut ok = 0;
            for scene in scenes {
                match compile_scene(&options, &scene) {
                    Ok(()) => ok += 1,
                    Err(e) => eprintln!("{scene}: {e}"),
                }
            }
            println!("Completed {ok}/{total} scenes.");
            if ok != total {
                return Err("one or more scenes failed".into());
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
        Commands::Stats { input, mapping } => {
            let map = load_mapping(&mapping_path(&root, mapping))?;
            let mut all = HashMap::<String, usize>::new();
            let mut missing = HashMap::<String, usize>::new();
            for (_, cluster) in segment(&read_utf8_lossy(&input)?) {
                if is_thai_cluster(&cluster) {
                    *all.entry(cluster.clone()).or_default() += 1;
                    if !map.cluster_to_pua.contains_key(&cluster) {
                        *missing.entry(cluster).or_default() += 1;
                    }
                }
            }
            println!(
                "Unique: {} | Mapped: {} | Missing: {}",
                all.len(),
                all.len() - missing.len(),
                missing.len()
            );
            let mut missing: Vec<_> = missing.into_iter().collect();
            missing.sort_by(|a, b| b.1.cmp(&a.1));
            for (cluster, count) in missing.into_iter().take(15) {
                println!("  {cluster:?} x{count}");
            }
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
    }
    Ok(())
}

fn compile_options(
    root: PathBuf,
    seen: PathBuf,
    decompiled: Option<PathBuf>,
    compiler: Option<PathBuf>,
    kprl: Option<PathBuf>,
    kfn: Option<PathBuf>,
    mapping: Option<PathBuf>,
) -> Result<CompileOptions> {
    let decompiled = decompiled.unwrap_or_else(|| root.join("UTF").join("decompiled_go"));
    let decompiled = absolute(&decompiled)?;
    if !decompiled.is_dir() {
        return Err(format!("decompiled directory not found: {}", decompiled.display()).into());
    }
    let compiler = tool_path(compiler, &root, &["rlc2026.exe", "rlc.exe"])?;
    let kprl = tool_path(kprl, &root, &["kprl16.exe"])?;
    let kfn = tool_path(kfn, &root, &["reallive.kfn"])?;
    let seen = absolute_from(&root, &seen)?;
    if !seen.is_file() {
        return Err(format!(
            "Seen.txt not found: {}. Pass --seen with the full path to the game's baseline Seen.txt.",
            seen.display()
        )
        .into());
    }
    Ok(CompileOptions {
        seen,
        mapping: load_mapping(&mapping_path(&root, mapping))?,
        root,
        decompiled,
        compiler,
        kprl,
        kfn,
    })
}

fn compile_scene(opt: &CompileOptions, supplied: &str) -> Result<()> {
    let scene = supplied
        .trim()
        .to_ascii_uppercase()
        .replace(".TXT", "")
        .replace(".RL", "");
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
    let (updated, placeholders, thai_lines) = replace_thai_dialogue(&source, &opt.mapping)?;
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
        "{scene}: {thai_lines} Thai dialogue lines ({} placeholders)",
        placeholders.len()
    );
    let _ = fs::remove_file(opt.decompiled.join(format!("{scene}_temp.TXT")));
    let _ = fs::remove_file(opt.decompiled.join(format!("{scene}_temp.TXT.rl")));
    let output = run_process(
        Command::new(&opt.compiler)
            .arg("-K")
            .arg(&opt.kfn)
            .arg("-d")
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
        "  Byte-patched {patched}/{} placeholders.",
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
    println!("OK: packed {scene}.TXT into {}", opt.seen.display());
    Ok(())
}

fn replace_thai_dialogue(
    input: &str,
    map: &Mapping,
) -> Result<(String, HashMap<Vec<u8>, Vec<u8>>, usize)> {
    let mut counter = 0usize;
    let mut placeholders = HashMap::new();
    let mut output = String::new();
    let mut lines = 0;
    for raw in input.lines() {
        if let Some((prefix, text)) = dialog_line(raw) {
            if contains_thai(text) {
                let mut line = String::new();
                for part in split_tags(&normalize_punctuation(&collapse_thai_spaces(text))) {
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
        }
        output.push_str(raw);
        output.push_str("\r\n");
    }
    Ok((output, placeholders, lines))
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
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                i += 1;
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
    passed.unwrap_or_else(|| root.join("thai_pua_mapping.json"))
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
fn segment(text: &str) -> Vec<(bool, String)> {
    let chars: Vec<char> = text.chars().collect();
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
            if i < chars.len() && chars[i] == '\u{0E33}' {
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
fn contains_thai(s: &str) -> bool {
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
            _ => c,
        })
        .collect()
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
            // is not always representable in CP932.  The Python tool uses
            // `errors='replace'` for this path, so preserve that behaviour
            // rather than abandoning the entire scene.
            out.extend_from_slice(&encode_sjis_lossy(&ch.to_string()));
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
    let mut pairs = Vec::new();
    for lead in 0x88..=0x9E {
        for trail in 0x40..=0xFC {
            if trail == 0x7F {
                continue;
            }
            let bytes = [lead, trail];
            if !decode_sjis(&bytes).contains('\u{FFFD}') {
                pairs.push(bytes);
            }
        }
    }
    let mut out = pairs[counter % pairs.len()].to_vec();
    let filler = pairs[(counter * 7 + 13) % pairs.len()];
    let remain = byte_len - 2;
    for _ in 0..remain / 2 {
        out.extend_from_slice(&filler);
    }
    if remain % 2 == 1 {
        out.push(0xA1);
    }
    Ok(out)
}
/// Match Python's `errors='replace'` behaviour for legacy .sjs files.  This
/// keeps an unmappable punctuation character from aborting every later scene.
fn encode_sjis_lossy(s: &str) -> Vec<u8> {
    let (bytes, _, _) = SHIFT_JIS.encode(s);
    bytes.into_owned()
}

#[derive(Clone, Copy)]
enum TextEncoding {
    Utf8,
    ShiftJis,
}

/// `.org` files in a project can be either UTF-8 (the Go disassembler's
/// format) or legacy CP932.  Preserve the encoding of the file being edited.
fn decode_text_auto(bytes: &[u8]) -> (String, TextEncoding) {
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
fn read_utf8_lossy(path: &Path) -> Result<String> {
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
        for p in [
            root.join("rldev-tools").join(name),
            root.join("rldev-tools").join("bin").join(name),
            root.join("rldev-tools").join("KFN").join(name),
            root.join(name),
        ] {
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
}
