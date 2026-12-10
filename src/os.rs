use alloc::borrow::Cow;

#[cfg(target_vendor = "apple")]
use crate::ErrorKind;
use crate::error::ResultKind;
#[cfg(any(target_os = "windows", test, feature = "__test"))]
use crate::normalize::normalize_ci_from_normalized_cs;
#[cfg(any(test, feature = "__test"))]
use crate::unicode::nfd;
#[cfg(any(
    target_os = "windows",
    target_vendor = "apple",
    test,
    feature = "__test"
))]
use crate::utils::cow;

/// Windows forbidden characters mapped to their Fullwidth equivalents.
#[cfg(any(target_os = "windows", test, feature = "__test"))]
#[must_use]
pub fn map_windows_forbidden(c: char) -> char {
    match c {
        '<' => '\u{FF1C}',
        '>' => '\u{FF1E}',
        ':' => '\u{FF1A}',
        '"' => '\u{FF02}',
        '\\' => '\u{FF3C}',
        '|' => '\u{FF5C}',
        '?' => '\u{FF1F}',
        '*' => '\u{FF0A}',
        _ => c,
    }
}

/// Returns the part before the first period with trailing ASCII spaces removed.
#[cfg(any(target_os = "windows", test, feature = "__test"))]
#[must_use]
pub fn windows_stem(name: &str) -> &str {
    name.split('.').next().unwrap_or(name).trim_end_matches(' ')
}

/// Whether an already-folded, space-trimmed stem exactly matches a Windows device name.
#[cfg(any(target_os = "windows", test, feature = "__test"))]
#[must_use]
pub fn is_reserved_windows_stem(folded_stem: &str) -> bool {
    const WINDOWS_RESERVED: &[&str] = &[
        "con",
        "conin$",
        "conout$",
        "prn",
        "aux",
        "nul",
        "com0",
        "com1",
        "com2",
        "com3",
        "com4",
        "com5",
        "com6",
        "com7",
        "com8",
        "com9",
        "com\u{00B9}",
        "com\u{00B2}",
        "com\u{00B3}",
        "lpt0",
        "lpt1",
        "lpt2",
        "lpt3",
        "lpt4",
        "lpt5",
        "lpt6",
        "lpt7",
        "lpt8",
        "lpt9",
        "lpt\u{00B9}",
        "lpt\u{00B2}",
        "lpt\u{00B3}",
    ];

    WINDOWS_RESERVED.contains(&folded_stem)
}

/// Map a case-sensitive normalized name to a Windows-compatible spelling.
///
/// The device check takes the stem from the CI form of the whole name. It
/// reuses `ci_normalized` when supplied and otherwise folds the Windows spelling.
///
/// # Panics
/// Should never panic.
#[cfg(any(target_os = "windows", test, feature = "__test"))]
pub fn windows_compatible_from_normalized_cs<'a>(
    s: &'a str,
    ci_normalized: Option<&str>,
) -> Cow<'a, str> {
    // Map forbidden characters.
    let result = cow(s.chars().map(map_windows_forbidden), s);

    // Forbidden-character mapping preserves stem boundaries and cannot introduce a device match.
    let ci_normalized = match ci_normalized {
        Some(ci) => Cow::Borrowed(ci),
        // Fold the whole name so CS and CI extract the stem the same way. This is
        // fast enough in practice, and long extensions are uncommon. If that ever
        // matters, we could investigate folding only the part before the first period.
        None => normalize_ci_from_normalized_cs(&result),
    };
    if is_reserved_windows_stem(windows_stem(&ci_normalized)) {
        let first = result
            .chars()
            .next()
            .expect("reserved name must contain a letter");
        debug_assert!(
            first.is_ascii_alphabetic(),
            "reserved name starts with non-ASCII-letter: {first:?}",
        );
        let fullwidth =
            char::from_u32(u32::from(first) + 0xFEE0).expect("invalid fullwidth letter");
        let mut buf = [0u8; 3];
        let mut owned = result.into_owned();
        owned.replace_range(..first.len_utf8(), fullwidth.encode_utf8(&mut buf));
        return Cow::Owned(owned);
    }

    result
}

/// Apple compatibility mapping: portable fallback.
///
/// NFD normalization + leading BOM removal, without calling into Apple frameworks.
/// Always available in test/`__test` builds; used by the real
/// `apple_compatible_from_normalized_cs` on Apple targets as well.
#[cfg(any(test, feature = "__test"))]
#[must_use]
pub fn apple_compatible_from_normalized_cs_fallback(s: &str) -> Cow<'_, str> {
    cow(nfd(s).trim_start_matches('\u{FEFF}').chars(), s)
}

/// Apple compatibility mapping: NFC to NFD conversion and BOM removal.
/// Uses `CFStringGetFileSystemRepresentation` to obtain the Darwin-native byte sequence.
///
/// # Errors
/// Returns an error if the name is invalid.
#[cfg(target_vendor = "apple")]
pub fn apple_compatible_from_normalized_cs(s: &str) -> ResultKind<Cow<'_, str>> {
    use objc2_core_foundation::CFString;

    let cf = CFString::from_str(s);
    let max_len = cf.maximum_size_of_file_system_representation();
    let mut buf = alloc::vec![0u8; max_len as usize];
    // SAFETY: buf is a valid, zero-initialized buffer of max_len bytes.
    // c_char and u8 have the same size; the cast is layout-compatible.
    let ok = unsafe { cf.file_system_representation(buf.as_mut_ptr().cast(), max_len) };
    if ok {
        let nul = buf
            .iter()
            .position(|&b| b == 0)
            .ok_or(ErrorKind::GetFileSystemRepresentationError)?;
        let result = core::str::from_utf8(&buf[..nul])
            .map_err(|_| ErrorKind::GetFileSystemRepresentationError)?;
        Ok(cow(result.chars(), s))
    } else {
        Err(ErrorKind::GetFileSystemRepresentationError)
    }
}

/// Apple compatibility mapping: NFC to NFD conversion and BOM removal.
/// Portable fallback using NFD normalization + leading BOM removal.
///
/// # Errors
/// This fallback is infallible but returns `ResultKind` for API compatibility.
#[cfg(all(not(target_vendor = "apple"), any(test, feature = "__test")))]
#[allow(clippy::unnecessary_wraps)]
pub fn apple_compatible_from_normalized_cs(s: &str) -> ResultKind<Cow<'_, str>> {
    Ok(apple_compatible_from_normalized_cs_fallback(s))
}

/// Apply the current OS's compatibility mapping.
#[cfg(target_os = "windows")]
#[allow(clippy::unnecessary_wraps)]
pub fn os_compatible_from_normalized_cs<'a>(
    s: &'a str,
    ci_normalized: Option<&str>,
) -> ResultKind<Cow<'a, str>> {
    Ok(windows_compatible_from_normalized_cs(s, ci_normalized))
}

/// Apply the current OS's compatibility mapping.
#[cfg(target_vendor = "apple")]
pub fn os_compatible_from_normalized_cs<'a>(
    s: &'a str,
    _: Option<&str>,
) -> ResultKind<Cow<'a, str>> {
    apple_compatible_from_normalized_cs(s)
}

/// Apply the current OS's compatibility mapping.
#[cfg(not(any(target_os = "windows", target_vendor = "apple")))]
#[allow(clippy::unnecessary_wraps)]
pub fn os_compatible_from_normalized_cs<'a>(
    s: &'a str,
    _: Option<&str>,
) -> ResultKind<Cow<'a, str>> {
    Ok(Cow::Borrowed(s))
}

#[cfg(test)]
mod tests {
    use alloc::borrow::Cow;
    use alloc::format;

    use super::apple_compatible_from_normalized_cs;
    use super::os_compatible_from_normalized_cs;
    use super::windows_compatible_from_normalized_cs;

    // --- windows_compatible_from_normalized_cs ---

    fn assert_windows_spelling(name: &str, ci_normalized: &str, expected: &str) {
        for ci in [None, Some(ci_normalized)] {
            assert_eq!(
                windows_compatible_from_normalized_cs(name, ci),
                expected,
                "{name:?} with CI form {ci:?}"
            );
        }
    }

    #[test]
    fn win_forbidden_chars() {
        assert_windows_spelling("A<B>C", "a<b>c", "A＜B＞C");
    }

    #[test]
    fn win_all_forbidden() {
        assert_windows_spelling(
            "<>:\"\\|?*",
            "<>:\"\\|?*",
            "\u{FF1C}\u{FF1E}\u{FF1A}\u{FF02}\u{FF3C}\u{FF5C}\u{FF1F}\u{FF0A}",
        );
    }

    #[test]
    fn win_escapes_reserved_names() {
        for (name, ci_normalized, expected) in [
            ("con", "con", "ｃon"),
            ("prn", "prn", "ｐrn"),
            ("aux", "aux", "ａux"),
            ("nul", "nul", "ｎul"),
            ("CON", "con", "ＣON"),
            ("Con", "con", "Ｃon"),
            ("NUL", "nul", "ＮUL"),
            ("Nul", "nul", "Ｎul"),
            ("Aux", "aux", "Ａux"),
            ("nul.txt", "nul.txt", "ｎul.txt"),
            ("CON.log", "con.log", "ＣON.log"),
            ("COM1.dat", "com1.dat", "ＣOM1.dat"),
            ("COM³.txt", "com³.txt", "ＣOM³.txt"),
        ] {
            assert_windows_spelling(name, ci_normalized, expected);
        }
    }

    #[test]
    fn win_escapes_port_device_names() {
        for digit in "0123456789¹²³".chars() {
            let com = format!("com{digit}");
            let lpt = format!("lpt{digit}");
            assert_windows_spelling(&com, &com, &format!("ｃom{digit}"));
            assert_windows_spelling(&format!("COM{digit}"), &com, &format!("ＣOM{digit}"));
            assert_windows_spelling(&lpt, &lpt, &format!("ｌpt{digit}"));
            assert_windows_spelling(&format!("LPT{digit}"), &lpt, &format!("ＬPT{digit}"));
        }
    }

    #[test]
    fn win_escapes_console_devices_and_padded_stems() {
        for (name, ci_normalized, expected) in [
            ("CONIN$", "conin$", "ＣONIN$"),
            ("conout$", "conout$", "ｃonout$"),
            ("ConIn$.txt", "conin$.txt", "ＣonIn$.txt"),
            ("cOnOuT$ .txt", "conout$ .txt", "ｃOnOuT$ .txt"),
            ("conın$", "conin$", "ｃonın$"),
            ("CONİN$ .txt", "conin$ .txt", "ＣONİN$ .txt"),
            ("Conİn$.txt", "conin$.txt", "Ｃonİn$.txt"),
            ("NUL .txt", "nul .txt", "ＮUL .txt"),
            ("COM²  .log", "com²  .log", "ＣOM²  .log"),
            (
                "LPT9 .archive.log",
                "lpt9 .archive.log",
                "ＬPT9 .archive.log",
            ),
            ("CONIN$ .a<b", "conin$ .a<b", "ＣONIN$ .a＜b"),
        ] {
            assert_windows_spelling(name, ci_normalized, expected);
        }
    }

    #[test]
    fn win_escapes_conin_with_dotted_i() {
        let ci_normalized = "conin$ .txt";
        assert_windows_spelling("CONİN$ .txt", ci_normalized, "ＣONİN$ .txt");
        assert_windows_spelling("coni\u{0307}n$ .txt", ci_normalized, "ｃoni\u{0307}n$ .txt");
        assert_windows_spelling("CoNİn$ .txt", ci_normalized, "ＣoNİn$ .txt");
    }

    #[test]
    fn win_preserves_names_similar_to_devices() {
        for (name, ci_normalized) in [
            ("CONIN.txt", "conin.txt"),
            ("CONOUT$x.txt", "conout$x.txt"),
            ("NULx.txt", "nulx.txt"),
            ("NUL\u{00A0}.txt", "nul\u{00A0}.txt"),
            ("COM10 .txt", "com10 .txt"),
            ("CONX", "conx"),
            ("nully", "nully"),
            ("com10", "com10"),
            ("lpt10", "lpt10"),
            ("auxiliary", "auxiliary"),
            ("nu.l", "nu.l"),
            ("readme", "readme"),
            (".gitignore", ".gitignore"),
        ] {
            assert_windows_spelling(name, ci_normalized, name);
        }
    }

    #[test]
    fn win_device_check_ignores_default_ignorables() {
        for (name, ci_normalized, expected) in [
            ("N\u{00AD}UL.txt", "nul.txt", "Ｎ\u{00AD}UL.txt"),
            ("NUL \u{200D}.txt", "nul .txt", "ＮUL \u{200D}.txt"),
            (
                "NUL\u{00A0}.\u{200D}x",
                "nul\u{00A0}.x",
                "NUL\u{00A0}.\u{200D}x",
            ),
            ("NUL.\u{200D}x", "nul.x", "ＮUL.\u{200D}x"),
        ] {
            assert_windows_spelling(name, ci_normalized, expected);
        }
    }

    #[test]
    fn win_normal_unchanged() {
        for ci in [None, Some("hello.txt")] {
            let result = windows_compatible_from_normalized_cs("Hello.txt", ci);
            assert!(matches!(result, Cow::Borrowed(_)));
            assert_eq!(result.as_ref(), "Hello.txt");
        }
    }

    // --- apple_compatible_from_normalized_cs ---

    #[test]
    fn apple_nfd_and_remove_bom() {
        assert_eq!(
            apple_compatible_from_normalized_cs("\u{FEFF}\u{00E9}")
                .unwrap()
                .as_ref(),
            "e\u{0301}"
        );
    }

    #[test]
    fn apple_ascii_unchanged() {
        let result = apple_compatible_from_normalized_cs("hello").unwrap();
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result.as_ref(), "hello");
    }

    #[test]
    fn apple_bom_removal_borrows() {
        let input = "\u{FEFF}hello";
        let result = apple_compatible_from_normalized_cs(input).unwrap();
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result.as_ref(), "hello");
        assert!(core::ptr::eq(
            result.as_ptr(),
            input["\u{FEFF}".len()..].as_ptr()
        ));
    }

    // --- os_compatible_from_normalized_cs ---

    #[test]
    fn os_compatible_from_normalized_cs_ascii_unchanged() {
        for ci in [None, Some("hello.txt")] {
            assert_eq!(
                os_compatible_from_normalized_cs("Hello.txt", ci).unwrap(),
                "Hello.txt"
            );
        }
    }

    #[test]
    fn os_compatible_from_normalized_cs_forbidden_chars() {
        for ci in [None, Some("a<b")] {
            let result = os_compatible_from_normalized_cs("a<b", ci).unwrap();
            #[cfg(target_os = "windows")]
            assert_eq!(result.as_ref(), "a\u{FF1C}b");
            #[cfg(not(target_os = "windows"))]
            assert_eq!(result.as_ref(), "a<b");
        }
    }

    #[test]
    fn os_compatible_from_normalized_cs_reserved_name() {
        for ci in [None, Some("nul")] {
            let result = os_compatible_from_normalized_cs("NUL", ci).unwrap();
            #[cfg(target_os = "windows")]
            assert_eq!(result.as_ref(), "ＮUL");
            #[cfg(not(target_os = "windows"))]
            assert_eq!(result.as_ref(), "NUL");
        }
    }

    #[test]
    fn os_compatible_from_normalized_cs_nfc_input() {
        for ci in [None, Some("\u{00E9}")] {
            let result = os_compatible_from_normalized_cs("\u{00E9}", ci).unwrap();
            #[cfg(target_vendor = "apple")]
            assert_eq!(result.as_ref(), "e\u{0301}");
            #[cfg(not(target_vendor = "apple"))]
            assert_eq!(result.as_ref(), "\u{00E9}");
        }
    }
}
