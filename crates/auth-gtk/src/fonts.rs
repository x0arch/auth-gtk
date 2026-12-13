use std::{
    ffi::CString,
    fs::File,
    io::{Seek, Write},
    os::fd::{AsRawFd, FromRawFd},
    sync::OnceLock,
};

#[link(name = "fontconfig")]
unsafe extern "C" {
    fn FcConfigAppFontAddFile(config: *mut std::ffi::c_void, file: *const u8) -> i32;
}

unsafe extern "C" {
    fn memfd_create(name: *const std::ffi::c_char, flags: std::ffi::c_uint) -> std::ffi::c_int;
}

static FONT_FILES: OnceLock<Vec<File>> = OnceLock::new();

// Fontconfig's application font set is private to this process.
pub fn register() {
    FONT_FILES.get_or_init(load_fonts);
}

fn load_fonts() -> Vec<File> {
    let mut files = Vec::new();
    // Fontconfig can inspect WOFF2, but Pango does not enumerate those web fonts.
    // This is the original variable font decompressed with woff2_decompress;
    // its TrueType form provides every weight without a system-font fallback.
    for (name, bytes) in [(
        "InterVariable.ttf",
        include_bytes!("../resources/fonts/InterVariable.ttf").as_slice(),
    )] {
        let label = CString::new(name).unwrap();
        // CLOEXEC keeps these font descriptors out of the account login process.
        let fd = unsafe { memfd_create(label.as_ptr(), 1) };
        if fd < 0 {
            continue;
        }
        let mut file = unsafe { File::from_raw_fd(fd) };
        if file.write_all(bytes).and_then(|_| file.rewind()).is_err() {
            continue;
        }
        let path = CString::new(format!("/proc/self/fd/{}", file.as_raw_fd())).unwrap();
        if unsafe { FcConfigAppFontAddFile(std::ptr::null_mut(), path.as_ptr().cast()) } == 0 {
            log::warn!("Unable to load application font {name}");
        }
        // Fontconfig may open the path again for a new size or weight. Retain the
        // anonymous file for the process lifetime without creating a disk cache.
        files.push(file);
    }
    files
}
