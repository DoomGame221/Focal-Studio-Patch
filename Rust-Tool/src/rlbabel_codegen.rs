//! `rlbabel_codegen` — Scene compiler and code generator for `rlBabel` VWF engine.
//!
//! This module provides:
//! 1. `ThaiDictionary` / `ThaiTrie`: Trie-based maximal matching Thai word segmenter with
//!    a built-in vocabulary for visual novel dialogue and support for external wordlists.
//! 2. `SpeakerTag`: Parser and formatter for speaker/character name tags (`\{...}`).
//! 3. `RlBabelCodeGen`: Transformer that injects `#load 'rlBabel'`, normalizes punctuation,
//!    segments Thai text at dictionary boundaries, and generates `rlBabel` VWF macro calls.
//! 4. `RlBabelSceneCompiler`: Automated pipeline to decompile scenes via `kprl16.exe`,
//!    transform dialogue with `rlBabel` codegen, and recompile via `rlc2026.exe` / `kprl16.exe`.

use encoding_rs::SHIFT_JIS;
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

// ============================================================================
// Constants & rlBabel Control Tokens
// ============================================================================

/// rlBabel control token bytes embedded in text strings
pub const TOKEN_NAME_LEFT: u8 = 0x01; // \{} speaker name start
pub const TOKEN_NAME_RIGHT: u8 = 0x02; // } speaker name end
pub const TOKEN_BREAK: u8 = 0x03; // \n hard line break
pub const TOKEN_SET_INDENT: u8 = 0x04; // set current X as left indent
pub const TOKEN_CLEAR_INDENT: u8 = 0x05; // \r clear indent + line break
pub const TOKEN_EMOJI_COLOR: u8 = 0x06; // \e{} color emoji
pub const TOKEN_EMOJI_MONO: u8 = 0x07; // \em{} mono emoji
pub const TOKEN_QUOTE: u8 = 0x08; // " double quote
pub const TOKEN_EMPHASIS: u8 = 0x09; // \b emphasis on (italic)
pub const TOKEN_REGULAR: u8 = 0x0A; // \u emphasis off (regular)
pub const TOKEN_BEGIN_GLOSS: u8 = 0x1F; // \g{} begin gloss tooltip

/// rlBabel load directive
pub const RLBABEL_LOAD_DIRECTIVE: &str = "#load 'rlBabel'";

/// Default VWF textout display subroutine label
pub const RLBABEL_DISPLAY_LABEL: &str = "__rlb_go_textoutdisplay__";

// ============================================================================
// 1. Thai Dictionary & Trie-based Word Segmentation
// ============================================================================

/// Node in the Thai Trie for lexical word lookup.
#[derive(Debug, Clone, Default)]
struct TrieNode {
    children: HashMap<char, TrieNode>,
    is_word: bool,
}

/// Trie-based Thai dictionary for maximal matching (longest prefix) word segmentation.
#[derive(Debug, Clone)]
pub struct ThaiDictionary {
    root: TrieNode,
    word_count: usize,
}

impl Default for ThaiDictionary {
    fn default() -> Self {
        Self::new_with_builtin_words()
    }
}

impl ThaiDictionary {
    /// Creates an empty Thai dictionary.
    pub fn new() -> Self {
        Self {
            root: TrieNode::default(),
            word_count: 0,
        }
    }

    /// Creates a dictionary pre-populated with common Thai words and CLANNAD visual novel vocabulary.
    pub fn new_with_builtin_words() -> Self {
        let mut dict = Self::new();
        dict.load_builtin_vocabulary();
        dict
    }

    /// Number of words in the dictionary.
    pub fn len(&self) -> usize {
        self.word_count
    }

    /// Whether the dictionary is empty.
    pub fn is_empty(&self) -> bool {
        self.word_count == 0
    }

    /// Inserts a word into the Trie.
    ///
    /// The key is stored with sara am decomposed, because the wrapper runs
    /// `decompose_sara_am` over the display text before segmenting it. A word
    /// list entry spelled with the composed U+0E33 would never match, so every
    /// word containing it was invisible to the segmenter and got broken
    /// mid-word at the line end.
    pub fn insert(&mut self, word: &str) {
        let decomposed = decompose_sara_am(word);
        let trimmed = decomposed.trim();
        if trimmed.is_empty() {
            return;
        }
        let mut node = &mut self.root;
        for c in trimmed.chars() {
            node = node.children.entry(c).or_default();
        }
        if !node.is_word {
            node.is_word = true;
            self.word_count += 1;
        }
    }

    /// Checks if a word exists in the Trie. Decomposes sara am first so a
    /// composed spelling finds the key [`Self::insert`] stored.
    pub fn contains(&self, word: &str) -> bool {
        let decomposed = decompose_sara_am(word);
        let mut node = &self.root;
        for c in decomposed.chars() {
            match node.children.get(&c) {
                Some(next) => node = next,
                None => return false,
            }
        }
        node.is_word
    }

    /// Loads additional words from a newline-delimited text file.
    pub fn load_file(&mut self, path: &Path) -> Result<usize> {
        let content = fs::read_to_string(path)?;
        let mut count = 0;
        for line in content.lines() {
            let w = line.trim();
            if !w.is_empty() && !w.starts_with('#') {
                self.insert(w);
                count += 1;
            }
        }
        Ok(count)
    }

    /// Finds the length (in characters) of the longest matching dictionary word starting at `start`.
    pub fn find_longest_match(&self, chars: &[char], start: usize) -> usize {
        let mut node = &self.root;
        let mut longest = 0;
        for (offset, &c) in chars[start..].iter().enumerate() {
            match node.children.get(&c) {
                Some(next) => {
                    node = next;
                    if node.is_word {
                        longest = offset + 1;
                    }
                }
                None => break,
            }
        }
        longest
    }

    /// Segments a continuous Thai string into a list of word tokens using maximal matching.
    pub fn segment(&self, text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let mut tokens = Vec::new();
        let mut i = 0;

        while i < chars.len() {
            // Non-Thai sequences (ASCII, spaces, punctuation, etc.)
            if !is_thai(chars[i]) {
                let start = i;
                if chars[i].is_whitespace() {
                    while i < chars.len() && chars[i].is_whitespace() {
                        i += 1;
                    }
                } else if chars[i].is_ascii_alphanumeric() {
                    while i < chars.len() && chars[i].is_ascii_alphanumeric() {
                        i += 1;
                    }
                } else {
                    i += 1;
                }
                tokens.push(chars[start..i].iter().collect());
                continue;
            }

            // Thai sequence: try longest match in Trie
            let match_len = self.find_longest_match(&chars, i);
            if match_len > 0 {
                tokens.push(chars[i..i + match_len].iter().collect());
                i += match_len;
            } else {
                // Fallback: segment single grapheme cluster
                let cluster_len = next_thai_cluster_len(&chars, i);
                tokens.push(chars[i..i + cluster_len].iter().collect());
                i += cluster_len;
            }
        }
        tokens
    }

    /// Inserts a break token (e.g. zero-width space `\u{200B}` or soft delimiter) between Thai words.
    pub fn insert_break_tokens(&self, text: &str, delimiter: &str) -> String {
        let tokens = self.segment(text);
        let mut out = String::new();
        for (idx, tok) in tokens.iter().enumerate() {
            if idx > 0 {
                let prev = &tokens[idx - 1];
                // Insert break delimiter between two adjacent Thai tokens without existing whitespace
                if contains_thai(prev)
                    && contains_thai(tok)
                    && !prev.ends_with(' ')
                    && !tok.starts_with(' ')
                {
                    out.push_str(delimiter);
                }
            }
            out.push_str(tok);
        }
        out
    }

    /// Pre-populates the dictionary with common Thai vocabulary and visual novel domain words.
    fn load_builtin_vocabulary(&mut self) {
        // CLANNAD character names & visual novel entities
        let clannad_terms = [
            "โอคาซากิ", "โทโมยะ", "ฟุรุคาวะ", "นางิสะ", "ฟุจิบายาชิ", "เคียว", "เรียว",
            "อิชิโนเสะ", "โคโตมิ", "ซาคากามิ", "โทโมโยะ", "อิบูกิ", "ฟูโกะ", "ซางาระ",
            "มิซาเอะ", "มิยาซาวะ", "ยูคิเนะ", "สึโนฮาระ", "โยเฮ", "เมย์", "โยชิโนะ",
            "ยูสุเกะ", "อากิโอะ", "ซานาเอะ", "โบตัน", "ดังโงะ", "ไดคาโซคุ", "ฮิคาริ",
            "ชมรมการละคร", "การละคร", "โรงเรียน", "ห้องเรียน", "คลานนาด", "อันปัง", "บาแก็ต",
            "แอกโซลอเติล", "มองโกเลีย", "บอมบิงเฮดส์", "สิบันดร", "โฮโลแกรม", "ไซบอร์ก",
            "เมดอินไชน่า", "จีนแผ่นดินใหญ่",
        ];
        for word in clannad_terms {
            self.insert(word);
        }

        // Common pronouns, particles, and conversational words
        let pronouns_particles = [
            "ฉัน", "ผม", "หนู", "ข้า", "เรา", "แก", "นาย", "เธอ", "คุณ", "มัน", "เขา", "พวกเรา",
            "พวกเขา", "พวกเธอ", "ใคร", "อะไร", "ที่ไหน", "เมื่อไหร่", "ทำไม", "อย่างไร", "ใช่",
            "ไม่ใช่", "เปล่า", "ครับ", "ค่ะ", "นะ", "นะครับ", "นะคะ", "จ้ะ", "จ๊ะ", "ละ", "ล่ะ",
            "สิ", "ซิ", "เหอะ", "เถอะ", "หรอก", "ว่ะ", "โว้ย", "เว้ย", "เอ้ย", "อ้าว", "โอ๊ย",
            "อ๋อ", "ฮึ", "ฮะ", "เฮ้ย", "อือ", "อืม", "เอ่อ", "ว้าว", "โห", "พฟฟฟฟฟ", "ตายละ",
            "ช่างมัน", "ช่างเถอะ", "จริงดิ", "จริงหรือ", "แน่นอน", "ขอโทษ", "ขอบคุณ", "ยินดี",
            "เหรอ", "หรือเปล่า", "หรือยัง", "หรือไม่", "ไหม", "มั้ย", "ด้วย", "กัน", "เอง",
            "นี่", "นั่น", "โน่น", "โน้น", "ตรงนี้", "ตรงนั้น", "โน้น", "นี้", "นั้น", "พวก",
            "ท่าน", "ตัวเอง", "อีก", "อีกแล้ว", "อีกที", "อีกคน", "อีกครั้ง", "อีกหน่อย", "อีกด้วย",
        ];
        for word in pronouns_particles {
            self.insert(word);
        }

        // Common verbs & actions
        let verbs = [
            "กิน", "ดื่ม", "นอน", "เดิน", "วิ่ง", "กระโดด", "พูด", "คุย", "บอก", "เล่า", "ถาม",
            "ตอบ", "ดู", "มอง", "เห็น", "ฟัง", "ได้ยิน", "คิด", "รู้สึก", "เข้าใจ", "รู้", "จำ",
            "ลืม", "รัก", "ชอบ", "เกลียด", "กลัว", "โกรธ", "ช่วย", "หา", "พบ", "เจอ", "เจอกัน",
            "เกิด", "ตาย", "ทำ", "สร้าง", "เปิด", "ปิด", "เริ่ม", "จบ", "หยุด", "รอ", "รับ",
            "ส่ง", "ชวน", "เตือน", "บ่น", "ยอมรับ", "ปฏิเสธ", "เรียน", "สอน", "ซื้อ", "ขาย",
            "แกล้ง", "หลับ", "ตื่น", "กอด", "จับ", "ปล่อย", "ขว้าง", "เตะ", "ต่อย", "ผลัก",
            "ดึง", "ชน", "ตก", "หล่น", "หลบ", "หนี", "สัญญา", "เลือก", "หวัง", "พยายาม",
            "ปรารถนา", "ตัดสินใจ", "เปลี่ยน", "พัก", "เล่น", "ร้องเพลง", "เต้น", "บิน", "จม",
            "ลอย", "เผา", "ล้าง", "ทำลาย", "พัง", "ซ่อม", "ปรึกษา", "แนะนำ", "อธิบาย", "บังคับ",
            "ชนะ", "แพ้", "ยอมแพ้", "สู้", "ต่อสู้", "ตรวจ", "แอบ", "ซ่อน", "ปรากฏ", "หาย",
            "ระวัง", "พลาด", "ติด", "หลุด", "สั่น", "ลังเล", "ขยับ", "สวม", "ใส่", "ถอด",
            "ชี้", "สะบัด", "หัน", "ก้ม", "เงย", "ลุก", "ตะโกน", "กระซิบ", "ถอนหายใจ", "หาว",
            "พ่น", "จิบ", "ยิ้ม", "หัวเราะ", "ร้องไห้", "ซบ", "แตะ", "ลาก", "ไล่", "แลก",
            "ฟัน", "ขัน", "โกหก", "กุขึ้นมา", "อัดทับ", "หัก", "ปิด", "ไป", "มา", "อยู่",
            "นั่ง", "ยืน", "ขึ้น", "ลง", "เข้า", "ออก", "ข้าม", "ผ่าน", "ถึง", "เอา", "ให้",
            "ได้", "ใส่", "ใช้", "ทำไม", "ไว้", "แต่ง", "ร้อง", "เตือน", "สังเกต", "ร่าย",
            "สบตา", "ตัดสินใจ", "ควบ", "ควบม้า", "กระแทก", "ชง", "ผ่อนคลาย", "รวม", "จ้อง",
            "หลุด", "พ่น", "ระบาย", "งีบ", "เขย่า", "แตะ", "หลบ", "ลืมตา", "หลับตา", "อวด",
        ];
        for word in verbs {
            self.insert(word);
        }

        // Common nouns & concepts
        let nouns = [
            "คน", "มนุษย์", "เด็ก", "ผู้ใหญ่", "ผู้ชาย", "ผู้หญิง", "เด็กผู้ชาย", "เด็กผู้หญิง",
            "เพื่อน", "พี่", "น้อง", "พ่อ", "แม่", "ลูก", "ครอบครัว", "ครู", "อาจารย์",
            "นักเรียน", "นักศึกษา", "รุ่นพี่", "รุ่นน้อง", "ชมรม", "รักบี้", "สมาชิก", "โต๊ะ",
            "เก้าอี้", "กระดาน", "ชอล์ก", "สมุด", "หนังสือ", "ปากกา", "ดินสอ", "ยางลบ",
            "กระเป๋า", "เสื้อ", "กางเกง", "กระโปรง", "รองเท้า", "ถุงเท้า", "แว่นตา", "นาฬิกา",
            "บ้าน", "ห้อง", "เตียง", "ผ้าห่ม", "หมอน", "เพดาน", "ข้าว", "อาหาร", "ข้าวเช้า",
            "ข้าวเที่ยง", "ข้าวเย็น", "กาแฟ", "ชา", "น้ำ", "ขนม", "ขนมปัง", "ก๋วยเตี๋ยว",
            "มิกซ์เทป", "เทป", "คาสเซ็ต", "เพลง", "ดนตรี", "เสียง", "รูป", "ภาพ", "ท้องฟ้า",
            "เมฆ", "ลม", "ฝน", "แดด", "แสง", "เงา", "ต้นไม้", "ซากุระ", "ดอกไม้", "ใบไม้",
            "ภูเขา", "เนิน", "ถนน", "ทาง", "ทางเดิน", "เมือง", "โลก", "อารยธรรม", "อนาคต",
            "อดีต", "ปัจจุบัน", "เวลา", "วัน", "เดือน", "ปี", "เช้า", "เที่ยง", "บ่าย", "เย็น",
            "ค่ำ", "กลางคืน", "หัวใจ", "ใจ", "หน้า", "ตา", "หู", "จมูก", "ปาก", "ฟัน", "ลิ้น",
            "คอ", "แขน", "ขา", "มือ", "นิ้ว", "เท้า", "ไหล่", "ต้นคอ", "ร่างกาย", "วิญญาณ",
            "ความคิด", "ความรู้สึก", "ความทรงจำ", "ความรัก", "ความฝัน", "ความจริง", "ความสุข",
            "ความเศร้า", "ความหวัง", "ความกังวล", "ความเงียบ", "ปาฏิหาริย์", "แสงสว่าง",
            "ความมืด", "สายฟ้า", "หิมะ", "มุกตลก", "เนื้อเพลง", "ข้อดี", "บทเรียน", "ไวยากรณ์",
            "อังกฤษ", "คาบ", "คาบเรียน", "ช่วงพัก", "โรงอาหาร", "บัตรอาหาร", "ถาดอาหาร",
            "ชาม", "มาตรฐาน", "ทองคำ", "ฮิปฮอป", "ป๊อป", "ญี่ปุ่น", "จีน", "แผ่นดินใหญ่",
            "เรื่อง", "เรื่องราว", "คาถา", "วิเศษ", "ฝีเท้า", "คำตอบ", "พลัง", "สิ่ง",
            "ของ", "ที่นั่ง", "ท่าทาง", "อารมณ์", "ช่วงเวลา", "ความลับ", "ความลังเล",
        ];
        for word in nouns {
            self.insert(word);
        }

        // Common conjunctions, adverbs, modifiers & prepositions
        let modifiers = [
            "และ", "หรือ", "แต่", "เพราะ", "เนื่องจาก", "ดังนั้น", "เพราะฉะนั้น", "ถ้า", "หาก",
            "แม้ว่า", "ถึงแม้", "เพื่อ", "สำหรับ", "กับ", "แก่", "แด่", "ต่อ", "ใน", "บน",
            "ล่าง", "ใต้", "ข้าง", "นอก", "ระหว่าง", "ก่อน", "หลัง", "ขณะ", "ตอน", "เมื่อ",
            "ที่", "ซึ่ง", "อัน", "จึง", "ก็", "ย่อม", "อาจ", "คง", "น่าจะ", "ต้อง", "ควร",
            "กำลัง", "ได้", "แล้ว", "เคย", "จะ", "ยิ่ง", "กว่า", "ที่สุด", "มาก", "น้อย",
            "นิด", "หน่อย", "เสมอ", "ตลอด", "บ่อย", "นาน", "ช้า", "เร็ว", "ทันที", "เดี๋ยวนี้",
            "ตรงนี้", "ตรงนั้น", "โน่น", "นี่", "นั่น", "ทั้ง", "ทั้งหมด", "ทุกคน", "ทุกสิ่ง",
            "คนเดียว", "ด้วยกัน", "เหมือน", "เหมือนกับ", "คล้าย", "ต่าง", "ต่างหาก", "แทนที่",
            "สักพัก", "ร้อยปี", "เต็มๆ", "ครึ่งหลับครึ่งตื่น", "งัวเงีย", "สุดๆ", "เยี่ยมมาก",
            "สง่างาม", "ไร้สาระ", "โง่", "จริงจัง", "น่าขยะแขยง", "แปลก", "ตลก", "น่าขนลุก",
            "หน้าด้าน", "ใจกว้าง", "หมดแรง", "เงียบ", "สงบ", "แน่น", "เต็ม", "โปรด", "ดี",
            "ยัง", "พอ", "ดีพอ", "ด้วยซ้ำ", "ตรงๆ", "แท้ๆ", "อ้อมค้อม", "มากมาย", "เห็นได้ชัด",
            "เช่นกัน", "เช่น", "อย่างยิ่ง", "แค่นั้น", "เท่านี้", "เท่านั้น", "เป็นต้น",
        ];
        for word in modifiers {
            self.insert(word);
        }
    }
}

/// Helper to determine the length of a single Thai grapheme cluster starting at `start`.
fn next_thai_cluster_len(chars: &[char], start: usize) -> usize {
    if start >= chars.len() {
        return 0;
    }
    let mut i = start;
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
    i - start
}

/// Check if character is an assigned Thai Unicode code point.
/// Rewrites sara am (U+0E33) as nikhahit + sara aa, moving any tone mark
/// between them, so text and dictionary keys are spelled the same way. Mirrors
/// the identical pass the compiler runs over display text before wrapping.
pub fn decompose_sara_am(text: &str) -> String {
    const SARA_AM: char = '\u{0E33}';
    const NIKHAHIT: char = '\u{0E4D}';
    const SARA_AA: char = '\u{0E32}';
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if is_consonant(chars[i]) && i + 1 < chars.len() {
            // Consonant + tone + am, and consonant + am + tone, both land as
            // consonant + nikhahit + tone + sara aa.
            if is_tone(chars[i + 1]) && i + 2 < chars.len() && chars[i + 2] == SARA_AM {
                out.extend([chars[i], NIKHAHIT, chars[i + 1], SARA_AA]);
                i += 3;
                continue;
            }
            if chars[i + 1] == SARA_AM && i + 2 < chars.len() && is_tone(chars[i + 2]) {
                out.extend([chars[i], NIKHAHIT, chars[i + 2], SARA_AA]);
                i += 3;
                continue;
            }
            if chars[i + 1] == SARA_AM {
                out.extend([chars[i], NIKHAHIT, SARA_AA]);
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn is_thai(c: char) -> bool {
    matches!(c, '\u{0E01}'..='\u{0E3A}' | '\u{0E3F}'..='\u{0E5B}')
}

/// Check if string contains at least one Thai character.
pub fn contains_thai(s: &str) -> bool {
    s.chars().any(is_thai)
}

/// Check if character is a Thai consonant (Ko Kai to Ho Nokhuk).
pub fn is_consonant(c: char) -> bool {
    ('\u{0E01}'..='\u{0E2E}').contains(&c)
}

/// Check if character is an above vowel or mark (Level +1).
pub fn is_above(c: char) -> bool {
    matches!(c, '\u{0E31}' | '\u{0E34}'..='\u{0E37}' | '\u{0E47}' | '\u{0E4C}'..='\u{0E4E}')
}

/// Check if character is a below vowel or mark (Level -1).
pub fn is_below(c: char) -> bool {
    matches!(c, '\u{0E38}'..='\u{0E3A}')
}

/// Check if character is a tone mark (Level +2 / +1).
pub fn is_tone(c: char) -> bool {
    matches!(c, '\u{0E48}'..='\u{0E4B}')
}

// ============================================================================
// 2. Speaker Tag & Name Window Parsing
// ============================================================================

/// Parsed speaker tag information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeakerTag {
    /// Raw tag string including delimiters (e.g. `\{女の子}`, `\{\m{B}}`).
    pub raw: String,
    /// Speaker name content (e.g. `女の子`, `\m{B}`).
    pub name: String,
    /// Whether this tag uses a dynamic macro/variable reference (e.g. `\m{B}` or `\l{A}`).
    pub is_variable: bool,
}

impl SpeakerTag {
    /// Attempts to parse a speaker tag from the beginning of a dialogue string.
    pub fn parse(text: &str) -> Option<(SpeakerTag, &str)> {
        if !text.starts_with(r"\{") {
            return None;
        }
        let chars: Vec<char> = text.chars().collect();
        let mut depth = 0;
        let mut end_char_idx = None;
        for (i, &c) in chars.iter().enumerate() {
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    end_char_idx = Some(i);
                    break;
                }
            }
        }
        let end_idx = end_char_idx?;
        let raw: String = chars[..=end_idx].iter().collect();
        let name: String = chars[2..end_idx].iter().collect();
        let is_variable = name.starts_with(r"\m{") || name.starts_with(r"\l{");
        let byte_end = text.char_indices().nth(end_idx + 1).map(|(b, _)| b).unwrap_or(text.len());
        Some((
            SpeakerTag {
                raw,
                name,
                is_variable,
            },
            &text[byte_end..],
        ))
    }

    /// Formats the speaker tag for rlBabel stream tokenization.
    pub fn to_rlbabel_token_string(&self) -> String {
        format!(
            "{}{}{}",
            TOKEN_NAME_LEFT as char, self.name, TOKEN_NAME_RIGHT as char
        )
    }
}

// ============================================================================
// 3. CodeGen Mode & Configuration
// ============================================================================

/// Code generation mode for `rlBabel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeGenMode {
    /// Injects `#load 'rlBabel'` header directive into `.org` and preserves resource format.
    MacroHeader,
    /// Generates `#textout` macro calls wrapping dialogue strings.
    DirectTextout,
    /// Emits low-level `CallDLL` + `__rlb_go_textoutdisplay__` routine calls.
    BytecodeLoop,
}

/// Configuration for `RlBabelCodeGen`.
#[derive(Debug, Clone)]
pub struct RlBabelCodeGenConfig {
    /// Code generation mode.
    pub mode: CodeGenMode,
    /// Break token delimiter inserted between Thai words (default: `\u{200B}` zero-width space).
    pub break_delimiter: String,
    /// Normalize ASCII punctuation to fullwidth CP932 equivalents.
    pub normalize_punctuation: bool,
    /// Collapse adjacent Thai spaces.
    pub collapse_thai_spaces: bool,
    /// Inject `#load 'rlBabel'` directive into `.org` headers.
    pub inject_load_directive: bool,
    /// The DLL slot index assigned to `rlBabel` (default: 0).
    pub dll_slot: i32,
}

impl Default for RlBabelCodeGenConfig {
    fn default() -> Self {
        Self {
            mode: CodeGenMode::MacroHeader,
            break_delimiter: "\u{200B}".to_string(),
            normalize_punctuation: true,
            collapse_thai_spaces: true,
            inject_load_directive: true,
            dll_slot: 1,
        }
    }
}

// ============================================================================
// 4. RlBabelCodeGen Engine
// ============================================================================

/// Code generator and script transformer for `rlBabel`.
#[derive(Debug, Clone)]
pub struct RlBabelCodeGen {
    config: RlBabelCodeGenConfig,
    dict: ThaiDictionary,
}

impl RlBabelCodeGen {
    /// Creates a new `RlBabelCodeGen` with default configuration and dictionary.
    pub fn new() -> Self {
        Self {
            config: RlBabelCodeGenConfig::default(),
            dict: ThaiDictionary::default(),
        }
    }

    /// Creates a new `RlBabelCodeGen` with custom configuration and dictionary.
    pub fn with_config(config: RlBabelCodeGenConfig, dict: ThaiDictionary) -> Self {
        Self { config, dict }
    }

    /// Reference to the active configuration.
    pub fn config(&self) -> &RlBabelCodeGenConfig {
        &self.config
    }

    /// Reference to the active dictionary.
    pub fn dictionary(&self) -> &ThaiDictionary {
        &self.dict
    }

    /// Mutable reference to the active dictionary (e.g. to add custom words).
    pub fn dictionary_mut(&mut self) -> &mut ThaiDictionary {
        &mut self.dict
    }

    /// Normalizes punctuation, collapses spaces, and segments Thai dialogue text.
    pub fn format_thai_dialogue(&self, text: &str) -> String {
        let mut s = text.to_string();
        if self.config.collapse_thai_spaces {
            s = collapse_thai_spaces(&s);
        }
        if self.config.normalize_punctuation {
            s = normalize_punctuation(&s);
        }

        // Split text on tags (e.g. `\{...}`, `\m{...}`, `\wait{...}`) to preserve tags intact
        let parts = split_tags(&s);
        let mut formatted = String::new();
        for part in parts {
            if part.starts_with('\\') || !contains_thai(&part) {
                formatted.push_str(&part);
            } else {
                let segmented = self.dict.insert_break_tokens(&part, &self.config.break_delimiter);
                formatted.push_str(&segmented);
            }
        }
        formatted
    }

    /// Transforms a single raw dialogue line (e.g. `<0015> ...`).
    pub fn transform_dialogue_line(&self, raw_line: &str) -> Option<String> {
        let (prefix, text) = dialog_line(raw_line)?;
        if !contains_thai(text) {
            return Some(raw_line.to_string());
        }

        let formatted = self.format_thai_dialogue(text);
        Some(format!("{prefix} {formatted}"))
    }

    /// Transforms an entire `.utf` resource file content.
    /// Returns `(updated_content, transformed_dialogue_count)`.
    pub fn transform_resource_content(&self, content: &str) -> (String, usize) {
        let mut output = String::new();
        let mut transformed_count = 0;

        for line in content.lines() {
            if let Some(transformed) = self.transform_dialogue_line(line) {
                if transformed != line {
                    transformed_count += 1;
                }
                output.push_str(&transformed);
            } else {
                output.push_str(line);
            }
            output.push_str("\r\n");
        }

        (output, transformed_count)
    }

    /// Transforms an `.org` script content:
    /// 1. Injects `#load 'rlBabel'` header directive if configured and missing.
    /// 2. Rewrites `#resource` and `#file` references for temporary build artifacts.
    pub fn transform_org_content(
        &self,
        org: &str,
        scene: &str,
        ext: &str,
        temp_resource_name: &str,
    ) -> String {
        let base_res = format!("{scene}.{ext}");
        let mut s = org.replace(
            &format!("#resource '{base_res}'"),
            &format!("#resource '{temp_resource_name}'"),
        );
        s = s.replace(
            &format!("#file '{scene}.TXT.rl'"),
            &format!("#file '{scene}_temp.TXT.rl'"),
        );
        s = s.replace(
            &format!("#file '{scene}.TXT'"),
            &format!("#file '{scene}_temp.TXT'"),
        );

        if self.config.inject_load_directive && !s.contains(RLBABEL_LOAD_DIRECTIVE) {
            s = self.inject_load_header(&s);
        }

        if self.config.mode == CodeGenMode::BytecodeLoop
            && !s.contains(RLBABEL_DISPLAY_LABEL)
        {
            s.push_str("\r\n");
            s.push_str(&self.generate_bytecode_subroutine());
        }

        s
    }

    /// Injects `#load 'rlBabel'` at the top of the `.org` script after encoding directives.
    pub fn inject_load_header(&self, org: &str) -> String {
        let mut lines: Vec<&str> = org.lines().collect();
        let mut insert_idx = 0;
        for (idx, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("{-#") || trimmed.is_empty() || trimmed.starts_with("//") {
                insert_idx = idx + 1;
            } else {
                break;
            }
        }
        lines.insert(insert_idx, RLBABEL_LOAD_DIRECTIVE);
        lines.join("\r\n") + "\r\n"
    }

    /// Generates the RealLive bytecode display subroutine (`__rlb_go_textoutdisplay__`).
    pub fn generate_bytecode_subroutine(&self) -> String {
        let dll = self.config.dll_slot;
        format!(
            "#label {RLBABEL_DISPLAY_LABEL}\r\n\
               DisableAutoSavepoints\r\n\
             #label __rlb_go_display_loop__\r\n\
               CallDLL({dll}, 12, __addr(__rlb_buffer), __addr(__rlb_temp0))\r\n\
               goto_case __rlb_temp0\r\n\
                 case 1: goto __rlb_go_display_end__\r\n\
                 case 2: goto __rlb_go_display_print__\r\n\
                 case 3: goto __rlb_go_display_newline__\r\n\
                 case 4: goto __rlb_go_display_newscreen__\r\n\
                 case 5: goto __rlb_go_display_setindent__\r\n\
                 case 6: goto __rlb_go_display_clearindent__\r\n\
                 default: goto __rlb_go_display_end__\r\n\
             \r\n\
             #label __rlb_go_display_print__\r\n\
               strout __rlb_buffer\r\n\
               TextPosX __rlb_temp0\r\n\
               goto __rlb_go_display_loop__\r\n\
             \r\n\
             #label __rlb_go_display_newline__\r\n\
               br\r\n\
               goto __rlb_go_display_loop__\r\n\
             \r\n\
             #label __rlb_go_display_newscreen__\r\n\
               page\r\n\
               TextPos (0, 0)\r\n\
               CallDLL({dll}, 13, __addr(__rlb_buffer))\r\n\
               goto __rlb_go_display_loop__\r\n\
             \r\n\
             #label __rlb_go_display_setindent__\r\n\
               SetIndent\r\n\
               goto __rlb_go_display_loop__\r\n\
             \r\n\
             #label __rlb_go_display_clearindent__\r\n\
               ClearIndent\r\n\
               goto __rlb_go_display_loop__\r\n\
             \r\n\
             #label __rlb_go_display_end__\r\n\
               EnableAutoSavepoints\r\n\
               ret\r\n"
        )
    }
}

// ============================================================================
// 5. Automated Batch Pipeline & Scene Compiler
// ============================================================================

/// Compilation options for `RlBabelSceneCompiler`.
#[derive(Debug, Clone)]
pub struct RlBabelCompileOptions {
    pub root: PathBuf,
    pub decompiled: PathBuf,
    pub compiler: PathBuf,
    pub kprl: PathBuf,
    pub kfn: PathBuf,
    pub seen: PathBuf,
    /// `Gameexe.ini` for `rlc -i` (its `#NAMAE` table makes `\{Name}` speaker
    /// tags encode as bare CP932 keys instead of the `"`-injecting fallback).
    pub gameexe: Option<PathBuf>,
    pub codegen: RlBabelCodeGen,
}

/// Report for a single scene compilation.
#[derive(Debug, Clone)]
pub struct SceneCompileReport {
    pub scene: String,
    pub dialogue_lines_transformed: usize,
    pub binary_path: PathBuf,
    pub packed_into_seen: bool,
}

/// Batch compile report summary.
#[derive(Debug, Clone)]
pub struct BatchCompileReport {
    pub total_scenes: usize,
    pub successful_scenes: usize,
    pub failed_scenes: Vec<(String, String)>,
}

/// Automated `rlBabel` scene compiler pipeline.
pub struct RlBabelSceneCompiler {
    options: RlBabelCompileOptions,
}

impl RlBabelSceneCompiler {
    /// Creates a new `RlBabelSceneCompiler` with the provided options.
    pub fn new(options: RlBabelCompileOptions) -> Self {
        Self { options }
    }

    /// Reference to compilation options.
    pub fn options(&self) -> &RlBabelCompileOptions {
        &self.options
    }

    /// Decompiles a `Seen.txt` container or single scene using `kprl16.exe`.
    pub fn decompile_scene(&self, scene: &str) -> Result<String> {
        let mut cmd = Command::new(&self.options.kprl);
        cmd.arg("-x")
            .arg("-o")
            .arg(&self.options.decompiled)
            .arg(&self.options.seen);
        if !scene.is_empty() && scene != "ALL" {
            cmd.arg(format!("{scene}.TXT"));
        }
        cmd.current_dir(&self.options.root);
        run_process(&mut cmd)
    }

    /// Transforms and compiles a single scene with `rlBabel` codegen.
    pub fn compile_scene(&self, supplied: &str) -> Result<SceneCompileReport> {
        let scene = supplied
            .trim()
            .to_ascii_uppercase()
            .replace(".TXT", "")
            .replace(".RL", "");

        let sjs = self.options.decompiled.join(format!("{scene}.sjs"));
        let (resource, is_utf) = if sjs.exists() {
            (sjs, false)
        } else {
            (self.options.decompiled.join(format!("{scene}.utf")), true)
        };
        let org = self.options.decompiled.join(format!("{scene}.org"));

        if !resource.exists() || !org.exists() {
            return Err(format!("missing source resource or .org for {scene}").into());
        }

        let ext = if is_utf { "utf" } else { "sjs" };
        let temp_resource_name = format!("{scene}_temp.{ext}");
        let temp_resource = self.options.decompiled.join(&temp_resource_name);
        let temp_org = self.options.decompiled.join(format!("{scene}_temp.org"));

        // 1. Read source dialogue resource and apply rlBabel formatting
        let source = read_utf8_lossy(&resource)?;
        let (updated, thai_lines) = self.options.codegen.transform_resource_content(&source);

        if is_utf {
            fs::write(&temp_resource, updated.as_bytes())?;
        } else {
            fs::write(&temp_resource, encode_sjis_lossy(&updated))?;
        }

        // 2. Read and transform .org script
        let (org_text, org_encoding) = decode_text_auto(&fs::read(&org)?);
        let updated_org = self.options.codegen.transform_org_content(
            &org_text,
            &scene,
            ext,
            &temp_resource_name,
        );

        fs::write(
            &temp_org,
            match org_encoding {
                TextEncoding::Utf8 => updated_org.into_bytes(),
                TextEncoding::ShiftJis => encode_sjis_lossy(&updated_org),
            },
        )?;

        // 3. Invoke rlc2026.exe compiler
        let _ = fs::remove_file(self.options.decompiled.join(format!("{scene}_temp.TXT")));
        let _ = fs::remove_file(self.options.decompiled.join(format!("{scene}_temp.TXT.rl")));

        let mut compiler_cmd = Command::new(&self.options.compiler);
        compiler_cmd.arg("-K").arg(&self.options.kfn);
        if let Some(gx) = &self.options.gameexe {
            compiler_cmd.arg("-i").arg(gx);
        }
        compiler_cmd
            .arg("-metadata=false")
            // Quote standalone #res dialogue text so SJIS gaiji (lead
            // 0xF0-0xFC) trail bytes are not read as opcode-stream control
            // codes -- an unquoted 0x40 ('@') desyncs the scene thread.
            .arg("-quote-res-text")
            .arg("-d")
            .arg(&self.options.decompiled)
            .arg(&temp_org)
            .current_dir(&self.options.root);

        let output = run_process(&mut compiler_cmd)?;

        // 4. Locate compiled binary
        let candidates = [
            format!("{scene}_temp.TXT"),
            format!("{scene}_temp.TXT.rl"),
            format!("{scene}.TXT"),
            format!("{scene}.TXT.rl"),
        ];
        let temp_binary = candidates
            .into_iter()
            .map(|n| self.options.decompiled.join(n))
            .find(|p| p.exists())
            .ok_or_else(|| {
                format!(
                    "compiler produced no binary for {scene}: {output}"
                )
            })?;

        let final_txt = self.options.decompiled.join(format!("{scene}.TXT"));
        let final_rl = self.options.decompiled.join(format!("{scene}.TXT.rl"));
        copy_if_different(&temp_binary, &final_txt)?;
        copy_if_different(&temp_binary, &final_rl)?;

        // 5. Pack into Seen.txt container
        let mut kprl_cmd = Command::new(&self.options.kprl);
        kprl_cmd
            .arg("-a")
            .arg(&self.options.seen)
            .arg(format!("{scene}.TXT"))
            .current_dir(&self.options.decompiled);
        run_process(&mut kprl_cmd)?;

        // 6. Clean up temporary files
        let _ = fs::remove_file(&temp_resource);
        let _ = fs::remove_file(&temp_org);
        if temp_binary != final_txt && temp_binary != final_rl {
            let _ = fs::remove_file(&temp_binary);
        }

        Ok(SceneCompileReport {
            scene,
            dialogue_lines_transformed: thai_lines,
            binary_path: final_txt,
            packed_into_seen: true,
        })
    }

    /// Compiles all scenes in the decompiled directory containing Thai dialogue.
    pub fn compile_all(&self) -> Result<BatchCompileReport> {
        let mut scenes = Vec::new();
        for entry in fs::read_dir(&self.options.decompiled)? {
            let path = entry?.path();
            let stem = path
                .file_stem()
                .and_then(std::ffi::OsStr::to_str)
                .unwrap_or_default();
            if matches!(
                path.extension().and_then(std::ffi::OsStr::to_str),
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
        let mut failed = Vec::new();

        for scene in &scenes {
            match self.compile_scene(scene) {
                Ok(_) => ok += 1,
                Err(e) => failed.push((scene.clone(), e.to_string())),
            }
        }

        Ok(BatchCompileReport {
            total_scenes: total,
            successful_scenes: ok,
            failed_scenes: failed,
        })
    }
}

// ============================================================================
// 6. Utility Functions (Normalization, Tag Splitting, Encodings)
// ============================================================================

/// Converts ASCII punctuation to fullwidth CP932 equivalents to avoid halfwidth font compression.
pub fn normalize_punctuation(s: &str) -> String {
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

/// Collapses redundant spaces between adjacent Thai characters.
pub fn collapse_thai_spaces(s: &str) -> String {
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

/// Parses `<0000> Dialogue text` into line prefix and dialogue text.
pub fn dialog_line(line: &str) -> Option<(&str, &str)> {
    let end = line.find("> ")?;
    let prefix = &line[..=end];
    if prefix.starts_with('<') && line[1..end].chars().all(|c| c.is_ascii_digit()) {
        let text = line[end + 2..].split("//").next().unwrap_or("").trim_end();
        Some((prefix, text))
    } else {
        None
    }
}

/// Splits a dialogue string on RealLive inline formatting tags (`\{...}`, `\m{...}`, `\wait{...}`, etc.).
pub fn split_tags(text: &str) -> Vec<String> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    ShiftJis,
}

pub fn decode_text_auto(bytes: &[u8]) -> (String, TextEncoding) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), TextEncoding::Utf8),
        Err(_) => (decode_sjis(bytes), TextEncoding::ShiftJis),
    }
}

pub fn decode_sjis(bytes: &[u8]) -> String {
    let (s, _, _) = SHIFT_JIS.decode(bytes);
    s.into_owned()
}

pub fn encode_sjis_lossy(s: &str) -> Vec<u8> {
    let (bytes, _, _) = SHIFT_JIS.encode(s);
    bytes.into_owned()
}

fn read_utf8_lossy(path: &Path) -> Result<String> {
    Ok(String::from_utf8_lossy(&fs::read(path)?).into_owned())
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

// ============================================================================
// 7. Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_thai_trie_insert_and_contains() {
        let mut dict = ThaiDictionary::new();
        assert_eq!(dict.len(), 0);
        dict.insert("โรงเรียน");
        dict.insert("นักเรียน");
        assert_eq!(dict.len(), 2);
        assert!(dict.contains("โรงเรียน"));
        assert!(dict.contains("นักเรียน"));
        assert!(!dict.contains("อาจารย์"));
    }

    #[test]
    fn test_thai_trie_maximal_matching_segmentation() {
        let dict = ThaiDictionary::default();
        let tokens = dict.segment("ฉันไปโรงเรียนกับเพื่อน");
        assert!(tokens.contains(&"ฉัน".to_string()));
        assert!(tokens.contains(&"ไป".to_string()));
        assert!(tokens.contains(&"โรงเรียน".to_string()));
        assert!(tokens.contains(&"กับ".to_string()));
        assert!(tokens.contains(&"เพื่อน".to_string()));
    }

    #[test]
    fn test_clannad_character_names_segmentation() {
        let dict = ThaiDictionary::default();
        let tokens = dict.segment("โทโมยะคุยกับนางิสะเรื่องดังโงะ");
        assert_eq!(
            tokens,
            vec!["โทโมยะ", "คุย", "กับ", "นางิสะ", "เรื่อง", "ดังโงะ"]
        );
    }

    #[test]
    fn test_insert_break_tokens() {
        let dict = ThaiDictionary::default();
        let result = dict.insert_break_tokens("ฉันรักเธอ", "|");
        assert_eq!(result, "ฉัน|รัก|เธอ");
    }

    #[test]
    fn test_speaker_tag_parsing() {
        let line = r#"\{女の子}เอ่อ... สวัสดีค่ะ"#;
        let (tag, rem) = SpeakerTag::parse(line).unwrap();
        assert_eq!(tag.name, "女の子");
        assert_eq!(tag.raw, r#"\{女の子}"#);
        assert!(!tag.is_variable);
        assert_eq!(rem, "เอ่อ... สวัสดีค่ะ");

        let var_line = r#"\{\m{B}}เธออีกแล้วเหรอ...?"#;
        let (var_tag, var_rem) = SpeakerTag::parse(var_line).unwrap();
        assert_eq!(var_tag.name, r"\m{B}");
        assert!(var_tag.is_variable);
        assert_eq!(var_rem, "เธออีกแล้วเหรอ...?");
    }

    #[test]
    fn test_format_thai_dialogue_preserves_tags() {
        let codegen = RlBabelCodeGen::new();
        let line = r#"<0002> \{\m{B}}เธออีกแล้วเหรอ...?"#;
        let transformed = codegen.transform_dialogue_line(line).unwrap();
        assert!(transformed.starts_with("<0002> \\{\\m{B}}"));
        assert!(transformed.contains("เธอ"));
        assert!(transformed.contains("อีก"));
    }

    #[test]
    fn test_inject_load_directive() {
        let codegen = RlBabelCodeGen::new();
        let org = "{-# cp utf8 #-}\r\n#file 'SEEN0415.TXT'\r\n#resource 'SEEN0415.utf'\r\n";
        let updated = codegen.inject_load_header(org);
        assert!(updated.contains(RLBABEL_LOAD_DIRECTIVE));
        let lines: Vec<&str> = updated.lines().collect();
        assert_eq!(lines[0], "{-# cp utf8 #-}");
        assert_eq!(lines[1], RLBABEL_LOAD_DIRECTIVE);
    }

    #[test]
    fn test_transform_org_content_rewrites_temp_resources() {
        let codegen = RlBabelCodeGen::new();
        let org = "#file 'SEEN0415.TXT'\r\n#resource 'SEEN0415.utf'\r\n";
        let transformed =
            codegen.transform_org_content(org, "SEEN0415", "utf", "SEEN0415_temp.utf");
        assert!(transformed.contains("#resource 'SEEN0415_temp.utf'"));
        assert!(transformed.contains("#file 'SEEN0415_temp.TXT'"));
        assert!(transformed.contains(RLBABEL_LOAD_DIRECTIVE));
    }

    #[test]
    fn test_generate_bytecode_subroutine() {
        let codegen = RlBabelCodeGen::new();
        let sub = codegen.generate_bytecode_subroutine();
        assert!(sub.contains(RLBABEL_DISPLAY_LABEL));
        assert!(sub.contains("CallDLL(1, 12,"));
        assert!(sub.contains("strout __rlb_buffer"));
        assert!(sub.contains("TextPosX __rlb_temp0"));
        assert!(sub.contains("goto_case __rlb_temp0"));
    }
}
