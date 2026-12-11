use crate::cp949;
use crate::Page;
use std::str;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    /// Korean Windows code page 949, a superset of EUC-KR.
    Cp949,
}

impl Encoding {
    /// Detect from the first page, independently of the file name.
    pub fn detect(first: &Page) -> Option<Self> {
        if first.offset != 0 {
            return None;
        }
        let candidate = match first.bytes() {
            [0xff, 0xfe, ..] => Self::Utf16Le,
            [0xfe, 0xff, ..] => Self::Utf16Be,
            _ => Self::Utf8,
        };
        if candidate.decode(first).is_some() {
            return Some(candidate);
        }
        // Not UTF-8: old Korean text in CP949 still reads, as long as it holds Hangul.
        let hangul = |c: char| ('\u{ac00}'..='\u{d7a3}').contains(&c);
        (candidate == Self::Utf8
            && Self::Cp949
                .decode(first)
                .is_some_and(|t| t.chars().any(hangul)))
        .then_some(Self::Cp949)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Cp949 => "CP949 (EUC-KR)",
        }
    }

    /// The bytes `text` has in a file of this encoding, for searching the raw file.
    pub fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Self::Utf8 => text.as_bytes().to_vec(),
            Self::Utf16Le => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            Self::Utf16Be => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            Self::Cp949 => cp949::encode(text),
        }
    }

    /// Each scalar belongs to the page containing its first byte.
    pub fn decode(self, page: &Page) -> Option<String> {
        let data = &page.data;
        let start = self.boundary(data, page.body.start);
        let end = self.boundary(data, page.body.end);
        let bytes = &data[start..end];
        let bytes = if page.offset == 0 {
            &bytes[self.bom_len(bytes)..]
        } else {
            bytes
        };
        let text = match self {
            Self::Utf8 => str::from_utf8(bytes).ok()?.to_owned(),
            Self::Utf16Le | Self::Utf16Be => {
                let (pairs, remainder) = bytes.as_chunks::<2>();
                if !remainder.is_empty() {
                    return None;
                }
                let units = pairs.iter().map(|&pair| self.unit(pair));
                char::decode_utf16(units)
                    .collect::<Result<String, _>>()
                    .ok()?
            }
            Self::Cp949 => String::from_utf16(&cp949::decode_units(bytes)?).ok()?,
        };
        text.chars()
            .all(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n' | '\u{000c}'))
            .then_some(text)
    }

    /// UTF-16 units of `decode(page)` that come before the file offset `at`, so a match found in
    /// the raw file can be selected in the decoded text.
    pub fn units_before(self, page: &Page, at: u64) -> Option<usize> {
        let data = &page.data;
        let mut start = self.boundary(data, page.body.start);
        if page.offset == 0 {
            start += self.bom_len(&data[start..]);
        }
        let first = page.offset - page.body.start as u64;
        let pos = (at.checked_sub(first)? as usize).clamp(start, data.len());
        match self {
            Self::Utf8 => Some(
                str::from_utf8(&data[start..pos])
                    .ok()?
                    .encode_utf16()
                    .count(),
            ),
            Self::Utf16Le | Self::Utf16Be => Some((pos - start) / 2),
            Self::Cp949 => Some(cp949::decode_units(&data[start..pos])?.len()),
        }
    }

    fn bom_len(self, bytes: &[u8]) -> usize {
        let bom: &[u8] = match self {
            Self::Utf8 => &[0xef, 0xbb, 0xbf],
            Self::Utf16Le => &[0xff, 0xfe],
            Self::Utf16Be => &[0xfe, 0xff],
            Self::Cp949 => &[],
        };
        if !bom.is_empty() && bytes.starts_with(bom) {
            bom.len()
        } else {
            0
        }
    }

    fn boundary(self, data: &[u8], cut: usize) -> usize {
        match self {
            Self::Utf8 => {
                // Advance only across a *valid* split scalar. Malformed bytes stay visible to the decoder.
                for i in cut.saturating_sub(3)..cut {
                    let width = match data[i] {
                        0xc2..=0xdf => 2,
                        0xe0..=0xef => 3,
                        0xf0..=0xf4 => 4,
                        _ => continue,
                    };
                    let end = i + width;
                    if end > cut && data.get(i..end).is_some_and(|s| str::from_utf8(s).is_ok()) {
                        return end;
                    }
                }
            }
            Self::Utf16Le | Self::Utf16Be if cut >= 2 && cut + 2 <= data.len() => {
                let prev = self.unit([data[cut - 2], data[cut - 1]]);
                let next = self.unit([data[cut], data[cut + 1]]);
                if (0xd800..=0xdbff).contains(&prev) && (0xdc00..=0xdfff).contains(&next) {
                    return cut + 2;
                }
            }
            Self::Cp949 if cut < data.len() && cp949::splits_pair(data, cut) => return cut + 1,
            _ => {}
        }
        cut
    }

    fn unit(self, pair: [u8; 2]) -> u16 {
        match self {
            Self::Utf16Be => u16::from_be_bytes(pair),
            _ => u16::from_le_bytes(pair),
        }
    }
}
