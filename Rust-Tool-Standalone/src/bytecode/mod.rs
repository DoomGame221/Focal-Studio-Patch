//! Pure Rust RealLive `10002` Bytecode Scanner, Jump Relocator, Textout/VWF Encoder & Seen Patcher.

pub mod patcher;
pub mod stream;
pub mod textout;
pub mod wordwrap;

pub use patcher::{
    patch_seen_archive_bytecode, patch_single_scene_bytecode, verify_seen_archive,
    ArchiveVerifyReport, PatchSeenReport,
};
pub use stream::{
    relocate_scene, scan_scene, verify_scene_bytecode, BytecodeError, JumpPatchSite, Opcode,
    ResourceSlot, ResourceSlotKind, ScannedScene, SceneVerifyReport,
};
pub use textout::{encode_expr, encode_utf_slot, parse_utf_resources};
pub use wordwrap::{split_tags, ThaiWordDict, WordWrapContext};
