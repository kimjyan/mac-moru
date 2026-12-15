use std::fmt::Write;

/// Format 16 bytes per row, with an absolute offset and a printable ASCII column.
pub fn format_hex(bytes: &[u8], offset: u64) -> String {
    let mut out = String::new();
    for (row, chunk) in bytes.chunks(16).enumerate() {
        if row > 0 {
            out.push('\n');
        }
        write!(out, "{:08X}  ", offset + row as u64 * 16).unwrap();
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
        for &byte in chunk {
            out.push(if (0x20..=0x7e).contains(&byte) {
                char::from(byte)
            } else {
                '.'
            });
        }
    }
    out
}

/// Digits in the offset column of the page at `page_offset`; every row of a page has as many.
fn offset_width(page_offset: u64) -> usize {
    format!("{page_offset:08X}").len()
}

/// Characters in a full row, newline included: offset, two spaces, 16 bytes of "XX " with an
/// extra space after the eighth, a space, and 16 ASCII characters.
fn row_len(page_offset: u64) -> usize {
    offset_width(page_offset) + 2 + 49 + 1 + 16 + 1
}

/// Where the hex digits of byte `index` of a page start in `format_hex`'s text for that page.
pub fn hex_char(page_offset: u64, index: usize) -> usize {
    let col = index % 16;
    (index / 16) * row_len(page_offset)
        + offset_width(page_offset)
        + 2
        + col * 3
        + usize::from(col >= 8)
}

/// The byte of the page shown at character `at` of `format_hex`'s text: its hex digits, its
/// ASCII character, or the first byte of the row for the offset column.
pub fn hex_byte(page_offset: u64, at: usize) -> usize {
    let width = offset_width(page_offset);
    let row = at / row_len(page_offset);
    let x = (at % row_len(page_offset)).saturating_sub(width + 2);
    let col = if x >= 50 {
        x - 50
    } else if x >= 25 {
        (x - 1) / 3
    } else {
        x / 3
    };
    row * 16 + col.min(15)
}

/// Bytes written as hex digits, such as `FF D8 FF` or `0x89504E47`; `None` for anything else.
pub fn parse_hex_bytes(query: &str) -> Option<Vec<u8>> {
    let digits: String = query.split_whitespace().collect();
    let digits = digits.strip_prefix("0x").unwrap_or(&digits);
    if digits.is_empty() || !digits.len().is_multiple_of(2) {
        return None;
    }
    (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(digits.get(i..i + 2)?, 16).ok())
        .collect()
}

/// A file offset written in hex, as the offset column shows it, with or without `0x`.
pub fn parse_offset(input: &str) -> Option<u64> {
    let input = input.trim();
    u64::from_str_radix(input.strip_prefix("0x").unwrap_or(input), 16).ok()
}

/// The first bytes of `bytes` read as integers, floats and a UTF-8 character, as far as there
/// are enough bytes for each.
pub fn interpret_bytes(bytes: &[u8]) -> Vec<(&'static str, String)> {
    fn take<const N: usize>(bytes: &[u8]) -> Option<[u8; N]> {
        bytes.get(..N)?.try_into().ok()
    }
    let mut out = Vec::new();
    if let Some(b) = take::<1>(bytes) {
        out.push(("u8", b[0].to_string()));
        out.push(("i8", (b[0] as i8).to_string()));
    }
    if let Some(b) = take::<2>(bytes) {
        out.push(("u16 LE", u16::from_le_bytes(b).to_string()));
        out.push(("u16 BE", u16::from_be_bytes(b).to_string()));
        out.push(("i16 LE", i16::from_le_bytes(b).to_string()));
    }
    if let Some(b) = take::<4>(bytes) {
        out.push(("u32 LE", u32::from_le_bytes(b).to_string()));
        out.push(("u32 BE", u32::from_be_bytes(b).to_string()));
        out.push(("i32 LE", i32::from_le_bytes(b).to_string()));
        out.push(("f32 LE", f32::from_le_bytes(b).to_string()));
    }
    if let Some(b) = take::<8>(bytes) {
        out.push(("u64 LE", u64::from_le_bytes(b).to_string()));
        out.push(("i64 LE", i64::from_le_bytes(b).to_string()));
        out.push(("f64 LE", f64::from_le_bytes(b).to_string()));
    }
    let utf8 = (1..=bytes.len().min(4))
        .find_map(|n| std::str::from_utf8(&bytes[..n]).ok())
        .and_then(|s| s.chars().next());
    if let Some(c) = utf8 {
        out.push(("UTF-8", c.to_string()));
    }
    out
}
