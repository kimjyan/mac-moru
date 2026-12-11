use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;

pub const PAGE_BYTES: usize = 16 * 1024;
// Bytes read on either side of a page. Four cover a UTF-8 scalar and a UTF-16 surrogate pair;
// CP949 needs the run of high bytes before a cut to tell a lead byte from a trail byte.
// shortcut: a run of Hangul longer than this without a space or ASCII byte is assumed to start
// on a character boundary; widen it if real files break.
const CONTEXT: u64 = 64;

pub struct Document {
    file: File,
    byte_len: u64,
}

impl Document {
    pub fn open(path: &Path) -> io::Result<Self> {
        // Check before opening so a pipe without a writer cannot block the viewer.
        let require_file = |metadata: fs::Metadata| {
            if metadata.is_file() {
                Ok(metadata.len())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "일반 파일을 선택하세요.",
                ))
            }
        };
        require_file(fs::metadata(path)?)?;
        let file = File::open(path)?;
        let byte_len = require_file(file.metadata()?)?;
        Ok(Self { file, byte_len })
    }

    pub fn byte_len(&self) -> u64 {
        self.byte_len
    }

    /// Empty files have one empty page.
    pub fn page_count(&self) -> u64 {
        self.byte_len.div_ceil(PAGE_BYTES as u64).max(1)
    }

    /// Offset of the first match starting at or after `from` (`forward`), or of the last match
    /// starting before `from` (backward). `ignore_case` folds ASCII letters only.
    pub fn find(
        &mut self,
        needle: &[u8],
        from: u64,
        forward: bool,
        ignore_case: bool,
    ) -> io::Result<Option<u64>> {
        let matches = |w: &[u8]| {
            if ignore_case {
                w.eq_ignore_ascii_case(needle)
            } else {
                w == needle
            }
        };
        const CHUNK: u64 = 1 << 20;
        let n = needle.len() as u64;
        if n == 0 {
            return Ok(None);
        }
        let mut read = |start: u64, end: u64| -> io::Result<Vec<u8>> {
            let mut data = vec![0; end.saturating_sub(start) as usize];
            self.file.seek(SeekFrom::Start(start))?;
            self.file.read_exact(&mut data)?;
            Ok(data)
        };
        let len = self.byte_len;
        if forward {
            let mut start = from;
            while start < len {
                let data = read(start, (start + CHUNK + n - 1).min(len))?;
                if let Some(i) = data.windows(needle.len()).position(matches) {
                    return Ok(Some(start + i as u64));
                }
                start += CHUNK;
            }
        } else {
            // Matches must start before `end`.
            let mut end = from.min(len);
            while end > 0 {
                let start = end.saturating_sub(CHUNK);
                let data = read(start, (end + n - 1).min(len))?;
                let last = data
                    .windows(needle.len())
                    .enumerate()
                    .rfind(|&(i, w)| start + (i as u64) < end && matches(w));
                if let Some((i, _)) = last {
                    return Ok(Some(start + i as u64));
                }
                end = start;
            }
        }
        Ok(None)
    }

    /// How many times `newline` starts in `from..end`, at offsets that are multiples of `align`.
    pub fn count_newlines(
        &mut self,
        from: u64,
        end: u64,
        newline: &[u8],
        align: u64,
    ) -> io::Result<u64> {
        let mut count = 0;
        self.each_match(from, newline, align, |at| {
            if at >= end {
                return false;
            }
            count += 1;
            true
        })?;
        Ok(count)
    }

    /// Byte offset where 1-based line `line` starts, or `None` past the last line.
    pub fn line_start(&mut self, line: u64, newline: &[u8], align: u64) -> io::Result<Option<u64>> {
        if line <= 1 {
            return Ok((line == 1).then_some(0));
        }
        let (mut seen, mut found) = (0, None);
        self.each_match(0, newline, align, |at| {
            seen += 1;
            if seen == line - 1 {
                found = Some(at + newline.len() as u64);
            }
            found.is_none()
        })?;
        Ok(found)
    }

    /// Calls `f` with each match of `needle` from `from`, in order, until it returns false.
    fn each_match(
        &mut self,
        from: u64,
        needle: &[u8],
        align: u64,
        mut f: impl FnMut(u64) -> bool,
    ) -> io::Result<()> {
        const CHUNK: u64 = 1 << 20;
        let n = needle.len() as u64;
        if n == 0 {
            return Ok(());
        }
        let mut start = from;
        while start < self.byte_len {
            let end = (start + CHUNK + n - 1).min(self.byte_len);
            let mut data = vec![0; (end - start) as usize];
            self.file.seek(SeekFrom::Start(start))?;
            self.file.read_exact(&mut data)?;
            // Matches starting in the overlap belong to the next chunk.
            for (i, window) in data.windows(needle.len()).enumerate() {
                let at = start + i as u64;
                if at >= start + CHUNK {
                    break;
                }
                if window == needle && at.is_multiple_of(align) && !f(at) {
                    return Ok(());
                }
            }
            start += CHUNK;
        }
        Ok(())
    }

    pub fn read_page(&mut self, index: u64) -> io::Result<Page> {
        if index >= self.page_count() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "페이지 범위를 벗어났습니다.",
            ));
        }
        let offset = index * PAGE_BYTES as u64;
        let end = offset.saturating_add(PAGE_BYTES as u64).min(self.byte_len);
        let start_read = offset.saturating_sub(CONTEXT);
        let end_read = end.saturating_add(CONTEXT).min(self.byte_len);
        let mut data = vec![0; (end_read - start_read) as usize];
        self.file.seek(SeekFrom::Start(start_read))?;
        self.file.read_exact(&mut data)?;
        Ok(Page {
            offset,
            data,
            body: (offset - start_read) as usize..(end - start_read) as usize,
        })
    }
}

/// The raw page is exact. Text renderers may use the adjacent bytes to finish a scalar.
pub struct Page {
    pub(crate) offset: u64,
    pub(crate) data: Vec<u8>,
    pub(crate) body: Range<usize>,
}

impl Page {
    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data[self.body.clone()]
    }
}
