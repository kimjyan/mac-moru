use super::markdown;
use super::strings::strings;
use moru_reader::{Document, Encoding, Page, PAGE_BYTES};
use objc2::rc::Retained;
use objc2_foundation::{ns_string, NSURL};
use objc2_uniform_type_identifiers::{
    UTType, UTTypeAudiovisualContent, UTTypeCompositeContent, UTTypeImage, UTTypeRTF,
};
use std::io;
use std::path::Path;
use std::time::SystemTime;

#[derive(Copy, Clone, Eq, PartialEq)]
#[repr(isize)]
pub(super) enum Mode {
    Preview,
    Text,
    Hex,
}

pub(super) struct OpenFile {
    pub url: Retained<NSURL>,
    document: Document,
    pub page: Page,
    pub encoding: Option<Encoding>,
    /// Whole-file source, present only for markdown files that can be rendered.
    pub markdown: Option<String>,
    /// Size and modification time when read, to notice later changes on disk.
    stamp: Option<(u64, SystemTime)>,
    /// Byte offset of the last match `find` moved to.
    last_match: Option<u64>,
}

impl OpenFile {
    pub fn open(url: Retained<NSURL>) -> io::Result<Self> {
        let path = url.to_file_path().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, strings().local_path_required)
        })?;
        let stamp = stamp(&path);
        let mut document = Document::open(&path)?;
        let page = document.read_page(0)?;
        let encoding = Encoding::detect(&page);
        let markdown = is_markdown(&url)
            .then(|| markdown::read_source(&path))
            .flatten();
        Ok(Self {
            url,
            document,
            page,
            encoding,
            markdown,
            stamp,
            last_match: None,
        })
    }

    /// True when the file on disk differs from what was read; a vanished file counts as unchanged.
    pub fn changed_on_disk(&self) -> bool {
        let now = self.url.to_file_path().as_deref().and_then(stamp);
        now.is_some() && now != self.stamp
    }

    pub fn initial_mode(&self, markdown_preview: bool) -> Mode {
        if markdown_preview && self.markdown.is_some() {
            return Mode::Preview;
        }
        if self.byte_len() > 0 && self.file_type().as_deref().is_some_and(prefers_preview) {
            Mode::Preview
        } else if self.encoding.is_some() {
            Mode::Text
        } else {
            Mode::Hex
        }
    }

    /// Finder's name for the file's kind, such as "PDF document", in the system language.
    pub fn kind_name(&self) -> Option<String> {
        Some(self.file_type()?.localizedDescription()?.to_string())
    }

    fn file_type(&self) -> Option<Retained<UTType>> {
        UTType::typeWithFilenameExtension(&*self.url.pathExtension()?)
    }

    /// Moves to the page holding the next (or previous) match of `query` in the whole file and
    /// returns which match on that page it is, counting from 0. Case-sensitive.
    pub fn find(&mut self, query: &str, forward: bool) -> io::Result<Option<usize>> {
        let needle = self.encoding.unwrap_or(Encoding::Utf8).encode(query);
        let page_end = self.page.offset() + self.page.bytes().len() as u64;
        let from = match (self.last_match, forward) {
            (Some(at), true) => at + 1,
            (Some(at), false) => at,
            (None, true) => self.page.offset(),
            (None, false) => page_end,
        };
        let Some(at) = self.document.find(&needle, from, forward)? else {
            return Ok(None);
        };
        self.go_to(at / PAGE_BYTES as u64 + 1)?;
        self.last_match = Some(at);
        let before = &self.page.bytes()[..(at - self.page.offset()) as usize];
        Ok(Some(
            before
                .windows(needle.len())
                .filter(|w| *w == needle)
                .count(),
        ))
    }

    pub fn byte_len(&self) -> u64 {
        self.document.byte_len()
    }

    pub fn page_count(&self) -> u64 {
        self.document.page_count()
    }

    pub fn page_number(&self) -> u64 {
        self.page.offset() / PAGE_BYTES as u64 + 1
    }

    pub fn go_to(&mut self, number: u64) -> io::Result<()> {
        let index = number.checked_sub(1).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, strings().page_starts_at_one)
        })?;
        self.page = self.document.read_page(index)?;
        Ok(())
    }
}

fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

/// SFTP downloads are temporary copies deleted at quit, so they are not worth reopening.
pub(super) fn belongs_in_recents(path: &Path) -> bool {
    !path.starts_with(super::sftp::cache_folder())
}

/// Index of the first dropped item that is not a folder; Moru opens one file per window.
pub(super) fn first_openable(is_folder: &[bool]) -> Option<usize> {
    is_folder.iter().position(|folder| !folder)
}

fn is_markdown(url: &NSURL) -> bool {
    let Some(ext) = url.pathExtension() else {
        return false;
    };
    if matches!(ext.to_string().to_lowercase().as_str(), "md" | "markdown") {
        return true;
    }
    let markdown = UTType::typeWithIdentifier(ns_string!("net.daringfireball.markdown"));
    let file_type = UTType::typeWithFilenameExtension(&ext);
    matches!((file_type, markdown), (Some(t), Some(m)) if t.conformsToType(&m))
}

fn prefers_preview(file_type: &UTType) -> bool {
    // These framework constants are available from the app's minimum target, macOS 11.
    let preview_types = unsafe {
        [
            UTTypeImage,
            UTTypeAudiovisualContent,
            UTTypeCompositeContent,
            UTTypeRTF,
        ]
    };
    preview_types
        .iter()
        .any(|parent| file_type.conformsToType(parent))
}

#[cfg(test)]
mod tests {
    use super::{belongs_in_recents, first_openable, is_markdown, OpenFile};
    use objc2_foundation::{NSString, NSURL};
    use std::io::Write;

    fn url(path: &str) -> objc2::rc::Retained<NSURL> {
        NSURL::fileURLWithPath(&NSString::from_str(path))
    }

    #[test]
    fn recognizes_markdown_extensions() {
        assert!(is_markdown(&url("/tmp/README.md")));
        assert!(is_markdown(&url("/tmp/notes.MARKDOWN")));
        assert!(!is_markdown(&url("/tmp/notes.txt")));
        assert!(!is_markdown(&url("/tmp/md")));
    }

    #[test]
    fn first_openable_skips_folders() {
        assert_eq!(first_openable(&[true, false, false]), Some(1));
        assert_eq!(first_openable(&[true]), None);
        assert_eq!(first_openable(&[]), None);
    }

    #[test]
    fn notices_a_file_that_grew() {
        let path = std::env::temp_dir().join(format!("moru-reload-{}.txt", std::process::id()));
        std::fs::write(&path, "one\n").unwrap();
        let file = OpenFile::open(NSURL::from_file_path(&path).unwrap()).unwrap();
        assert!(!file.changed_on_disk());
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"two\n")
            .unwrap();
        assert!(file.changed_on_disk());
        std::fs::remove_file(&path).unwrap();
        assert!(
            !file.changed_on_disk(),
            "a vanished file keeps what is on screen"
        );
    }

    #[test]
    fn find_steps_through_matches_and_pages() {
        let path = std::env::temp_dir().join(format!("moru-find-{}.txt", std::process::id()));
        let mut text = "x".repeat(moru_reader::PAGE_BYTES * 2);
        text.replace_range(10..13, "cat");
        text.replace_range(20..23, "cat");
        let far = moru_reader::PAGE_BYTES + 5;
        text.replace_range(far..far + 3, "cat");
        std::fs::write(&path, &text).unwrap();
        let mut file = OpenFile::open(NSURL::from_file_path(&path).unwrap()).unwrap();
        assert_eq!(file.find("cat", true).unwrap(), Some(0));
        assert_eq!(
            file.find("cat", true).unwrap(),
            Some(1),
            "second match on page 1"
        );
        assert_eq!(
            file.find("cat", true).unwrap(),
            Some(0),
            "first match on page 2"
        );
        assert_eq!(file.page_number(), 2);
        assert_eq!(file.find("cat", true).unwrap(), None);
        assert_eq!(file.find("cat", false).unwrap(), Some(1));
        assert_eq!(file.page_number(), 1);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn downloaded_remote_files_stay_out_of_recents() {
        let cached = super::super::sftp::cache_folder().join("1/notes.txt");
        assert!(!belongs_in_recents(&cached));
        assert!(belongs_in_recents(std::path::Path::new(
            "/Users/me/notes.txt"
        )));
    }
}
