use moru_reader::{format_hex, hex_byte, hex_char, interpret_bytes, parse_hex_bytes, parse_offset};

#[test]
fn maps_bytes_to_their_hex_digits_and_back() {
    let bytes: Vec<u8> = (0..40).collect();
    let text = format_hex(&bytes, 0);
    for index in [0usize, 7, 8, 15, 16, 31, 39] {
        let at = hex_char(0, index);
        assert_eq!(
            &text[at..at + 2],
            format!("{:02X}", bytes[index]),
            "byte {index}"
        );
        assert_eq!(hex_byte(0, at), index);
        assert_eq!(hex_byte(0, at + 1), index);
    }
    // The ASCII column and the offset column map onto their row.
    let row = text.lines().nth(1).unwrap().len() + 1;
    assert_eq!(hex_byte(0, row), 16);
    assert_eq!(hex_byte(0, row + row - 2), 31);
}

#[test]
fn allows_for_wider_offsets_past_4_gib() {
    let offset = 0x1_0000_0000;
    let text = format_hex(&[0xab; 20], offset);
    let at = hex_char(offset, 17);
    assert_eq!(&text[at..at + 2], "AB");
    assert_eq!(hex_byte(offset, at), 17);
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
    assert_eq!(parse_hex_bytes(""), None);
}

#[test]
fn reads_offsets_in_hex() {
    assert_eq!(parse_offset("1A"), Some(0x1a));
    assert_eq!(parse_offset(" 0x00001000 "), Some(0x1000));
    assert_eq!(parse_offset("zz"), None);
}

#[test]
fn interprets_bytes_as_numbers_and_text() {
    let values = interpret_bytes(&[0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf0, 0x3f]);
    let get = |label: &str| values.iter().find(|(l, _)| *l == label).unwrap().1.clone();
    assert_eq!(get("u8"), "1");
    assert_eq!(get("u16 LE"), "1");
    assert_eq!(get("u16 BE"), "256");
    assert_eq!(get("u32 LE"), "1");
    assert_eq!(get("f64 LE"), "1.0000000000000002");
    let short = interpret_bytes(&[0xea, 0xb0, 0x80]);
    assert!(short.iter().all(|(l, _)| !l.starts_with("u32")));
    assert_eq!(short.iter().find(|(l, _)| *l == "UTF-8").unwrap().1, "가");
}
