use std::collections::HashMap;

// ANSI Color constants for cross-platform terminal diagnostics
pub mod color {
    pub const RESET: &str = "\x1b[0m";
    pub const BOLD: &str = "\x1b[1m";
    pub const RED: &str = "\x1b[31m";
    pub const GREEN: &str = "\x1b[32m";
    pub const YELLOW: &str = "\x1b[33m";
    pub const BLUE: &str = "\x1b[34m";
    pub const MAGENTA: &str = "\x1b[35m";
    pub const CYAN: &str = "\x1b[36m";
    pub const GRAY: &str = "\x1b[90m";
    pub const BOLD_YELLOW: &str = "\x1b[1;33m";
    pub const BOLD_RED: &str = "\x1b[1;31m";
    pub const BOLD_GREEN: &str = "\x1b[1;32m";
    pub const BOLD_CYAN: &str = "\x1b[1;36m";

    pub fn yellow(s: &str) -> String {
        format!("{YELLOW}{s}{RESET}")
    }
    pub fn bold_yellow(s: &str) -> String {
        format!("{BOLD_YELLOW}{s}{RESET}")
    }
    pub fn red(s: &str) -> String {
        format!("{RED}{s}{RESET}")
    }
    pub fn bold_red(s: &str) -> String {
        format!("{BOLD_RED}{s}{RESET}")
    }
    pub fn green(s: &str) -> String {
        format!("{GREEN}{s}{RESET}")
    }
    pub fn bold_green(s: &str) -> String {
        format!("{BOLD_GREEN}{s}{RESET}")
    }
    pub fn cyan(s: &str) -> String {
        format!("{CYAN}{s}{RESET}")
    }
    pub fn bold_cyan(s: &str) -> String {
        format!("{BOLD_CYAN}{s}{RESET}")
    }
    pub fn gray(s: &str) -> String {
        format!("{GRAY}{s}{RESET}")
    }
    pub fn bold(s: &str) -> String {
        format!("{BOLD}{s}{RESET}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditSeverity {
    Error,
    Warning,
    Info,
}

impl AuditSeverity {
    pub fn badge(&self) -> String {
        match self {
            AuditSeverity::Error => color::bold_red("[ERROR]"),
            AuditSeverity::Warning => color::bold_yellow("[WARN] "),
            AuditSeverity::Info => color::bold_cyan("[INFO] "),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueCategory {
    TagShift,
    MissingTag,
    DuplicateTag,
    UnmappedCluster,
    MismatchedCharacterTag,
    UnbalancedBraces,
    HtmlEntity,
    SelectMismatch,
    SuspiciousChoiceFormat,
}

impl IssueCategory {
    pub fn title(&self) -> &'static str {
        match self {
            IssueCategory::TagShift => "RESOURCE TAG / INDEX SHIFT",
            IssueCategory::MissingTag => "MISSING RESOURCE TAG",
            IssueCategory::DuplicateTag => "DUPLICATE RESOURCE TAG",
            IssueCategory::UnmappedCluster => "UNMAPPED THAI CLUSTER (TOFU RISK)",
            IssueCategory::MismatchedCharacterTag => "CHARACTER TAG MISMATCH",
            IssueCategory::UnbalancedBraces => "UNBALANCED ESCAPE BRACKETS",
            IssueCategory::HtmlEntity => "LEAKED HTML ENTITY",
            IssueCategory::SelectMismatch => "SELECT OPCODE / CHOICE INDEX MISMATCH",
            IssueCategory::SuspiciousChoiceFormat => "SUSPICIOUS CHOICE FORMAT",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AuditIssue {
    pub scene: String,
    pub line_num: usize,
    pub tag: Option<String>,
    pub severity: AuditSeverity,
    pub category: IssueCategory,
    pub message: String,
    pub orig_snippet: Option<String>,
    pub thai_snippet: Option<String>,
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SceneAuditReport {
    pub scene: String,
    pub total_lines: usize,
    pub thai_lines: usize,
    pub mapped_clusters: usize,
    pub unmapped_clusters: usize,
    pub issues: Vec<AuditIssue>,
}

impl SceneAuditReport {
    pub fn new(scene: &str) -> Self {
        Self {
            scene: scene.to_string(),
            total_lines: 0,
            thai_lines: 0,
            mapped_clusters: 0,
            unmapped_clusters: 0,
            issues: Vec::new(),
        }
    }

    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == AuditSeverity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == AuditSeverity::Warning)
            .count()
    }

    pub fn passed(&self) -> bool {
        self.error_count() == 0 && self.warning_count() == 0
    }
}

pub fn is_thai_char(c: char) -> bool {
    matches!(c, '\u{0E01}'..='\u{0E3A}' | '\u{0E3F}'..='\u{0E5B}')
}

pub fn contains_thai_text(s: &str) -> bool {
    s.chars().any(is_thai_char)
}

pub fn decompose_sara_am(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let is_cons = |c: char| ('\u{0E01}'..='\u{0E2E}').contains(&c);
    let is_t = |c: char| matches!(c, '\u{0E48}'..='\u{0E4B}');

    while i < chars.len() {
        if is_cons(chars[i]) && i + 1 < chars.len() {
            if is_t(chars[i + 1]) && i + 2 < chars.len() && chars[i + 2] == '\u{0E33}' {
                out.push(chars[i]);
                out.push('\u{0E4D}');
                out.push(chars[i + 1]);
                out.push('\u{0E32}');
                i += 3;
                continue;
            }
            if chars[i + 1] == '\u{0E33}' && i + 2 < chars.len() && is_t(chars[i + 2]) {
                out.push(chars[i]);
                out.push('\u{0E4D}');
                out.push(chars[i + 2]);
                out.push('\u{0E32}');
                i += 3;
                continue;
            }
            if chars[i + 1] == '\u{0E33}' {
                out.push(chars[i]);
                out.push('\u{0E4D}');
                out.push('\u{0E32}');
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn segment_thai_clusters(text: &str) -> Vec<(bool, String)> {
    let decomposed = decompose_sara_am(text);
    let chars: Vec<char> = decomposed.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let is_cons = |c: char| ('\u{0E01}'..='\u{0E2E}').contains(&c);
    let is_ab = |c: char| {
        matches!(
            c,
            '\u{0E31}' | '\u{0E34}'..='\u{0E37}' | '\u{0E47}' | '\u{0E4C}'..='\u{0E4E}'
        )
    };
    let is_bl = |c: char| matches!(c, '\u{0E38}'..='\u{0E3A}');
    let is_t = |c: char| matches!(c, '\u{0E48}'..='\u{0E4B}');

    while i < chars.len() {
        if !is_thai_char(chars[i]) {
            out.push((false, chars[i].to_string()));
            i += 1;
            continue;
        }
        let start = i;
        if is_cons(chars[i]) {
            i += 1;
            if i < chars.len() && is_ab(chars[i]) {
                i += 1;
                if i < chars.len() && is_t(chars[i]) {
                    i += 1;
                }
            }
            if i < chars.len() && is_bl(chars[i]) {
                i += 1;
            }
            if i < chars.len() && (is_t(chars[i]) || chars[i] == '\u{0E4C}') {
                i += 1;
            }
        } else {
            i += 1;
        }
        out.push((true, chars[start..i].iter().collect()));
    }
    out
}

pub fn parse_dialogue_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('<') {
        return None;
    }
    let end_bracket = trimmed.find('>')?;
    let tag_num = &trimmed[1..end_bracket];
    if !tag_num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let tag = format!("<{tag_num}>");
    let content = trimmed[end_bracket + 1..].trim();
    let text = content.split("//").next().unwrap_or("").trim().to_string();
    Some((tag, text))
}

pub fn extract_character_tag(text: &str) -> Option<String> {
    if let Some(start) = text.find(r"\{") {
        if let Some(end) = text[start..].find('}') {
            return Some(text[start..=start + end].to_string());
        }
    }
    None
}

/// Audit a scene against PUA mapping, original scene, and .org bytecode references.
pub fn audit_scene(
    scene: &str,
    thai_text: &str,
    orig_text: Option<&str>,
    org_text: Option<&str>,
    c2p_map: &HashMap<String, char>,
) -> SceneAuditReport {
    let mut report = SceneAuditReport::new(scene);

    let mut thai_dialogue: Vec<(usize, String, String)> = Vec::new();
    let mut seen_tags: HashMap<String, usize> = HashMap::new();

    for (line_idx, raw_line) in thai_text.lines().enumerate() {
        report.total_lines += 1;
        if let Some((tag, text)) = parse_dialogue_line(raw_line) {
            let line_no = line_idx + 1;

            if let Some(prev_line) = seen_tags.get(&tag) {
                report.issues.push(AuditIssue {
                    scene: scene.to_string(),
                    line_num: line_no,
                    tag: Some(tag.clone()),
                    severity: AuditSeverity::Error,
                    category: IssueCategory::DuplicateTag,
                    message: format!("Duplicate resource tag '{tag}' already seen at line {prev_line}"),
                    orig_snippet: None,
                    thai_snippet: Some(raw_line.to_string()),
                    suggestion: Some("Ensure each dialogue line has a unique <NNNN> index.".to_string()),
                });
            } else {
                seen_tags.insert(tag.clone(), line_no);
            }

            if contains_thai_text(&text) {
                report.thai_lines += 1;
            }

            // Check unbalanced braces
            let open_braces = text.matches('{').count();
            let close_braces = text.matches('}').count();
            if open_braces != close_braces {
                report.issues.push(AuditIssue {
                    scene: scene.to_string(),
                    line_num: line_no,
                    tag: Some(tag.clone()),
                    severity: AuditSeverity::Warning,
                    category: IssueCategory::UnbalancedBraces,
                    message: format!("Unbalanced escape brackets: {open_braces} '{{' vs {close_braces} '}}'"),
                    orig_snippet: None,
                    thai_snippet: Some(text.clone()),
                    suggestion: Some("Verify that all '\\{...}' character or effect tags are properly closed.".to_string()),
                });
            }

            // Check HTML entities leakage
            if text.contains("&amp;")
                || text.contains("&quot;")
                || text.contains("&lt;")
                || text.contains("&gt;")
                || text.contains("&#")
            {
                report.issues.push(AuditIssue {
                    scene: scene.to_string(),
                    line_num: line_no,
                    tag: Some(tag.clone()),
                    severity: AuditSeverity::Warning,
                    category: IssueCategory::HtmlEntity,
                    message: "Leaked HTML entity detected (e.g. &quot; or &#NNNN;)".to_string(),
                    orig_snippet: None,
                    thai_snippet: Some(text.clone()),
                    suggestion: Some("Replace HTML entities with real Unicode punctuation quotes or dashes.".to_string()),
                });
            }

            // Check Thai PUA Mapping coverage
            for (is_thai, cluster) in segment_thai_clusters(&text) {
                if is_thai {
                    if c2p_map.contains_key(&cluster) {
                        report.mapped_clusters += 1;
                    } else {
                        report.unmapped_clusters += 1;
                        let hex_repr: Vec<String> = cluster.chars().map(|c| format!("U+{:04X}", c as u32)).collect();
                        report.issues.push(AuditIssue {
                            scene: scene.to_string(),
                            line_num: line_no,
                            tag: Some(tag.clone()),
                            severity: AuditSeverity::Warning,
                            category: IssueCategory::UnmappedCluster,
                            message: format!(
                                "Thai cluster '{cluster}' [{}] is missing from thai_pua_mapping.json",
                                hex_repr.join(" + ")
                            ),
                            orig_snippet: None,
                            thai_snippet: Some(text.clone()),
                            suggestion: Some("Add this cluster to thai_pua_mapping.json and rebuild the font.".to_string()),
                        });
                    }
                }
            }

            thai_dialogue.push((line_no, tag, text));
        }
    }

    // Compare with original English / baseline scene if available
    if let Some(orig) = orig_text {
        let mut orig_dialogue: Vec<(usize, String, String)> = Vec::new();
        for (line_idx, raw_line) in orig.lines().enumerate() {
            if let Some((tag, text)) = parse_dialogue_line(raw_line) {
                orig_dialogue.push((line_idx + 1, tag, text));
            }
        }

        // 1. Tag count mismatch
        if orig_dialogue.len() != thai_dialogue.len() {
            let diff = thai_dialogue.len() as isize - orig_dialogue.len() as isize;
            report.issues.push(AuditIssue {
                scene: scene.to_string(),
                line_num: 1,
                tag: None,
                severity: AuditSeverity::Warning,
                category: IssueCategory::TagShift,
                message: format!(
                    "Dialogue resource count mismatch: Thai has {} lines vs Original {} lines (difference: {:+})",
                    thai_dialogue.len(),
                    orig_dialogue.len(),
                    diff
                ),
                orig_snippet: Some(format!("Total lines: {}", orig_dialogue.len())),
                thai_snippet: Some(format!("Total lines: {}", thai_dialogue.len())),
                suggestion: Some("Ensure the translated file has an exact 1:1 line mapping matching original <NNNN> tags.".to_string()),
            });
        }

        // 2. Line-by-line tag and character avatar check
        let limit = thai_dialogue.len().min(orig_dialogue.len());
        for i in 0..limit {
            let (t_line, ref t_tag, ref t_text) = thai_dialogue[i];
            let (o_line, ref o_tag, ref o_text) = orig_dialogue[i];

            // Tag mismatch
            if t_tag != o_tag {
                report.issues.push(AuditIssue {
                    scene: scene.to_string(),
                    line_num: t_line,
                    tag: Some(t_tag.clone()),
                    severity: AuditSeverity::Error,
                    category: IssueCategory::TagShift,
                    message: format!("Tag index divergence: Thai tag {t_tag} at line {t_line} vs Original tag {o_tag} at line {o_line}"),
                    orig_snippet: Some(format!("{o_tag} {o_text}")),
                    thai_snippet: Some(format!("{t_tag} {t_text}")),
                    suggestion: Some("Check if an extra line or header was inserted at the beginning of the file.".to_string()),
                });
            }

            // Character prefix tag check
            let o_chr = extract_character_tag(o_text);
            let t_chr = extract_character_tag(t_text);
            if o_chr.is_some() != t_chr.is_some() || (o_chr.is_some() && o_chr != t_chr) {
                report.issues.push(AuditIssue {
                    scene: scene.to_string(),
                    line_num: t_line,
                    tag: Some(t_tag.clone()),
                    severity: AuditSeverity::Warning,
                    category: IssueCategory::MismatchedCharacterTag,
                    message: format!(
                        "Character speech tag mismatch: Original has '{}' but Thai has '{}'",
                        o_chr.as_deref().unwrap_or("[NONE]"),
                        t_chr.as_deref().unwrap_or("[NONE]")
                    ),
                    orig_snippet: Some(format!("{o_tag} {o_text}")),
                    thai_snippet: Some(format!("{t_tag} {t_text}")),
                    suggestion: Some("Preserve the exact character tag (e.g. \\{古河} or \\{\\m{B}}) so voices/sprites sync correctly.".to_string()),
                });
            }
        }
    }

    // Cross-verify with .org select() opcodes if .org text is available
    if let Some(org) = org_text {
        let tag_to_text: HashMap<String, String> = thai_dialogue
            .iter()
            .map(|(_, tag, text)| (tag.clone(), text.clone()))
            .collect();

        for (org_line_no, line) in org.lines().enumerate() {
            if line.contains("select(") || line.contains("select (") {
                let mut res_refs = Vec::new();
                let mut scan = line;
                while let Some(pos) = scan.find("#res<") {
                    let start = pos + 5;
                    if let Some(end) = scan[start..].find('>') {
                        let res_num = &scan[start..start + end];
                        res_refs.push(format!("<{res_num}>"));
                        scan = &scan[start + end + 1..];
                    } else {
                        break;
                    }
                }

                for ref_tag in &res_refs {
                    if let Some(target_text) = tag_to_text.get(ref_tag) {
                        if target_text.starts_with(r"\{") || target_text.ends_with('。') || target_text.ends_with("...") {
                            report.issues.push(AuditIssue {
                                scene: scene.to_string(),
                                line_num: org_line_no + 1,
                                tag: Some(ref_tag.clone()),
                                severity: AuditSeverity::Warning,
                                category: IssueCategory::SelectMismatch,
                                message: format!(
                                    "Choice opcode '{line}' references resource {ref_tag} which looks like dialogue rather than a choice option: \"{target_text}\""
                                ),
                                orig_snippet: None,
                                thai_snippet: Some(format!("{ref_tag} {target_text}")),
                                suggestion: Some("Verify that resource indices for select() match actual choice options in .utf.".to_string()),
                            });
                        }
                    } else {
                        report.issues.push(AuditIssue {
                            scene: scene.to_string(),
                            line_num: org_line_no + 1,
                            tag: Some(ref_tag.clone()),
                            severity: AuditSeverity::Error,
                            category: IssueCategory::MissingTag,
                            message: format!("Choice opcode in .org references resource {ref_tag} which does not exist in .utf"),
                            orig_snippet: None,
                            thai_snippet: None,
                            suggestion: Some(format!("Add resource {ref_tag} with choice text in .utf.")),
                        });
                    }
                }
            }
        }
    }

    report
}

/// Print formatted ANSI report for a scene audit.
pub fn print_audit_report(report: &SceneAuditReport) {
    let header = format!(" AUDIT REPORT: {} ", report.scene);
    println!("\n{}", color::bold_cyan(&format!("╔{}╗", "═".repeat(header.len()))));
    println!("{}{}{}", color::bold_cyan("║"), color::bold(&header), color::bold_cyan("║"));
    println!("{}\n", color::bold_cyan(&format!("╚{}╝", "═".repeat(header.len()))));

    println!(
        "  Dialogue Lines: {} | Thai Lines: {} | Mapped Clusters: {} | Unmapped: {}",
        color::bold(&report.total_lines.to_string()),
        color::bold(&report.thai_lines.to_string()),
        color::green(&report.mapped_clusters.to_string()),
        if report.unmapped_clusters > 0 {
            color::bold_yellow(&report.unmapped_clusters.to_string())
        } else {
            color::green("0")
        }
    );

    if report.issues.is_empty() {
        println!(
            "\n  {} {}",
            color::bold_green("✓ [PASS]"),
            color::green("Zero issues detected. Scene is 100% compliant with mapping and engine layout!")
        );
        return;
    }

    println!(
        "\n  Issues Found: {} ({} errors, {} warnings)\n",
        color::bold(&report.issues.len().to_string()),
        color::bold_red(&report.error_count().to_string()),
        color::bold_yellow(&report.warning_count().to_string())
    );

    for (idx, issue) in report.issues.iter().enumerate() {
        println!(
            "  {}. {} {}: {}",
            idx + 1,
            issue.severity.badge(),
            color::bold_yellow(issue.category.title()),
            color::bold(&issue.message)
        );
        if let Some(ref tag) = issue.tag {
            println!("     {} Line: {} | Tag: {}", color::gray("Location:"), issue.line_num, color::cyan(tag));
        } else {
            println!("     {} Line: {}", color::gray("Location:"), issue.line_num);
        }

        if let Some(ref orig) = issue.orig_snippet {
            println!("     {} {}", color::gray("Original:"), orig);
        }
        if let Some(ref thai) = issue.thai_snippet {
            println!("     {} {}", color::yellow("Thai:    "), thai);
        }
        if let Some(ref sug) = issue.suggestion {
            println!("     {} {}", color::cyan("Fix:     "), sug);
        }
        println!();
    }
}

/// Print summary table across all audited scenes.
pub fn print_summary_table(reports: &[SceneAuditReport]) {
    let title = " CLANNAD THAI SCENE HEALTH & AUDIT SUMMARY ";
    println!("\n{}", color::bold_cyan(&format!("╔{}╗", "═".repeat(title.len()))));
    println!("{}{}{}", color::bold_cyan("║"), color::bold(title), color::bold_cyan("║"));
    println!("{}\n", color::bold_cyan(&format!("╚{}╝", "═".repeat(title.len()))));

    println!(
        "  {:<12} | {:>8} | {:>8} | {:>8} | {:>8} | {:^10}",
        "Scene", "Lines", "Thai", "Errors", "Warnings", "Status"
    );
    println!("  {:-<12}-+-{:-<8}-+-{:-<8}-+-{:-<8}-+-{:-<8}-+-{:-<10}", "", "", "", "", "", "");

    let mut total_errors = 0;
    let mut total_warnings = 0;
    let mut passed_scenes = 0;

    for r in reports {
        let errs = r.error_count();
        let warns = r.warning_count();
        total_errors += errs;
        total_warnings += warns;

        let status = if errs > 0 {
            color::bold_red("FAIL")
        } else if warns > 0 {
            color::bold_yellow("WARN")
        } else {
            passed_scenes += 1;
            color::bold_green("PASS")
        };

        println!(
            "  {:<12} | {:>8} | {:>8} | {:>8} | {:>8} | {:^10}",
            r.scene,
            r.total_lines,
            r.thai_lines,
            if errs > 0 { color::bold_red(&errs.to_string()) } else { "0".to_string() },
            if warns > 0 { color::bold_yellow(&warns.to_string()) } else { "0".to_string() },
            status
        );
    }

    println!("  {:-<12}-+-{:-<8}-+-{:-<8}-+-{:-<8}-+-{:-<8}-+-{:-<10}", "", "", "", "", "", "");
    println!(
        "  Total Scenes: {} | Passed: {} | Errors: {} | Warnings: {}\n",
        color::bold(&reports.len().to_string()),
        color::bold_green(&passed_scenes.to_string()),
        if total_errors > 0 { color::bold_red(&total_errors.to_string()) } else { color::green("0") },
        if total_warnings > 0 { color::bold_yellow(&total_warnings.to_string()) } else { color::green("0") }
    );
}
