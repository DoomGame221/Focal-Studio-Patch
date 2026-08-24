
pub fn contains_thai(s: &str) -> bool {
    s.chars().any(|c| ('\u{0E01}'..='\u{0E5B}').contains(&c))
}
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Extracts speaker tag with proper nested brace matching (e.g. \{\m{B}}, \{\l{A}}, \{女の子})
pub fn extract_speaker_tag(s: &str) -> Option<(String, usize)> {
    if !s.starts_with(r"\{") {
        return None;
    }
    let mut depth = 0;
    let mut end_idx = 0;
    for (i, c) in s.char_indices() {
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                end_idx = i + c.len_utf8();
                break;
            }
        }
    }
    if depth == 0 && end_idx > 0 {
        Some((s[..end_idx].to_string(), end_idx))
    } else {
        None
    }
}

/// Known speaker mappings for cleaner translator readability
fn map_speaker_code(tag: &str) -> &'static str {
    match tag {
        // Special engine speaker tags
        r"\{\m{B}}" => "[Tomoya]",
        r"\{\l{A}}" => "[Partner]",
        r"\{\l{B}}" => "[Character B]",
        r"\{\l{C}}" => "[Character C]",
        r"\{\m{A}}" => "[Tomoya]",
        r"\{\m{C}}" => "[Character C]",
        r"\{\m{B} & Sunohara}" => "[Tomoya & Sunohara]",
        r"\{\m{B} & Misae}" => "[Tomoya & Misae]",
        r"\{\m{B}＆杏}" => "[Tomoya & Kyou]",
        r"\{＊Ｂ & Sunohara}" => "[Tomoya & Sunohara]",
        // Main Cast
        r"\{渚}" => "[Nagisa]",
        r"\{古河}" => "[Furukawa]",
        r"\{古Í}" => "[Furukawa]",
        r"\{古Í・父}" => "[Akio]",
        r"\{秋生}" => "[Akio]",
        r"\{早苗}" => "[Sanae]",
        r"\{春原}" => "[Sunohara]",
        r"\{ようへい}" => "[Sunohara]",
        r"\{è衣}" => "[Mei]",
        r"\{芽衣}" => "[Mei]",
        r"\{杏}" => "[Kyou]",
        r"\{椋}" => "[Ryou]",
        r"\{智代}" => "[Tomoyo]",
        r"\{ことみ}" => "[Kotomi]",
        r"\{風子}" => "[Fuko]",
        r"\{伊吹}" => "[Ibuki]",
        r"\{公子}" => "[Kouko]",
        r"\{美佐枝}" => "[Misae]",
        r"\{芳野}" => "[Yoshino]",
        r"\{祐介}" => "[Yusuke]",
        r"\{祐î}" => "[Yusuke]",
        r"\{宮沢}" | r"\{有紀寧}" => "[Yukine]",
        r"\{勝平}" => "[Kappei]",
        r"\{幸村}" => "[Yukimura]",
        r"\{汐}" => "[Ushio]",
        r"\{志麻}" => "[Shima]",
        r"\{仁科}" | r"\{仁È}" => "[Nishina]",
        r"\{杉坂}" => "[Sugisaka]",
        r"\{三井}" => "[Mitsui]",
        r"\{ボタン}" => "[Botan]",
        r"\{サキ}" => "[Saki]",
        r"\{史乃}" => "[Shino]",
        r"\{勇}" => "[Isamu]",
        r"\{ユキ}" => "[Yuki]",
        r"\{五十嵐}" => "[Igarashi]",
        r"\{八木}" => "[Yagi]",
        r"\{鷹文}" => "[Takafumi]",
        r"\{谷口}" => "[Taniguchi]",
        r"\{田村}" => "[Tamura]",
        r"\{辻本}" => "[Tsujimoto]",
        r"\{勇の母}" => "[Isamu's Mother]",
        r"\{大上}" => "[Oogami]",
        r"\{ジョニー}" => "[Johnny]",
        r"\{柳本}" => "[Yanagimoto]",
        r"\{関口}" => "[Sekiguchi]",
        r"\{ナベ}" => "[Nabe]",
        r"\{木º}" => "[Kino]",
        // Roles & NPCs
        r"\{女の子}" => "[Girl]",
        r"\{少女}" => "[Young Girl]",
        r"\{男の子}" => "[Boy]",
        r"\{子供}" => "[Child]",
        r"\{教師}" => "[Teacher]",
        r"\{担任}" => "[Homeroom Teacher]",
        r"\{女性教師}" => "[Female Teacher]",
        r"\{先生}" => "[Teacher]",
        r"\{Ａ組担任}" => "[Class A Teacher]",
        r"\{声}" => "[Voice]",
        r"\{男性}" | r"\{男}" => "[Male]",
        r"\{女性}" | r"\{女}" => "[Female]",
        r"\{女の人}" => "[Woman]",
        r"\{別の男}" => "[Another Man]",
        r"\{男子生徒}" | r"\{男子}" => "[Male Student]",
        r"\{女生徒}" | r"\{女子}" => "[Female Student]",
        r"\{生徒}" => "[Student]",
        r"\{男子生徒Ａ}" | r"\{男子Ａ}" => "[Male Student A]",
        r"\{男子生徒Ｂ}" | r"\{男子Ｂ}" => "[Male Student B]",
        r"\{男子Ｃ}" => "[Male Student C]",
        r"\{女生徒Ａ}" | r"\{女子Ａ}" => "[Female Student A]",
        r"\{女生徒Ｂ}" | r"\{女子Ｂ}" => "[Female Student B]",
        r"\{男子生徒１}" | r"\{女子１}" => "[Student 1]",
        r"\{男子生徒２}" | r"\{女子２}" => "[Student 2]",
        r"\{男子生徒３}" | r"\{女子３}" => "[Student 3]",
        r"\{女生徒１}" => "[Female Student 1]",
        r"\{女生徒２}" => "[Female Student 2]",
        r"\{女生徒３}" => "[Female Student 3]",
        r"\{生徒１}" => "[Student 1]",
        r"\{生徒２}" => "[Student 2]",
        r"\{生徒Ａ}" => "[Student A]",
        r"\{生徒Ｂ}" => "[Student B]",
        r"\{男Ａ}" => "[Man A]",
        r"\{男Ｂ}" => "[Man B]",
        r"\{子供Ａ}" => "[Child A]",
        r"\{子供Ｂ}" => "[Child B]",
        r"\{ガキども}" => "[Bratty Kids]",
        r"\{ラグビー部員}" => "[Rugby Player]",
        r"\{ラグビー部}" => "[Rugby Team]",
        r"\{サッカー部員}" => "[Soccer Club Member]",
        r"\{バスケ部員}" => "[Basketball Club Member]",
        r"\{野球部員}" => "[Baseball Club Member]",
        r"\{合唱部員}" => "[Choir Member]",
        r"\{合唱部員一同}" => "[Choir Members]",
        r"\{合唱部員２}" => "[Choir Member 2]",
        r"\{合唱部員３}" => "[Choir Member 3]",
        r"\{合唱部員２、３}" => "[Choir Members 2 & 3]",
        r"\{部員}" => "[Club Member]",
        r"\{主将}" => "[Captain]",
        r"\{部長}" => "[President]",
        r"\{監督}" => "[Coach]",
        r"\{男子主将}" => "[Boys' Captain]",
        r"\{女子主将}" => "[Girls' Captain]",
        r"\{審判}" => "[Referee]",
        r"\{相手チーム}" => "[Opponent Team]",
        r"\{相手}" => "[Opponent]",
        r"\{チームメイト}" => "[Teammate]",
        r"\{野郎ども}" => "[Guys]",
        r"\{クラスメイトたち}" | r"\{クラスメイト一同}" | r"\{クラス一同}" => "[Classmates]",
        r"\{一同}" | r"\{全員}" => "[Everyone]",
        r"\{店員}" => "[Clerk]",
        r"\{店長}" => "[Store Manager]",
        r"\{店主}" => "[Shopkeeper]",
        r"\{ラーメン®の店員}" => "[Ramen Clerk]",
        r"\{ウェイトレス}" => "[Waitress]",
        r"\{客}" => "[Customer]",
        r"\{主婦}" => "[Housewife]",
        r"\{おばちゃん}" => "[Old Lady]",
        r"\{婆さん}" => "[Old Woman]",
        r"\{紳士}" => "[Gentleman]",
        r"\{親父}" | r"\{父}" => "[Father]",
        r"\{親方}" => "[Boss]",
        r"\{作業員}" => "[Worker]",
        r"\{医師}" | r"\{医者}" => "[Doctor]",
        r"\{助産婦}" => "[Midwife]",
        r"\{車掌}" => "[Train Conductor]",
        r"\{^転手}" => "[Driver]",
        r"\{母親}" | r"\{母}" => "[Mother]",
        r"\{不良Ａ}" => "[Delinquent A]",
        r"\{不良Ｂ}" => "[Delinquent B]",
        r"\{不良Ｃ}" => "[Delinquent C]",
        r"\{不良}" | r"\{不良ども}" | r"\{不良一同}" => "[Delinquents]",
        r"\{ジェット男}" => "[Jet Man]",
        r"\{テレビ}" => "[TV]",
        r"\{旅人}" => "[Traveler]",
        r"\{バッター}" => "[Batter]",
        r"\{クマ}" => "[Bear]",
        r"\{猪}" => "[Boar]",
        r"\{謎の転校生}" => "[Mystery Transfer Student]",
        r"\{謎の男}" => "[Mysterious Man]",
        r"\{図書委員}" => "[Library Committee]",
        r"\{売り子}" => "[Vendor]",
        r"\{観客１}" => "[Spectator 1]",
        r"\{観客２}" => "[Spectator 2]",
        r"\{観客３}" => "[Spectator 3]",
        r"\{観客一同}" => "[Spectators]",
        r"\{聴衆}" => "[Audience]",
        r"\{椋＆渚}" => "[Ryou & Nagisa]",
        r"\{藤林姉妹}" => "[Fujibayashi Sisters]",
        r"\{ことみ＆椋＆渚}" => "[Kotomi, Ryou & Nagisa]",
        r"\{渚＆椋＆杏}" => "[Nagisa, Ryou & Kyou]",
        r"\{杏＆椋}" => "[Kyou & Ryou]",
        r"\{椋＆渚＆ことみ}" => "[Ryou, Nagisa & Kotomi]",
        r"\{Furukawa & Mother}" => "[Furukawa & Mother]",
        r"\{風…}" => "[Fuko...]",
        r"\{僕}" => "[Me]",
        r"\{？？}" | r"\{？}" => "[???]",
        _ => "",
    }
}

/// Extracted dialogue entry
#[derive(Debug, Clone)]
pub struct ExtractedDialogue {
    pub tag: String,
    pub original_speaker_tag: String,
    pub speaker_label: String,
    pub dialogue_text: String,
}

/// Parses a line of .utf file into an ExtractedDialogue if it contains a <NNNN> tag
pub fn parse_utf_line(line: &str) -> Option<ExtractedDialogue> {
    let trimmed = line.trim();
    if !trimmed.starts_with('<') {
        return None;
    }
    let end_bracket = trimmed.find('>')?;
    let tag = trimmed[..=end_bracket].to_string();
    let rest = trimmed[end_bracket + 1..].trim_start();

    let mut original_speaker_tag = String::new();
    let mut speaker_label = String::new();
    let mut text_start = 0;

    if let Some((sp_tag, sp_len)) = extract_speaker_tag(rest) {
        original_speaker_tag = sp_tag.clone();
        let mapped = map_speaker_code(&sp_tag);
        if !mapped.is_empty() {
            speaker_label = mapped.to_string();
        } else {
            let inner = sp_tag.trim_start_matches(r"\{").trim_end_matches('}');
            speaker_label = format!("[{inner}]");
        }
        text_start = sp_len;
    }

    let mut raw_text = rest[text_start..].trim_start().to_string();
    // Normalize inline dynamic character tags \l{A}, \l{B}, \l{C} into readable placeholders
    raw_text = raw_text
        .replace(r"\l{A}", "{A}")
        .replace(r"\l{B}", "{B}")
        .replace(r"\l{C}", "{C}");

    Some(ExtractedDialogue {
        tag,
        original_speaker_tag,
        speaker_label,
        dialogue_text: raw_text,
    })
}

/// Exports a single .utf / .sjs scene into a clean translation text file
pub fn export_scene_text(utf_path: &Path, out_path: &Path) -> Result<usize> {
    let content = fs::read_to_string(utf_path)?;
    let mut out_lines = Vec::new();
    let scene_name = utf_path.file_stem().and_then(|s| s.to_str()).unwrap_or("SCENE");

    out_lines.push(format!("# ========================================================================"));
    out_lines.push(format!("# CLANNAD Dialogue Translation File: {scene_name}"));
    out_lines.push(format!("# Format: <tag> [Speaker] Text to translate"));
    out_lines.push(format!("# Lines starting with # are comments and will be ignored during import."));
    out_lines.push(format!("# ========================================================================\n"));

    let mut count = 0;
    for line in content.lines() {
        if let Some(entry) = parse_utf_line(line) {
            count += 1;
            if !entry.speaker_label.is_empty() {
                if !entry.dialogue_text.is_empty() {
                    out_lines.push(format!("{} {} {}", entry.tag, entry.speaker_label, entry.dialogue_text));
                } else {
                    out_lines.push(format!("{} {}", entry.tag, entry.speaker_label));
                }
            } else {
                out_lines.push(format!("{} {}", entry.tag, entry.dialogue_text));
            }
        }
    }

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_path, out_lines.join("\r\n") + "\r\n")?;

    Ok(count)
}

/// Imports translated text back into target .utf, using template_utf to preserve metadata and structure
pub fn import_scene_text(template_utf_path: &Path, trans_txt_path: &Path, out_utf_path: &Path) -> Result<usize> {
    let trans_file = fs::File::open(trans_txt_path)?;
    let reader = BufReader::new(trans_file);
    let mut translations: HashMap<String, String> = HashMap::new();

    for line in reader.lines() {
        let l = line?;
        let trimmed = l.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('<') {
            if let Some(end_tag) = trimmed.find('>') {
                let tag = trimmed[..=end_tag].to_string();
                let mut text = trimmed[end_tag + 1..].trim_start();
                // Strip human speaker tag like [Tomoya], [Nagisa], [Partner], [Furukawa] if translator retained it
                if text.starts_with('[') {
                    if let Some(close_bracket) = text.find(']') {
                        text = text[close_bracket + 1..].trim_start();
                    }
                }
                // Convert back placeholder tags {A}, {B}, {C} -> \l{A}, \l{B}, \l{C}
                let restored_text = text
                    .replace("{A}", r"\l{A}")
                    .replace("{B}", r"\l{B}")
                    .replace("{C}", r"\l{C}");
                translations.insert(tag, restored_text);
            }
        }
    }

    let template_content = fs::read_to_string(template_utf_path)?;
    let mut out_utf_lines = Vec::new();
    let mut replaced_count = 0;

    for line in template_content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('<') && trimmed.contains('>') {
            let end_b = trimmed.find('>').unwrap();
            let tag = trimmed[..=end_b].to_string();
            let rest = trimmed[end_b + 1..].trim_start();
            let (sp_tag, _) = extract_speaker_tag(rest).unwrap_or((String::new(), 0));

            if let Some(translated_text) = translations.get(&tag) {
                replaced_count += 1;
                let final_line = if !sp_tag.is_empty() {
                    if !translated_text.is_empty() {
                        format!("{} {}{}", tag, sp_tag, translated_text)
                    } else {
                        format!("{} {}", tag, sp_tag)
                    }
                } else {
                    format!("{} {}", tag, translated_text)
                };
                out_utf_lines.push(final_line);
            } else {
                // If not in translations, retain template line
                out_utf_lines.push(line.to_string());
            }
        } else {
            // Header lines, #character definitions, comments, blank lines
            out_utf_lines.push(line.to_string());
        }
    }

    if let Some(parent) = out_utf_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_utf_path, out_utf_lines.join("\r\n") + "\r\n")?;

    Ok(replaced_count)
}

/// Exports all eligible scenes from decompiled_dir into out_dir
pub fn export_all_scenes(decompiled_dir: &Path, out_dir: &Path, force: bool) -> Result<(usize, usize)> {
    fs::create_dir_all(out_dir)?;
    let mut total_lines = 0;
    let mut scenes_count = 0;

    let mut scenes: Vec<String> = Vec::new();
    for entry in fs::read_dir(decompiled_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                let ext_lower = ext.to_ascii_lowercase();
                if ext_lower == "utf" || ext_lower == "sjs" {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        let stem_upper = stem.to_ascii_uppercase();
                        if stem_upper.starts_with("SEEN") && !stem_upper.contains("TEMP") && !stem_upper.contains("DEBUG") && !stem_upper.contains("THAI") {
                            if !scenes.contains(&stem_upper) {
                                scenes.push(stem_upper);
                            }
                        }
                    }
                }
            }
        }
    }
    scenes.sort();

    for scene in &scenes {
        let utf = decompiled_dir.join(format!("{scene}.utf"));
        let sjs = decompiled_dir.join(format!("{scene}.sjs"));
        let src_path = if utf.exists() { utf } else { sjs };
        if !src_path.exists() {
            continue;
        }

        // Check if already translated to Thai (unless force is true)
        if !force {
            if let Ok(content) = fs::read_to_string(&src_path) {
                if contains_thai(&content) {
                    continue;
                }
            }
        }

        let out_file = out_dir.join(format!("{scene}_trans.txt"));
        if let Ok(count) = export_scene_text(&src_path, &out_file) {
            if count > 0 {
                scenes_count += 1;
                total_lines += count;
                println!("  ✓ [{scenes_count}] {scene}: exported {count} dialogue lines");
            } else {
                let _ = fs::remove_file(&out_file);
            }
        }
    }

    Ok((scenes_count, total_lines))
}

/// Imports all translated .txt files from trans_dir into decompiled_dir
pub fn import_all_scenes(trans_dir: &Path, decompiled_dir: &Path, template_dir: Option<&Path>) -> Result<(usize, usize)> {
    let mut total_lines = 0;
    let mut scenes_count = 0;

    if !trans_dir.exists() {
        return Ok((0, 0));
    }

    for entry in fs::read_dir(trans_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.ends_with("_trans.txt") {
                let scene = name.replace("_trans.txt", "");
                let target_utf = decompiled_dir.join(format!("{scene}.utf"));
                let tmpl_path = template_dir
                    .map(|d| d.join(format!("{scene}.utf")))
                    .unwrap_or_else(|| target_utf.clone());

                if tmpl_path.exists() {
                    if let Ok(count) = import_scene_text(&tmpl_path, &path, &target_utf) {
                        scenes_count += 1;
                        total_lines += count;
                        println!("  ✓ [{scenes_count}] {scene}: imported {count} translated lines");
                    }
                }
            }
        }
    }

    Ok((scenes_count, total_lines))
}
