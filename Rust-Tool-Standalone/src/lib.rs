//! CLANNAD Pure Standalone RealLive Toolchain & Engine Library.
//!
//! Provides native RealLive bytecode compilation, in-memory Seen.txt container archiving,
//! vector font shaping, Thai PUA Gaiji 2-byte encoding, and translation extraction/injection.

pub mod archive;
pub mod bytecode;
pub mod compiler;
pub mod font;
pub mod g00;
pub mod game_rules;
pub mod pipeline;
pub mod pua;
pub mod resource_audit;
pub mod scene_tools;
pub mod translation;
pub mod ui;

pub use pipeline::{
    compile_all_to_archive, compile_all_to_dir, compile_scenario_with_translation,
    compile_scene_source, compile_scenes_batch, find_scene_template, find_scene_translation,
    is_protected_system_scene, patch_seen_archive, patch_seen_file, CompiledScene, PipelineError,
    PROTECTED_SYSTEM_SCENE_IDS, THAI_SCENE_IDS,
};

pub use compiler::{
    build_dramatis_table, build_kidoku_table, build_seen_end_trailer, compile_scene,
    emit_int_literal, emit_operator, emit_var_deref, encode_dialogue_line,
    encode_dialogue_text_body, encode_dynamic_placeholder, encode_speaker_tag_bytes, encode_text,
    parse_bank_name, parse_module_name, BinaryOp, CodeGenerator, CodegenError, CompileError,
    Directive, Expr, Lexer, OpcodeHeader, ParseError, Parser, RealLiveHeader, Scenario,
    SelectChoice, Stmt, Token, TokenKind, UnaryOp, BANK_INT_A, BANK_INT_B, BANK_INT_C,
    BANK_INT_D, BANK_INT_E, BANK_INT_F, BANK_INT_G, BANK_INT_L, BANK_INT_Z, BANK_STR_K,
    BANK_STR_M, BANK_STR_S, COMPILER_VERSION_10002, ENTRY_POINTS_COUNT, HEADER_SIZE,
    MAGIC_COMPRESSED, MAGIC_KPRL, MAGIC_RDRL, MOD_BGM, MOD_GRP, MOD_JMP, MOD_KOE, MOD_MEM,
    MOD_MSG, MOD_PCM, MOD_SCR, MOD_SE, MOD_SEL, MOD_STR, MOD_SYS, OP_ADD, OP_ASSIGN,
    OP_ASSIGN_ADD, OP_ASSIGN_AND, OP_ASSIGN_DIV, OP_ASSIGN_MOD, OP_ASSIGN_MUL, OP_ASSIGN_OR,
    OP_ASSIGN_SHL, OP_ASSIGN_SHR, OP_ASSIGN_SUB, OP_ASSIGN_XOR, OP_BIT_AND, OP_BIT_OR,
    OP_BIT_XOR, OP_DIV, OP_EQ, OP_GE, OP_GT, OP_LE, OP_LOGICAL_AND, OP_LOGICAL_OR, OP_LT,
    OP_MOD, OP_MUL, OP_NE, OP_SHL, OP_SHR, OP_SUB, SEEN_END_BYTES, SEEN_END_TRAILER_SIZE,
};

pub use archive::{
    apply_cfv_subkey, apply_reallive_xor_mask, apply_xor_subkeys, compress_and_encrypt,
    compress_reallive_lz77, compress_reallive_lz77_with_header, decompress_reallive_lz77,
    decompress_reallive_lz77_auto, decrypt_and_decompress, format_scene_filename,
    parse_scene_id_from_filename, ArchiveError, SeenArchive, SeenTocEntry, XorSubkey,
    CFV_LENGTH, CFV_OFFSET, EMPTY_ARCHIVE_MAGIC, KEY_CFV, LZ77_MAX_DISTANCE, LZ77_MAX_MATCH,
    LZ77_MIN_MATCH, LZ77_WINDOW_SIZE, REALLIVE_XOR_MASK, REVERSE_BITS_TABLE, TOC_ENTRY_COUNT,
    TOC_ENTRY_SIZE, TOC_SIZE_BYTES,
};

pub use font::{
    build_cmap_format12_subtable, build_cmap_format4_subtable, build_complete_cmap, build_name_table,
    calc_table_checksum, calibrate_scale, compose_cluster_glyph, compose_single_unicode_glyph,
    draw_subglyph_contours, encode_simple_glyph, find_smart_mapping_path, is_upper_mark_gid,
    patch_font_file, patch_name_table_family, scan_base_fonts, scan_thai_fonts, ComposedGlyph,
    ContourCollector, DiscoveredBaseFont, DiscoveredFont, FontError, FontPatcher, GlyphPoint,
    PatchedFontOutput, ASCENDER_CONSONANTS, CUT_BASE_CONSONANTS, MAX_GLYPH_ASCENT, ON_CURVE_POINT,
    REPEAT_FLAG, SfntFont, TableRecord, THAI_UPPER_MARKS, UNIFORM_ADVANCE_WIDTH,
    X_IS_SAME_OR_POSITIVE_X_SHORT, X_SHORT_VECTOR, Y_IS_SAME_OR_POSITIVE_Y_SHORT, Y_SHORT_VECTOR,
};

pub use pua::{
    decompose_sara_am, decode_gaiji_to_text, encode_text_to_gaiji, gaiji_to_pua, pua_code_to_gaiji,
    pua_to_gaiji, segment_thai_clusters, ThaiCluster, ThaiPuaMapper, PUA_END, PUA_MAX, PUA_START,
};

pub use translation::{
    collapse_thai_spaces, decode_speaker_bytes, encode_speaker_tag, export_translation_file,
    extract_speaker_tag, import_translation_into_utf, normalize_punctuation, parse_translation_file,
    parse_translation_line, placeholders_to_engine, placeholders_to_human, speaker_label_to_tag,
    tag_to_speaker_label, DialogueEntry, LENTICULAR_CLOSE_BYTES, LENTICULAR_OPEN_BYTES,
};


