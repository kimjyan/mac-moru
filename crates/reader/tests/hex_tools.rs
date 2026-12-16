use moru_reader::{
    format_hex, hex_byte_at, hex_selection, interpret_bytes, parse_hex_bytes, parse_offset,
};

/// The text `hex_selection` covers in the hex view of `bytes` shown at `page_offset`.
fn selected(bytes: &[u8], page_offset: u64, at: u64, len: usize) -> Option<String> {
    let text = format_hex(bytes, page_offset);
    let (start, chars) = hex_selection(page_offset, bytes.len(), at, len)?;
    Some(text[start..start + chars].to_owned())
}

#[test]
fn selects_the_hex_digits_of_bytes() {
    let bytes: Vec<u8> = (0..40).collect();
    assert_eq!(selected(&bytes, 0, 0, 1).as_deref(), Some("00"));
    assert_eq!(selected(&bytes, 0, 7, 2).as_deref(), Some("07  08"));
    assert_eq!(selected(&bytes, 0, 17, 1).as_deref(), Some("11"));
    assert_eq!(selected(&bytes, 0, 39, 1).as_deref(), Some("27"));
}

#[test]
fn selects_within_a_later_page_and_stops_at_its_end() {
    let bytes = [0xab; 20];
    assert_eq!(selected(&bytes, 0x4000, 0x4011, 1).as_deref(), Some("AB"));
    assert_eq!(
        selected(&bytes, 0x4000, 0x4012, 9).as_deref(),
        Some("AB AB")
    );
    assert_eq!(hex_selection(0x4000, 20, 0x3fff, 1), None);
    assert_eq!(hex_selection(0x4000, 20, 0x4014, 1), None);
}

#[test]
fn allows_for_the_wider_offset_column_past_4_gib() {
    let offset = 0x1_0000_0000;
    let mut bytes = [0u8; 20];
    bytes[17] = 0xcd;
    assert_eq!(
        selected(&bytes, offset, offset + 17, 1).as_deref(),
        Some("CD")
    );
}

#[test]
fn finds_the_byte_under_any_character_of_its_row() {
    let bytes: Vec<u8> = (0..40).collect();
    let text = format_hex(&bytes, 0x4000);
    let row = text.find('\n').unwrap() + 1;
    let digit = text.find("11").unwrap();
    assert_eq!(hex_byte_at(0x4000, 40, digit), Some(0x4011));
    assert_eq!(hex_byte_at(0x4000, 40, digit + 1), Some(0x4011));
    // The offset column stands for the row's first byte, the ASCII column for its own byte.
    assert_eq!(hex_byte_at(0x4000, 40, row), Some(0x4010));
    assert_eq!(hex_byte_at(0x4000, 40, 2 * row - 2), Some(0x401f));
    // Past the last byte the selection falls back to it.
    assert_eq!(hex_byte_at(0x4000, 40, text.len()), Some(0x4027));
    assert_eq!(hex_byte_at(0x4000, 0, 0), None);
}

#[test]
fn reads_hex_byte_patterns() {
    assert_eq!(parse_hex_bytes("FF D8 ff"), Some(vec![0xff, 0xd8, 0xff]));
    assert_eq!(
        parse_hex_bytes("0x89504e47"),
        Some(vec![0x89, 0x50, 0x4e, 0x47])
    );
    assert_eq!(parse_hex_bytes("abc"), None);
    assert_eq!(parse_hex_bytes("hello"), None);
    assert_eq!(parse_hex_bytes("  "), None);
}

#[test]
fn reads_offsets_written_in_hex() {
    assert_eq!(parse_offset("1A"), Some(0x1a));
    assert_eq!(parse_offset(" 0x00001000 "), Some(0x1000));
    assert_eq!(parse_offset("zz"), None);
    assert_eq!(parse_offset(""), None);
}

#[test]
fn interprets_bytes_as_numbers_and_text() {
    let values = interpret_bytes(&[0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf0, 0x3f]);
    let get = |label: &str| {
        values
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(get("u8").as_deref(), Some("1"));
    assert_eq!(get("u16 LE").as_deref(), Some("1"));
    assert_eq!(get("u16 BE").as_deref(), Some("256"));
    assert_eq!(get("u32 LE").as_deref(), Some("1"));
    assert_eq!(get("f64 LE").as_deref(), Some("1.0000000000000002"));
    assert_eq!(
        interpret_bytes(&[0xff])
            .iter()
            .find(|(l, _)| *l == "i8")
            .map(|(_, v)| v.as_str()),
        Some("-1")
    );
    let short = interpret_bytes(&[0xea, 0xb0, 0x80]);
    assert!(short.iter().all(|(l, _)| !l.starts_with("u32")));
    assert_eq!(
        short
            .iter()
            .find(|(l, _)| *l == "UTF-8")
            .map(|(_, v)| v.as_str()),
        Some("가")
    );
}
