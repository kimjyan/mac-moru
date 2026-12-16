use moru_reader::{format_hex, Document, Encoding, PAGE_BYTES};
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

struct Sample(PathBuf);

impl Sample {
    fn new(bytes: &[u8]) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "moru-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        let mut file = File::create_new(&path).unwrap();
        file.write_all(bytes).unwrap();
        Self(path)
    }

    fn open(&self) -> Document {
        Document::open(&self.0).unwrap()
    }
}

impl Drop for Sample {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn decoded_pages(bytes: &[u8], expected: Encoding) -> String {
    let sample = Sample::new(bytes);
    let mut document = sample.open();
    let first = document.read_page(0).unwrap();
    assert_eq!(Encoding::detect(&first), Some(expected));
    let mut text = String::new();
    let mut raw = Vec::new();
    for index in 0..document.page_count() {
        let page = document.read_page(index).unwrap();
        raw.extend_from_slice(page.bytes());
        text.push_str(&expected.decode(&page).unwrap());
    }
    assert_eq!(raw, bytes);
    text
}

#[test]
fn utf8_with_bom_and_split_scalars_round_trips() {
    for ch in ['é', '한', '🌿'] {
        for split in 1..ch.len_utf8() {
            let text = format!("{}{ch}끝", "a".repeat(PAGE_BYTES - 3 - split));
            let bytes = format!("\u{feff}{text}");
            assert_eq!(decoded_pages(bytes.as_bytes(), Encoding::Utf8), text);
        }
    }
}

#[test]
fn utf16_surrogate_pairs_round_trip_in_both_byte_orders() {
    let text = format!("{}🚀한글\u{feff}", "가".repeat(PAGE_BYTES / 2 - 2));
    for encoding in [Encoding::Utf16Le, Encoding::Utf16Be] {
        let bytes: Vec<_> = format!("\u{feff}{text}")
            .encode_utf16()
            .flat_map(|unit| match encoding {
                Encoding::Utf16Le => unit.to_le_bytes(),
                _ => unit.to_be_bytes(),
            })
            .collect();
        assert_eq!(decoded_pages(&bytes, encoding), text);
    }
}

#[test]
fn malformed_or_binary_data_remains_available_byte_for_byte() {
    for bytes in [
        &b"a\0b"[..],
        &[0xff, 0x01],
        &[0xff, 0xfe, 0x01],
        &[0xe1, 0x80],
    ] {
        let sample = Sample::new(bytes);
        let page = sample.open().read_page(0).unwrap();
        assert_eq!(Encoding::detect(&page), None);
        assert_eq!(page.bytes(), bytes);
    }
    // A continuation byte after a valid first page must not disappear in text mode.
    let mut bytes = vec![b'A'; PAGE_BYTES];
    bytes.push(0x80);
    let sample = Sample::new(&bytes);
    let mut file = sample.open();
    assert_eq!(
        Encoding::detect(&file.read_page(0).unwrap()),
        Some(Encoding::Utf8)
    );
    let second = file.read_page(1).unwrap();
    assert!(Encoding::Utf8.decode(&second).is_none());
    assert_eq!(second.bytes(), &[0x80]);
}

#[test]
fn hex_keeps_offsets_padding_and_printable_characters() {
    let bytes = b"0123456789ABCDEF\x00 ~\xff";
    let hex = format_hex(bytes, 0x1_0000_0000);
    let rows: Vec<_> = hex.lines().collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].starts_with("100000000  30 31 32 33 34 35 36 37  38 39"));
    assert!(rows[1].starts_with("100000010  00 20 7E FF "));
    assert_eq!(rows[0].find("0123456789ABCDEF"), rows[1].find(". ~."));
}

#[test]
fn hex_column_ranges_follow_the_formatted_output() {
    for (bytes, expected) in [
        (&b""[..], vec![]),
        (&b" "[..], vec![("FFFFFFF0", " ")]),
        (
            &b"0123456789ABCDEF"[..],
            vec![("FFFFFFF0", "0123456789ABCDEF")],
        ),
        (
            &b"0123456789ABCDEF\0"[..],
            vec![("FFFFFFF0", "0123456789ABCDEF"), ("100000000", ".")],
        ),
    ] {
        let mut columns = Vec::new();
        let output = moru_reader::format_hex_with_ranges(bytes, 0xffff_fff0, |address, ascii| {
            columns.push((address, ascii));
        });
        assert_eq!(output, format_hex(bytes, 0xffff_fff0));
        assert!(output.is_ascii());
        let shown: Vec<_> = columns
            .into_iter()
            .map(|(a, b)| (&output[a], &output[b]))
            .collect();
        assert_eq!(shown, expected);
    }
}

#[test]
fn empty_exact_pages_and_invalid_indices() {
    for bytes in [vec![], vec![b'x'; PAGE_BYTES]] {
        let sample = Sample::new(&bytes);
        let mut file = sample.open();
        assert_eq!(file.page_count(), 1);
        assert_eq!(file.byte_len(), bytes.len() as u64);
        assert_eq!(file.read_page(0).unwrap().bytes(), bytes);
        assert!(file.read_page(u64::MAX).is_err());
    }
}

#[test]
fn large_sparse_file_can_be_read_directly_at_the_last_page() {
    let sample = Sample::new(b"");
    let offset = 1_u64 << 32;
    let mut source = File::options().write(true).open(&sample.0).unwrap();
    source.seek(SeekFrom::Start(offset)).unwrap();
    source.write_all(b"last").unwrap();
    let mut file = sample.open();
    let page = file.read_page(file.page_count() - 1).unwrap();
    assert_eq!(page.offset(), offset);
    assert_eq!(page.bytes(), b"last");
}

#[test]
fn invalid_paths_and_a_truncated_open_file_return_errors() {
    let sample = Sample::new(&vec![b'a'; PAGE_BYTES + 1]);
    let mut file = sample.open();
    File::options()
        .write(true)
        .open(&sample.0)
        .unwrap()
        .set_len(0)
        .unwrap();
    assert!(matches!(file.read_page(1), Err(e) if e.kind() == io::ErrorKind::UnexpectedEof));
    assert!(Document::open(&std::env::temp_dir()).is_err());
    assert!(Document::open(&sample.0.with_extension("missing")).is_err());
}

#[test]
fn finds_matches_across_pages_in_both_directions() {
    let mut bytes = vec![b'.'; PAGE_BYTES * 3];
    // One match straddles the first page boundary; another sits on the last page.
    bytes[PAGE_BYTES - 2..PAGE_BYTES + 2].copy_from_slice(b"needle"[..4].as_ref());
    bytes[PAGE_BYTES * 2 + 10..PAGE_BYTES * 2 + 14].copy_from_slice(b"need");
    let sample = Sample::new(&bytes);
    let mut doc = sample.open();
    let first = PAGE_BYTES as u64 - 2;
    let second = PAGE_BYTES as u64 * 2 + 10;
    assert_eq!(doc.find(b"need", 0, true, false).unwrap(), Some(first));
    assert_eq!(
        doc.find(b"need", first + 1, true, false).unwrap(),
        Some(second)
    );
    assert_eq!(doc.find(b"need", second + 1, true, false).unwrap(), None);
    assert_eq!(
        doc.find(b"need", u64::MAX, false, false).unwrap(),
        Some(second)
    );
    assert_eq!(
        doc.find(b"need", second, false, false).unwrap(),
        Some(first)
    );
    assert_eq!(doc.find(b"need", first, false, false).unwrap(), None);
    assert_eq!(doc.find(b"", 0, true, false).unwrap(), None);
}

#[test]
fn encodes_a_query_like_the_file() {
    assert_eq!(Encoding::Utf8.encode("é"), "é".as_bytes());
    assert_eq!(Encoding::Utf16Le.encode("A한"), [0x41, 0x00, 0x5c, 0xd5]);
    assert_eq!(Encoding::Utf16Be.encode("A한"), [0x00, 0x41, 0xd5, 0x5c]);
}

#[test]
fn finds_ignoring_ascii_case_when_asked() {
    let sample = Sample::new(b"xxCATxx");
    let mut doc = sample.open();
    assert_eq!(doc.find(b"cat", 0, true, false).unwrap(), None);
    assert_eq!(doc.find(b"cat", 0, true, true).unwrap(), Some(2));
    assert_eq!(doc.find(b"cAt", 7, false, true).unwrap(), Some(2));
}

#[test]
fn counts_decoded_units_before_a_byte_offset() {
    // BOM, then 'é' (2 bytes), '한' (3 bytes), 'a'.
    let sample = Sample::new("\u{feff}é한a".as_bytes());
    let mut doc = sample.open();
    let page = doc.read_page(0).unwrap();
    assert_eq!(Encoding::Utf8.units_before(&page, 3), Some(0));
    assert_eq!(Encoding::Utf8.units_before(&page, 8), Some(2));

    let sample = Sample::new(&[0xff, 0xfe, b'A', 0, b'B', 0]);
    let mut doc = sample.open();
    let page = doc.read_page(0).unwrap();
    assert_eq!(Encoding::Utf16Le.units_before(&page, 4), Some(1));
}

/// "한글" in CP949.
const HANGUL_CP949: [u8; 4] = [0xc7, 0xd1, 0xb1, 0xdb];

#[test]
fn detects_and_decodes_cp949() {
    let mut bytes = b"A ".to_vec();
    bytes.extend(HANGUL_CP949);
    bytes.extend(b"\n");
    let sample = Sample::new(&bytes);
    let page = sample.open().read_page(0).unwrap();
    assert_eq!(Encoding::detect(&page), Some(Encoding::Cp949));
    assert_eq!(Encoding::Cp949.decode(&page).as_deref(), Some("A 한글\n"));
    assert_eq!(Encoding::Cp949.encode("한글"), HANGUL_CP949);
    assert_eq!(Encoding::Cp949.units_before(&page, 4), Some(3));
}

#[test]
fn keeps_utf8_and_hangul_free_bytes_out_of_cp949() {
    let sample = Sample::new("한글".as_bytes());
    let page = sample.open().read_page(0).unwrap();
    assert_eq!(Encoding::detect(&page), Some(Encoding::Utf8));
    // Valid CP949 pairs, but not Hangul: more likely some other legacy or binary data.
    let sample = Sample::new(&[0xa1, 0xa1, 0xa1, 0xa2]);
    let page = sample.open().read_page(0).unwrap();
    assert_eq!(Encoding::detect(&page), None);
}

#[test]
fn keeps_a_cp949_character_split_by_a_page_on_its_first_page() {
    let mut bytes = b"a".repeat(PAGE_BYTES - 1);
    bytes.extend(HANGUL_CP949);
    let sample = Sample::new(&bytes);
    let mut doc = sample.open();
    let first = doc.read_page(0).unwrap();
    let second = doc.read_page(1).unwrap();
    assert!(Encoding::Cp949.decode(&first).unwrap().ends_with('한'));
    assert_eq!(Encoding::Cp949.decode(&second).as_deref(), Some("글"));
}

#[test]
fn counts_and_finds_lines_across_pages() {
    let mut bytes = b"a\n".repeat(PAGE_BYTES);
    bytes.extend(b"last");
    let sample = Sample::new(&bytes);
    let mut doc = sample.open();
    assert_eq!(doc.count_newlines(0, 0, b"\n", 1).unwrap(), 0);
    assert_eq!(
        doc.count_newlines(0, PAGE_BYTES as u64, b"\n", 1).unwrap(),
        PAGE_BYTES as u64 / 2
    );
    assert_eq!(doc.count_newlines(4, 10, b"\n", 1).unwrap(), 3);
    assert_eq!(doc.line_start(1, b"\n", 1).unwrap(), Some(0));
    assert_eq!(doc.line_start(3, b"\n", 1).unwrap(), Some(4));
    assert_eq!(
        doc.line_start(PAGE_BYTES as u64 + 1, b"\n", 1).unwrap(),
        Some(2 * PAGE_BYTES as u64)
    );
    assert_eq!(
        doc.line_start(PAGE_BYTES as u64 + 2, b"\n", 1).unwrap(),
        None
    );
}

#[test]
fn counts_utf16_newlines_only_on_unit_boundaries() {
    // "\u{0a0a}" holds the bytes 0A 0A; only the real "\n" (0A 00 at an even offset) counts.
    let bytes = [0xff, 0xfe, 0x0a, 0x0a, 0x0a, 0x00, b'x', 0x00];
    let sample = Sample::new(&bytes);
    let mut doc = sample.open();
    assert_eq!(doc.count_newlines(0, 8, &[0x0a, 0x00], 2).unwrap(), 1);
    assert_eq!(doc.line_start(2, &[0x0a, 0x00], 2).unwrap(), Some(6));
}
