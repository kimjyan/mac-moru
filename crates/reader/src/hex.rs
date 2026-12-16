use std::fmt::Write;
use std::ops::Range;

/// Format 16 bytes per row, with an absolute offset and a printable ASCII column.
pub fn format_hex(bytes: &[u8], offset: u64) -> String {
    format_hex_with_ranges(bytes, offset, |_, _| {})
}

/// Report the address and ASCII byte ranges in the returned string for each row.
pub fn format_hex_with_ranges(
    bytes: &[u8],
    offset: u64,
    mut on_row: impl FnMut(Range<usize>, Range<usize>),
) -> String {
    let mut out = String::new();
    for (row, chunk) in bytes.chunks(16).enumerate() {
        if row > 0 {
            out.push('\n');
        }
        let start = out.len();
        write!(out, "{:08X}", offset + row as u64 * 16).unwrap();
        let address = start..out.len();
        out.push_str("  ");
        for col in 0..16 {
            if col == 8 {
                out.push(' ');
            }
            match chunk.get(col) {
                Some(byte) => write!(out, "{byte:02X} ").unwrap(),
                None => out.push_str("   "),
            }
        }
        out.push(' ');
        let ascii = out.len();
        for &byte in chunk {
            out.push(if (0x20..=0x7e).contains(&byte) {
                char::from(byte)
            } else {
                '.'
            });
        }
        on_row(address, ascii..out.len());
    }
    out
}
