//! Read-only, bounded file access and renderers shared by viewer front ends.
mod cp949;
mod document;
mod hex;
mod text;

pub use document::{Document, Page, PAGE_BYTES};
pub use hex::{
    format_hex, hex_byte_at, hex_selection, interpret_bytes, parse_hex_bytes, parse_offset,
};
pub use text::Encoding;
