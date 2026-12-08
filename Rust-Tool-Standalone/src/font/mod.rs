//! Vector Font Patcher & TrueType Glyph Composer for CLANNAD.
//!
//! Provides OpenType glyph shaping with `rustybuzz`, TrueType contour parsing with `ttf-parser`,
//! ascender consonant tone mark shifting (`ป, ฝ, ฟ, ฬ`), cut-base consonant lower vowel handling (`ญ, ฐ`),
//! double-stacked tone mark vertical height clamping ($y_{\text{max}} \le 1140$), TrueType table
//! rebuilding (`glyf`, `loca`, `cmap`, `head`, `hhea`, `maxp`, `name`), and end-to-end PUA font patching.

pub mod builder;
pub mod composer;
pub mod patcher;

pub use builder::{
    build_cmap_format12_subtable, build_cmap_format4_subtable, build_complete_cmap, build_name_table,
    calc_table_checksum, patch_name_table_family, SfntFont, TableRecord, CP932_PUNCTUATION,
};

pub use composer::{
    calibrate_scale, compose_cluster_glyph, compose_single_unicode_glyph, draw_subglyph_contours,
    encode_simple_glyph, is_upper_mark_gid, ComposedGlyph, ContourCollector, GlyphPoint,
    ASCENDER_CONSONANTS, CUT_BASE_CONSONANTS, MAX_GLYPH_ASCENT, ON_CURVE_POINT, REPEAT_FLAG,
    THAI_UPPER_MARKS, UNIFORM_ADVANCE_WIDTH, X_IS_SAME_OR_POSITIVE_X_SHORT, X_SHORT_VECTOR,
    Y_IS_SAME_OR_POSITIVE_Y_SHORT, Y_SHORT_VECTOR,
};

pub use patcher::{
    find_smart_mapping_path, patch_font_file, scan_base_fonts, scan_thai_fonts,
    select_base_font_interactive, select_thai_font_interactive, update_font_interactive,
    DiscoveredBaseFont, DiscoveredFont, FontError, FontPatcher, PatchedFontOutput,
};
