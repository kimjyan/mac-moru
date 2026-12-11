//! CP949 (Korean Windows, a superset of EUC-KR) through CoreFoundation, so no table is bundled.

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::c_void;
    use std::ptr;

    type CFStringRef = *const c_void;
    type CFDataRef = *const c_void;

    #[repr(C)]
    struct CFRange {
        location: isize,
        length: isize,
    }

    // kCFStringEncodingDOSKorean is code page 949; UTF-8 is 0x08000100.
    const DOS_KOREAN: u32 = 0x0422;
    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            len: isize,
            encoding: u32,
            external: u8,
        ) -> CFStringRef;
        fn CFStringGetLength(string: CFStringRef) -> isize;
        fn CFStringGetCharacters(string: CFStringRef, range: CFRange, buffer: *mut u16);
        fn CFStringCreateExternalRepresentation(
            alloc: *const c_void,
            string: CFStringRef,
            encoding: u32,
            loss_byte: u8,
        ) -> CFDataRef;
        fn CFDataGetLength(data: CFDataRef) -> isize;
        fn CFDataGetBytePtr(data: CFDataRef) -> *const u8;
        fn CFRelease(object: *const c_void);
    }

    /// UTF-16 units of `bytes` read as CP949, or `None` when they are not valid CP949.
    pub fn decode_units(bytes: &[u8]) -> Option<Vec<u16>> {
        // CFStringCreateWithBytes copies the bytes and returns NULL for invalid input.
        unsafe {
            let string = CFStringCreateWithBytes(
                ptr::null(),
                bytes.as_ptr(),
                bytes.len() as isize,
                DOS_KOREAN,
                0,
            );
            if string.is_null() {
                return None;
            }
            let len = CFStringGetLength(string);
            let mut units = vec![0u16; len as usize];
            CFStringGetCharacters(
                string,
                CFRange {
                    location: 0,
                    length: len,
                },
                units.as_mut_ptr(),
            );
            CFRelease(string);
            Some(units)
        }
    }

    /// `text` in CP949; characters CP949 lacks are dropped, so they simply never match.
    pub fn encode(text: &str) -> Vec<u8> {
        unsafe {
            let string =
                CFStringCreateWithBytes(ptr::null(), text.as_ptr(), text.len() as isize, UTF8, 0);
            if string.is_null() {
                return Vec::new();
            }
            let data = CFStringCreateExternalRepresentation(ptr::null(), string, DOS_KOREAN, 0);
            CFRelease(string);
            if data.is_null() {
                return Vec::new();
            }
            let bytes =
                std::slice::from_raw_parts(CFDataGetBytePtr(data), CFDataGetLength(data) as usize)
                    .to_vec();
            CFRelease(data);
            bytes
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub fn decode_units(_: &[u8]) -> Option<Vec<u16>> {
        None
    }

    pub fn encode(_: &str) -> Vec<u8> {
        Vec::new()
    }
}

pub(crate) use platform::{decode_units, encode};

/// True when the bytes before `cut` end in the lead byte of a two-byte character. Bytes from
/// 0x81 come in lead/trail pairs, so an odd run of them before the cut means it splits a pair.
pub(crate) fn splits_pair(data: &[u8], cut: usize) -> bool {
    let run = data[..cut].iter().rev().take_while(|&&b| b >= 0x81).count();
    run % 2 == 1
}
