//! Pure Rust RealLive `.g00 <-> .png` Image Codec & Parallel Batch Converter.
//!
//! Supports all three RealLive G00 image formats (0 = 24-bit BGR, 1 = 8-bit paletted + RGBA,
//! 2 = composite BGRA regions/parts) plus `<vas_g00>` XML metadata and `rayon` parallel batch conversion.

pub mod batch;
pub mod codec;
pub mod lzss;
pub mod metadata;

pub use batch::{
    convert_g00_to_png_batch, convert_g00_to_png_single, convert_png_to_g00_batch,
    convert_png_to_g00_single, BatchReport, G00FormatChoice,
};
pub use codec::{
    decode_g00, encode_g00, read_g00_file, read_png_file, write_g00_file, write_png_file,
    G00Error, G00Image, G00Part, G00Region,
};
pub use lzss::{
    compress_g00_0, compress_g00_1, compress_g00_1_raw, decompress_g00_0, decompress_g00_1,
};
pub use metadata::{
    read_metadata_file, read_metadata_xml, write_metadata_file, write_metadata_xml,
};
