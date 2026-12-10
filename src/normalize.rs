use alloc::borrow::Cow;

use crate::ErrorKind;
use crate::error::ResultKind;
use crate::unicode::case_fold;
use crate::unicode::is_above;
use crate::unicode::is_assigned;
use crate::unicode::is_control;
use crate::unicode::is_default_ignorable;
use crate::unicode::is_greek_letter;
use crate::unicode::is_soft_dotted;
use crate::unicode::is_starter;
use crate::unicode::is_whitespace;
use crate::unicode::nfc;
use crate::unicode::nfd;
use crate::utils::cow;

/// Map Fullwidth characters (U+FF01..U+FF5E) to their ASCII equivalents.
#[must_use]
pub fn map_fullwidth(s: &str) -> Cow<'_, str> {
    cow(
        s.chars().map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        }),
        s,
    )
}

/// Post-case-fold fixup for casing inconsistencies.
/// Applied after `toCasefold()` in case-insensitive mode.
///
/// - Removes Greek combining marks and reorders spacing iotas as described
///   under **Greek mark removal and iota reordering** in the crate-level
///   normalization pipeline.
/// - Maps dotless ı (U+0131) to ASCII i.
///   `toCasefold()` treats ı as distinct from i, yet `toUppercase(ı)` = I
///   even without locale tailoring, creating collisions that folding alone misses.
/// - Strips U+0307 COMBINING DOT ABOVE after any `Soft_Dotted` character
///   (e.g. i, j, Cyrillic і/ј), blocked by intervening starters or CCC=230
///   Above combiners (matching the Unicode `After_Soft_Dotted` condition).
///   Because Greek combining marks are removed first, such a mark does not
///   block this stripping even if its canonical combining class is 230 (Above).
///   This handles the `i\u{0307}` output from `toCasefold(İ)` and Lithuanian
///   casing rules: lowercase adds U+0307 after I/J/Į when more accents are above
///   (e.g. `lt_lowercase("J\u{0301}")` = `j\u{0307}\u{0301}`), and upper/titlecase
///   removes U+0307 after soft-dotted characters
///   (e.g. `lt_uppercase("j\u{0307}")` = `J`).
/// - Maps Armenian U+057E (վ) to U+0582 (ւ) when it immediately follows
///   U+0565 (ե).  ICU Armenian upper/title casing maps Armenian U+0587 (և),
///   the letter Yew, to ԵՎ/Եվ, while Unicode case folding and root casing use
///   the ECH + YIWN sequence.
/// - Maps Nuskhuri U+2D00--U+2D25 to Mkhedruli U+10D0--U+10F5 to match
///   the Georgian equivalences in the HFS Plus case-insensitive comparison.
///
/// Note: this function relies on the invariant that `toCasefold()` preserves
/// the `Soft_Dotted` property — every `Soft_Dotted` character either folds to
/// itself or to another `Soft_Dotted` character. The reverse is not true: some
/// non-`Soft_Dotted` characters fold to `Soft_Dotted` ones (e.g. I → i), but
/// that is harmless since it only adds extra dot stripping, not skips it.
/// This invariant is verified by a test in `unicode.rs`.
///
/// See <https://www.unicode.org/Public/18.0.0/ucd/SpecialCasing.txt>.
#[must_use]
pub fn fixup_case_fold(s: &str) -> Cow<'_, str> {
    cow(
        fixup_greek_marks(s)
            .scan(false, |strip_dot_above, c| {
                Some(match c {
                    '\u{0131}' => {
                        // ı → i (i is Soft_Dotted)
                        *strip_dot_above = true;
                        Some('i')
                    }
                    _ if is_soft_dotted(c) => {
                        *strip_dot_above = true;
                        Some(c)
                    }
                    '\u{0307}' if *strip_dot_above => {
                        // Strip combining dot above after Soft_Dotted character
                        None
                    }
                    _ => {
                        // Reset on starters (CCC=0) or CCC=230 (Above), matching
                        // the `After_Soft_Dotted`, `More_Above`, `Before_Dot`, and
                        // `After_I` conditions in SpecialCasing.txt.
                        if is_starter(c) || is_above(c) {
                            *strip_dot_above = false;
                        }
                        Some(c)
                    }
                })
            })
            .flatten()
            .scan(false, |after_armenian_ech, c| {
                let mapped = if *after_armenian_ech && c == '\u{057E}' {
                    // Armenian ե + վ → ե + ւ. This reconciles ICU's
                    // Armenian casing of Yew (և) with its default case fold.
                    '\u{0582}'
                } else {
                    c
                };
                *after_armenian_ech = mapped == '\u{0565}';
                Some(mapped)
            })
            .map(|c| match c {
                '\u{2D00}'..='\u{2D25}' => char::from_u32(c as u32 - 0x2D00 + 0x10D0).unwrap_or(c),
                _ => c,
            }),
        s,
    )
}

fn fixup_greek_marks(s: &str) -> impl Iterator<Item = char> + '_ {
    const IOTA: char = '\u{03B9}';

    let mut chars = s.char_indices();
    let mut after_greek_letter = false;
    core::iter::from_fn(move || {
        let start = chars.offset();
        if start == s.len() {
            return None;
        }

        // Read a run of nonstarters and iotas through the following starter.
        let mut iotas = 0;
        let (end, starter) = loop {
            match chars.next() {
                Some((_, IOTA)) => iotas += 1,
                Some((offset, c)) if is_starter(c) => break (offset, Some(c)),
                Some(_) => {}
                None => break (s.len(), None),
            }
        };

        let remove_marks = after_greek_letter || iotas != 0;
        after_greek_letter = starter.is_some_and(is_greek_letter);
        Some(
            s[start..end]
                .chars()
                .filter(move |&c| c != IOTA && !(remove_marks && is_removed_greek_mark(c)))
                .chain(core::iter::repeat_n(IOTA, iotas))
                .chain(starter),
        )
    })
    .flatten()
}

const REMOVED_GREEK_MARKS: &[char] = &[
    '\u{0300}', // COMBINING GRAVE ACCENT
    '\u{0301}', // COMBINING ACUTE ACCENT
    '\u{0302}', // COMBINING CIRCUMFLEX ACCENT
    '\u{0303}', // COMBINING TILDE
    '\u{0304}', // COMBINING MACRON
    '\u{0306}', // COMBINING BREVE
    '\u{0308}', // COMBINING DIAERESIS
    '\u{0311}', // COMBINING INVERTED BREVE
    '\u{0313}', // COMBINING COMMA ABOVE
    '\u{0314}', // COMBINING REVERSED COMMA ABOVE
    '\u{0342}', // COMBINING GREEK PERISPOMENI
    '\u{0343}', // COMBINING GREEK KORONIS
    '\u{0344}', // COMBINING GREEK DIALYTIKA TONOS
];

fn is_removed_greek_mark(c: char) -> bool {
    REMOVED_GREEK_MARKS.contains(&c)
}

/// Normalize a plaintext path element name case-sensitively.
///
/// Pipeline: NFD → fullwidth mapping → edge trimming → validation → NFC.
///
/// # Errors
/// Returns an error if the name is invalid.
pub fn normalize_cs(name: &str) -> ResultKind<Cow<'_, str>> {
    let s = nfd(name);
    let s = map_fullwidth(&s);
    let s = trim_path_element(&s);
    validate_path_element(s)?;
    let s = nfc(s);
    debug_assert!(validate_path_element(&s).is_ok());
    Ok(cow(s.chars(), name))
}

/// Trims the edges of a path element name before validation.
#[must_use]
pub fn trim_path_element(s: &str) -> &str {
    // Leave controls and unassigned code points for validation.
    let s = s.trim_start_matches(|c| {
        (is_whitespace(c) || is_default_ignorable(c)) && !is_control(c) && is_assigned(c)
    });
    // Scan the trailing run of periods, whitespace, and default-ignorables.
    // Trim from its first period or whitespace, keeping any ignorables before it.
    let mut end = s.len();
    for (index, c) in s.char_indices().rev() {
        let is_period_or_whitespace = c == '.' || is_whitespace(c);
        if (!is_period_or_whitespace && !is_default_ignorable(c))
            || is_control(c)
            || !is_assigned(c)
        {
            break;
        }
        if is_period_or_whitespace {
            end = index;
        }
    }
    &s[..end]
}

/// Derive the case-insensitive normalized form from an already case-sensitive normalized name.
///
/// Decomposes the name, removes default-ignorable characters, and restores
/// canonical order before folding. CS normalization has already handled validation
/// and edge trimming.
#[must_use]
pub fn normalize_ci_from_normalized_cs(cs_normalized: &str) -> Cow<'_, str> {
    let s = nfd(cs_normalized);
    let stripped;
    let s = if s.contains(is_default_ignorable) {
        stripped = cow(s.chars().filter(|&c| !is_default_ignorable(c)), &s);
        // An ignorable starter can keep adjacent combining marks apart.
        nfd(&stripped)
    } else {
        s
    };
    let s = case_fold(&s);
    let s = fixup_case_fold(&s);
    let s = nfc(&s);
    cow(s.chars(), cs_normalized)
}

/// Validate a path element name after edge trimming.
///
/// Rejects empty names and names containing `/`, `\0`, Unicode `Control`
/// characters, or unassigned Unicode characters.
///
/// # Errors
/// Returns an error if the name is invalid.
pub fn validate_path_element(name: &str) -> ResultKind<()> {
    if name.is_empty() {
        return Err(ErrorKind::Empty);
    }
    for c in name.chars() {
        match c {
            '\0' => return Err(ErrorKind::ContainsNullByte),
            _ if is_control(c) => return Err(ErrorKind::ContainsControlCharacter),
            '/' => return Err(ErrorKind::ContainsForwardSlash),
            _ if !is_assigned(c) => return Err(ErrorKind::ContainsUnassignedChar),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use alloc::borrow::Cow;
    use alloc::string::String;

    use icu_casemap::CaseMapper;

    use super::REMOVED_GREEK_MARKS;
    use super::fixup_case_fold;
    use super::fixup_greek_marks;
    use super::is_removed_greek_mark;
    use super::map_fullwidth;
    use super::normalize_ci_from_normalized_cs;
    use super::normalize_cs;
    use super::validate_path_element;
    use crate::ErrorKind;
    use crate::unicode::is_starter;

    // --- map_fullwidth ---

    #[test]
    fn map_fullwidth_letters() {
        assert_eq!(map_fullwidth("\u{FF21}\u{FF41}"), "Aa");
    }

    #[test]
    fn map_fullwidth_digits() {
        assert_eq!(map_fullwidth("\u{FF10}\u{FF19}"), "09");
    }

    #[test]
    fn map_fullwidth_symbols() {
        assert_eq!(map_fullwidth("\u{FF01}"), "!");
    }

    #[test]
    fn map_fullwidth_mixed() {
        assert_eq!(map_fullwidth("abc\u{FF21}def"), "abcAdef");
    }

    #[test]
    fn map_fullwidth_pure_ascii() {
        let result = map_fullwidth("hello");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "hello");
    }

    #[test]
    fn map_fullwidth_all_characters() {
        let fullwidth: String = ('\u{FF01}'..='\u{FF5E}').collect();
        let ascii: String = ('!'..='~').collect();
        assert_eq!(map_fullwidth(&fullwidth), ascii);
    }

    // --- fixup_case_fold ---

    #[test]
    fn fixup_case_fold_dotless_lowercase() {
        assert_eq!(fixup_case_fold("\u{0131}"), "i");
    }

    #[test]
    fn fixup_case_fold_dotless_lowercase_with_dot() {
        // ı followed by combining dot above: ı→i and strip the dot.
        // This handles Turkic fold output: fold_turkic("I\u{0307}") = "ı\u{0307}".
        assert_eq!(fixup_case_fold("\u{0131}\u{0307}"), "i");
    }

    #[test]
    fn fixup_case_fold_mixed() {
        assert_eq!(fixup_case_fold("a\u{0131}b\u{0131}c"), "aibic");
    }

    #[test]
    fn fixup_case_fold_ascii_unchanged() {
        let result = fixup_case_fold("Hello");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "Hello");
    }

    #[test]
    fn fixup_case_fold_nfd_decomposed() {
        // After case_fold, İ decomposes to i + U+0307. The dot is stripped.
        let result = fixup_case_fold("i\u{0307}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "i");
    }

    #[test]
    fn fixup_case_fold_intervening_combiner() {
        // U+0327 COMBINING CEDILLA has CCC=202 (not Above), so dot stripping proceeds.
        let result = fixup_case_fold("i\u{0327}\u{0307}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "i\u{0327}");
    }

    #[test]
    fn fixup_case_fold_multiple_dots() {
        let result = fixup_case_fold("i\u{0307}\u{0307}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "i");
    }

    #[test]
    fn fixup_case_fold_dot_on_other_base() {
        let result = fixup_case_fold("e\u{0307}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "e\u{0307}");
    }

    #[test]
    fn fixup_case_fold_dot_after_starter_resets() {
        let result = fixup_case_fold("ia\u{0307}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "ia\u{0307}");
    }

    #[test]
    fn fixup_case_fold_multiple_combiners_then_dot() {
        let result = fixup_case_fold("i\u{0325}\u{0327}\u{0307}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "i\u{0325}\u{0327}");
    }

    #[test]
    fn fixup_case_fold_above_combiner_blocks_strip() {
        // U+0301 COMBINING ACUTE ACCENT has CCC=230 (Above), which blocks dot stripping.
        let result = fixup_case_fold("i\u{0301}\u{0307}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "i\u{0301}\u{0307}");
    }

    // --- fixup_case_fold: Armenian Yew ---

    #[test]
    fn fixup_case_fold_armenian_ech_vew() {
        assert_eq!(fixup_case_fold("\u{0565}\u{057E}"), "\u{0565}\u{0582}");
    }

    #[test]
    fn fixup_case_fold_armenian_vew_outside_sequence_unchanged() {
        for input in ["\u{057E}", "\u{057E}\u{0565}", "\u{0565}a\u{057E}"] {
            let result = fixup_case_fold(input);
            assert!(matches!(result, Cow::Borrowed(_)));
            assert_eq!(result, input);
        }
    }

    // --- Greek mark removal and iota ordering ---

    #[test]
    fn removed_greek_marks_exhaustive() {
        let mut found = alloc::vec::Vec::new();
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if is_removed_greek_mark(c) {
                assert!(!is_starter(c), "removed Greek mark U+{cp:04X} is a starter");
                found.push(c);
            }
        }
        assert_eq!(found, REMOVED_GREEK_MARKS);
    }

    #[test]
    fn fixup_greek_marks_preserves_text_without_applicable_marks() {
        for input in [
            "",
            "report.txt",
            "αβγ",
            "ιι",
            "\u{0301}",
            "\u{0375}\u{0301}",
        ] {
            assert_eq!(
                fixup_greek_marks(input).collect::<String>(),
                input,
                "{input:?}"
            );
        }
    }

    #[test]
    fn fixup_greek_marks_removes_listed_marks() {
        use alloc::format;

        for &mark in REMOVED_GREEK_MARKS {
            let latin = format!("e{mark}");
            assert_eq!(fixup_greek_marks(&latin).collect::<String>(), latin);
            for (input, expected) in [
                (format!("α{mark}"), "α"),
                (format!("e{mark}ι"), "eι"),
                (format!("eι{mark}"), "eι"),
                (format!("eι{mark}ι"), "eιι"),
                (format!("{mark}ι"), "ι"),
            ] {
                assert_eq!(
                    fixup_greek_marks(&input).collect::<String>(),
                    expected,
                    "{input:?}"
                );
            }
        }
    }

    #[test]
    fn fixup_greek_marks_moves_iotas_after_retained_marks() {
        for (input, expected) in [
            ("α\u{0323}\u{0301}\u{0307}", "α\u{0323}\u{0307}"),
            ("i\u{0301}ι\u{0307}ι\u{0305}", "i\u{0307}\u{0305}ιι"),
            ("ι\u{0305}ι\u{0323}", "\u{0305}\u{0323}ιι"),
            ("\u{05C7}ι\u{0323}x", "\u{05C7}\u{0323}ιx"),
            ("ι\u{0323}xι\u{0305}", "\u{0323}ιx\u{0305}ι"),
        ] {
            assert_eq!(
                fixup_greek_marks(input).collect::<String>(),
                expected,
                "{input:?}"
            );
        }
    }

    #[test]
    fn fixup_greek_marks_respects_starter_boundaries() {
        for (input, expected) in [
            ("α\u{0301}e\u{0301}", "αe\u{0301}"),
            ("e\u{0301}α\u{0301}", "e\u{0301}α"),
            ("e\u{0301}😀ι\u{0323}", "e\u{0301}😀\u{0323}ι"),
            ("e\u{0301}ιx\u{0301}", "eιx\u{0301}"),
            // U+034F COMBINING GRAPHEME JOINER is a starter.
            ("e\u{0301}\u{034F}ι\u{0323}", "e\u{0301}\u{034F}\u{0323}ι"),
            ("α\u{034F}\u{0301}", "α\u{034F}\u{0301}"),
        ] {
            assert_eq!(
                fixup_greek_marks(input).collect::<String>(),
                expected,
                "{input:?}"
            );
        }
    }

    #[test]
    fn fixup_case_fold_greek_marks() {
        for &mark in REMOVED_GREEK_MARKS {
            let mut input = String::from('\u{03B1}');
            input.push(mark);
            assert_eq!(fixup_case_fold(&input), "\u{03B1}");
        }

        assert_eq!(fixup_case_fold("\u{03A5}\u{0344}"), "\u{03A5}");
        assert_eq!(
            fixup_case_fold("\u{03B1}\u{03C5}\u{0308}"),
            "\u{03B1}\u{03C5}"
        );

        let non_greek = fixup_case_fold("e\u{0301}");
        assert!(matches!(non_greek, Cow::Borrowed(_)));
        assert_eq!(non_greek, "e\u{0301}");
    }

    #[test]
    fn fixup_case_fold_greek_diacritics_after_unrelated_nonstarter() {
        assert_eq!(
            fixup_case_fold("\u{03B9}\u{05C7}\u{0308}\u{0301}"),
            "\u{05C7}\u{03B9}"
        );
        assert_eq!(
            fixup_case_fold("\u{03B1}\u{05C7}\u{03C5}\u{0308}"),
            "\u{03B1}\u{05C7}\u{03C5}"
        );
    }

    #[test]
    fn fixup_case_fold_removed_greek_above_does_not_block_dot_stripping() {
        assert_eq!(
            fixup_case_fold("\u{03F3}\u{0347}\u{0308}\u{0301}\u{0307}"),
            "\u{03F3}\u{0347}"
        );
    }

    // --- fixup_case_fold: Lithuanian J dot stripping ---

    #[test]
    fn fixup_case_fold_j_dot_above_stripped() {
        // Lithuanian lowercase adds U+0307 after j.
        assert_eq!(fixup_case_fold("j\u{0307}"), "j");
    }

    #[test]
    fn fixup_case_fold_j_dot_with_circumflex() {
        // Lithuanian lowercase of Ĵ + accent: j + dot + circumflex → dot stripped
        assert_eq!(fixup_case_fold("j\u{0307}\u{0302}"), "j\u{0302}");
    }

    #[test]
    fn fixup_case_fold_j_no_dot_unchanged() {
        let result = fixup_case_fold("j\u{0302}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "j\u{0302}");
    }

    // --- fixup_case_fold: Soft_Dotted characters ---

    #[test]
    fn fixup_case_fold_cyrillic_i_dot_stripped() {
        // Cyrillic і (U+0456) has the Soft_Dotted property.
        assert_eq!(fixup_case_fold("\u{0456}\u{0307}"), "\u{0456}");
    }

    #[test]
    fn fixup_case_fold_cyrillic_je_dot_stripped() {
        // Cyrillic ј (U+0458) has the Soft_Dotted property.
        assert_eq!(fixup_case_fold("\u{0458}\u{0307}"), "\u{0458}");
    }

    #[test]
    fn fixup_case_fold_i_ogonek_dot_stripped() {
        // Latin į (U+012F) has the Soft_Dotted property.
        assert_eq!(fixup_case_fold("\u{012F}\u{0307}"), "\u{012F}");
    }

    // --- normalize ---

    #[test]
    fn normalize_trims_leading_bom() {
        for input in ["\u{FEFF}hello.txt", " \u{FEFF}\u{FEFF} hello.txt"] {
            assert_eq!(normalize_cs(input).unwrap(), "hello.txt");
        }
    }

    #[test]
    fn normalize_maps_fullwidth() {
        let fullwidth = normalize_cs("\u{FF21}bc.txt").unwrap();
        let ascii = normalize_cs("Abc.txt").unwrap();
        assert_eq!(fullwidth, ascii);
    }

    #[test]
    fn normalize_strips_whitespace() {
        let with_whitespace = normalize_cs("\u{3000} hello \u{3000}").unwrap();
        let without_whitespace = normalize_cs("hello").unwrap();
        assert_eq!(with_whitespace, without_whitespace);
        assert!(matches!(with_whitespace, Cow::Borrowed(_)));
        assert!(matches!(without_whitespace, Cow::Borrowed(_)));
    }

    #[test]
    fn normalize_trailing_whitespace_borrows_prefix() {
        let input = "hello   ";
        let result = normalize_cs(input).unwrap();
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "hello");
        assert!(core::ptr::eq(result.as_ptr(), input.as_ptr()));
    }

    #[test]
    fn normalize_leading_whitespace_borrows_suffix() {
        let input = "   hello";
        let result = normalize_cs(input).unwrap();
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "hello");
        assert!(core::ptr::eq(result.as_ptr(), input[3..].as_ptr()));
    }

    #[test]
    fn normalize_normalizes_unicode() {
        let nfd_input = normalize_cs("e\u{0301}.txt").unwrap();
        let composed = normalize_cs("\u{00E9}.txt").unwrap();
        assert_eq!(nfd_input, composed);
    }

    #[test]
    fn normalize_rejects_control_chars() {
        use alloc::format;
        // All Cc characters except null (which gets ContainsNullByte)
        for cp in (0x01..=0x1Fu32).chain(0x7F..=0x9F) {
            let c = char::from_u32(cp).unwrap();
            let input = format!("a{c}b");
            assert_eq!(
                normalize_cs(&input),
                Err(ErrorKind::ContainsControlCharacter),
                "expected ContainsControlCharacter for U+{cp:04X}"
            );
        }
    }

    #[test]
    fn normalize_turkish_i_sensitive() {
        let ascii_upper = normalize_cs("I").unwrap();
        let ascii_lower = normalize_cs("i").unwrap();
        let dotted = normalize_cs("\u{0130}").unwrap();
        let dotless = normalize_cs("\u{0131}").unwrap();
        assert_eq!(ascii_upper, "I");
        assert_eq!(ascii_lower, "i");
        assert_eq!(dotted, "\u{0130}");
        assert_eq!(dotless, "\u{0131}");
        assert_ne!(ascii_upper, ascii_lower);
        assert_ne!(ascii_upper, dotted);
        assert_ne!(ascii_upper, dotless);
        assert_ne!(ascii_lower, dotted);
        assert_ne!(ascii_lower, dotless);
        assert_ne!(dotted, dotless);
    }

    // --- D145: U+0345 COMBINING GREEK YPOGEGRAMMENI ---

    #[test]
    fn normalize_ypogegrammeni_sensitive_preserved() {
        let cs = normalize_cs("\u{0345}").unwrap();
        assert_eq!(cs, "\u{0345}");
    }

    #[test]
    fn normalize_ypogegrammeni_with_overline_sensitive() {
        let a = normalize_cs("\u{0345}\u{0305}").unwrap();
        let b = normalize_cs("\u{0305}\u{0345}").unwrap();
        assert_eq!(a, b);
        assert_eq!(a, "\u{0305}\u{0345}");
    }

    #[test]
    fn normalize_ypogegrammeni_with_dot_below_insensitive() {
        let cm = CaseMapper::new();
        let root = "und".parse().unwrap();
        let nfc = "\u{1FB3}\u{0323}";
        assert_eq!(normalize_ci_from_normalized_cs(nfc), "α\u{0323}ι");
        for (input, uppercase) in [(nfc, "ΑΙ\u{0323}"), ("α\u{0323}\u{0345}", "Α\u{0323}Ι")] {
            assert_eq!(cm.uppercase_to_string(input, &root), uppercase);
            assert_eq!(normalize_cs(input).unwrap(), nfc);
            assert_eq!(normalize_cs(uppercase).unwrap(), uppercase);
            assert_eq!(normalize_ci_from_normalized_cs(uppercase), "α\u{0323}ι");
        }
    }

    #[test]
    fn normalize_marks_around_iota_insensitive() {
        for (input, expected) in [
            ("e\u{0345}\u{0301}", "eι"),
            ("eι\u{0301}", "eι"),
            ("éι", "eι"),
            ("é", "é"),
            ("éxι\u{0323}", "éx\u{0323}ι"),
            ("ι\u{0305}ι\u{0323}", "\u{0323}\u{0305}ιι"),
            ("iι\u{0301}\u{0307}", "iι"),
            ("iι\u{0305}\u{0307}", "i\u{0305}\u{0307}ι"),
        ] {
            let cs = normalize_cs(input).unwrap();
            assert_eq!(normalize_ci_from_normalized_cs(&cs), expected, "{input:?}");
            assert_eq!(normalize_ci_from_normalized_cs(expected), expected);
        }
    }

    // --- U+FB04 LATIN SMALL LIGATURE FFL ---

    #[test]
    fn normalize_ligature_ffl_sensitive() {
        let cs = normalize_cs("\u{FB04}").unwrap();
        assert_eq!(cs, "\u{FB04}");
    }

    // --- Supplementary plane case folding (Deseret) ---

    #[test]
    fn normalize_deseret_sensitive() {
        let upper = normalize_cs("\u{10400}").unwrap();
        let lower = normalize_cs("\u{10428}").unwrap();
        assert_ne!(upper, lower);
    }

    // --- Greek sigma ---

    #[test]
    fn normalize_greek_sigma_sensitive() {
        let small = normalize_cs("\u{03C3}").unwrap();
        let final_sigma = normalize_cs("\u{03C2}").unwrap();
        assert_ne!(small, final_sigma);
    }

    // --- Canonical equivalence ---

    #[test]
    fn normalize_ohm_sign_equals_omega() {
        let ohm = normalize_cs("\u{2126}").unwrap();
        let omega = normalize_cs("\u{03A9}").unwrap();
        assert_eq!(ohm, omega);
    }

    #[test]
    fn normalize_angstrom_equals_a_ring() {
        let angstrom = normalize_cs("\u{212B}").unwrap();
        let a_ring = normalize_cs("\u{00C5}").unwrap();
        assert_eq!(angstrom, a_ring);
    }

    // --- DZ digraph ---

    #[test]
    fn normalize_dz_digraph_sensitive() {
        let upper = normalize_cs("\u{01F1}").unwrap();
        let title = normalize_cs("\u{01F2}").unwrap();
        let lower = normalize_cs("\u{01F3}").unwrap();
        assert_ne!(upper, title);
        assert_ne!(upper, lower);
        assert_ne!(title, lower);
    }

    #[test]
    fn normalize_ascii_i_sensitive() {
        let upper = normalize_cs("I").unwrap();
        let lower = normalize_cs("i").unwrap();
        assert_ne!(upper, lower);
        assert_eq!(upper, "I");
        assert_eq!(lower, "i");
    }

    #[test]
    fn normalize_empty_and_all_suffix_names_rejected() {
        for input in ["", "  ", ".", "..", ".. ", "...", ". .", "．\u{00A0}．"] {
            assert_eq!(normalize_cs(input), Err(ErrorKind::Empty), "{input:?}");
        }
    }

    #[test]
    fn normalize_trims_mixed_trailing_periods_and_whitespace() {
        for input in ["report.", "report. . ", "　report .\u{00A0}．"] {
            assert_eq!(normalize_cs(input).unwrap(), "report", "{input:?}");
        }
    }

    #[test]
    fn normalize_preserves_other_punctuation_and_nontrailing_periods() {
        for input in [
            ".gitignore",
            "a.b",
            "Draft…",
            "file․",
            "file‥",
            "file﹒",
            "file︙",
            "file︰",
            "file。",
        ] {
            assert_eq!(normalize_cs(input).unwrap(), input);
        }
    }

    #[test]
    fn normalize_rejects_control_in_trailing_periods_and_whitespace() {
        for input in ["report.\t", "report\t ."] {
            assert_eq!(
                normalize_cs(input),
                Err(ErrorKind::ContainsControlCharacter)
            );
        }
    }

    #[test]
    fn normalize_slash_rejected() {
        assert_eq!(normalize_cs("a/b"), Err(ErrorKind::ContainsForwardSlash));
    }

    #[test]
    fn normalize_bom_only_rejected() {
        assert_eq!(normalize_cs("\u{FEFF}"), Err(ErrorKind::Empty));
    }

    #[test]
    fn normalize_bom_dot_rejected() {
        assert_eq!(normalize_cs("\u{FEFF}."), Err(ErrorKind::Empty));
    }

    // --- validate_path_element ---

    #[test]
    fn validate_empty_rejected() {
        assert_eq!(validate_path_element(""), Err(ErrorKind::Empty));
    }

    #[test]
    fn validate_slash_rejected() {
        assert_eq!(
            validate_path_element("a/b"),
            Err(ErrorKind::ContainsForwardSlash)
        );
    }

    #[test]
    fn validate_valid_path_element() {
        assert!(validate_path_element("hello.txt").is_ok());
    }

    #[test]
    fn validate_dotfile() {
        assert!(validate_path_element(".gitignore").is_ok());
    }

    #[test]
    fn validate_accepts_periods_in_nonempty_names() {
        for name in [".a", "a..", "a...", ".\u{200D}a."] {
            assert!(validate_path_element(name).is_ok());
        }
    }

    #[test]
    fn validate_unicode() {
        assert!(validate_path_element("日本語.txt").is_ok());
    }

    #[test]
    fn validate_null_byte_rejected() {
        assert_eq!(
            validate_path_element("\0"),
            Err(ErrorKind::ContainsNullByte)
        );
        assert_eq!(
            validate_path_element("a\0b"),
            Err(ErrorKind::ContainsNullByte)
        );
    }

    #[test]
    fn validate_control_character_rejected() {
        use alloc::format;
        // All Cc characters except null (which gets ContainsNullByte)
        let controls = (0x01..=0x1Fu32).chain(0x7F..=0x9Fu32);
        for cp in controls {
            let c = char::from_u32(cp).unwrap();
            let input = format!("a{c}b");
            assert_eq!(
                validate_path_element(&input),
                Err(ErrorKind::ContainsControlCharacter),
                "expected ContainsControlCharacter for U+{cp:04X}"
            );
        }
    }

    #[test]
    fn validate_unassigned_rejected() {
        assert_eq!(
            validate_path_element("a\u{0378}b"),
            Err(ErrorKind::ContainsUnassignedChar)
        );
    }

    #[test]
    fn validate_assigned_accepted() {
        assert!(validate_path_element("hello.txt").is_ok());
        assert!(validate_path_element("\u{1FAEA}").is_ok()); // DISTORTED FACE
    }

    // --- normalize_cs ---

    #[test]
    fn normalize_cs_unassigned_rejected() {
        assert_eq!(
            normalize_cs("a\u{0378}b"),
            Err(ErrorKind::ContainsUnassignedChar)
        );
    }

    #[test]
    fn normalize_cs_null_byte_rejected() {
        assert_eq!(normalize_cs("a\0b"), Err(ErrorKind::ContainsNullByte));
    }

    #[test]
    fn normalize_sensitive_preserves_case() {
        let upper = normalize_cs("Hello.txt").unwrap();
        let lower = normalize_cs("hello.txt").unwrap();
        assert_ne!(upper, lower);
        assert!(matches!(upper, Cow::Borrowed(_)));
        assert!(matches!(lower, Cow::Borrowed(_)));
    }

    // --- normalize_ci_from_normalized_cs ---

    #[test]
    fn normalize_unicode18_characters() {
        for (input, expected) in [
            ("\u{A7DD}", "\u{0277}"),   // LATIN CAPITAL LETTER CLOSED OMEGA
            ("\u{1DF95}", "ss"),        // LATIN SMALL LIGATURE LONG S WITH DESCENDER S
            ("\u{18E00}", "\u{18E00}"), // Jurchen
            ("\u{3D000}", "\u{3D000}"), // Seal
            ("\u{1FAEB}", "\u{1FAEB}"), // CRACKING FACE
            // New Soft_Dotted characters participate in dot removal.
            ("\u{1DF6F}\u{0307}", "\u{1DF6F}"),
            ("\u{1DF70}\u{0307}", "\u{1DF70}"),
            ("\u{1DF71}\u{0307}", "\u{1DF71}"),
            ("\u{1DFD9}\u{0307}", "\u{1DFD9}"),
            // New Greek modifier letters participate in Greek mark removal.
            ("\u{1DFF3}\u{0301}", "\u{1DFF3}"),
            ("\u{1DFF4}\u{0301}", "\u{1DFF4}"),
            // COMBINING GRAVE-DOT has CCC=230 and blocks dot removal.
            ("i\u{1ADE}\u{0307}", "i\u{1ADE}\u{0307}"),
        ] {
            let cs = normalize_cs(input).unwrap();
            assert_eq!(cs, input, "case-sensitive normalization of {input:?}");
            let ci = normalize_ci_from_normalized_cs(&cs);
            assert_eq!(ci, expected, "case-insensitive normalization of {input:?}");
            assert_eq!(normalize_cs(&ci).unwrap(), ci);
            assert_eq!(normalize_ci_from_normalized_cs(&ci), ci);
        }
    }

    #[test]
    fn ci_from_cs_turkish_i() {
        assert_eq!(normalize_ci_from_normalized_cs("I"), "i");
        assert_eq!(normalize_ci_from_normalized_cs("i"), "i");
        // İ (U+0130) is already NFC
        assert_eq!(normalize_ci_from_normalized_cs("\u{0130}"), "i");
        // ı (U+0131) is already NFC
        assert_eq!(normalize_ci_from_normalized_cs("\u{0131}"), "i");
    }

    #[test]
    fn ci_from_cs_i_combining_dot() {
        // "I\u{0307}" NFC-composes to İ (U+0130). CI must map to "i".
        assert_eq!(normalize_ci_from_normalized_cs("\u{0130}"), "i");

        // "ı\u{0307}" stays as-is in NFC. CI must map to "i".
        assert_eq!(normalize_ci_from_normalized_cs("\u{0131}\u{0307}"), "i");
    }

    #[test]
    fn ci_from_cs_armenian_yew() {
        let expected = "\u{0565}\u{0582}";
        for input in [
            "\u{0587}",         // և: Yew
            "\u{0565}\u{0582}", // եւ: default folded form
            "\u{0565}\u{057E}", // եվ: Armenian folded form
            "\u{0535}\u{0552}", // ԵՒ: root uppercase
            "\u{0535}\u{0582}", // Եւ: root titlecase
            "\u{0535}\u{054E}", // ԵՎ: Armenian uppercase
            "\u{0535}\u{057E}", // Եվ: Armenian titlecase
        ] {
            assert_eq!(
                normalize_ci_from_normalized_cs(input),
                expected,
                "input: {input:?}"
            );
        }
    }

    #[test]
    fn ci_from_cs_hfs_plus_georgian_pairs() {
        // The 38 Asomtavruli letters in Apple's table and their modern case partners.
        for offset in 0..38 {
            let expected = String::from(char::from_u32(0x10D0 + offset).unwrap());
            for start in [0x10A0, 0x2D00, 0x1C90, 0x10D0] {
                let cp = start + offset;
                let input = String::from(char::from_u32(cp).unwrap());
                let cs = normalize_cs(&input).unwrap();
                assert_eq!(cs, input, "case-sensitive normalization of U+{cp:04X}");
                assert_eq!(
                    normalize_ci_from_normalized_cs(&cs),
                    expected,
                    "case-insensitive normalization of U+{cp:04X}"
                );
            }
        }
    }

    #[test]
    fn ci_from_cs_georgian_outside_hfs_plus_range() {
        for (input, expected) in [
            ("\u{2CFF}", "\u{2CFF}"),
            ("\u{10C7}", "\u{2D27}"),
            ("\u{2D27}", "\u{2D27}"),
            ("\u{10CD}", "\u{2D2D}"),
            ("\u{2D2D}", "\u{2D2D}"),
        ] {
            assert_eq!(
                normalize_ci_from_normalized_cs(input),
                expected,
                "{input:?}"
            );
        }
    }

    #[test]
    fn ci_from_cs_greek_uppercase() {
        assert_eq!(normalize_ci_from_normalized_cs("\u{0390}"), "\u{03B9}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{03AA}"), "\u{03B9}");
        let cs = normalize_cs("\u{03A5}\u{0344}").unwrap();
        assert_eq!(normalize_ci_from_normalized_cs(&cs), "\u{03C5}");
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{0390}\u{05C7}"),
            "\u{05C7}\u{03B9}"
        );

        for (input, greek_uppercase) in [
            (
                "\u{03AC}\u{03B4}\u{03B9}\u{03BA}\u{03BF}\u{03C2}",
                "\u{0391}\u{0394}\u{0399}\u{039A}\u{039F}\u{03A3}",
            ),
            (
                "\u{039C}\u{03B1}\u{0390}\u{03BF}\u{03C5}",
                "\u{039C}\u{0391}\u{03AA}\u{039F}\u{03A5}",
            ),
            (
                "\u{03AC}\u{03C5}\u{03BB}\u{03BF}\u{03C2}",
                "\u{0391}\u{03AB}\u{039B}\u{039F}\u{03A3}",
            ),
            (
                "\u{1FA0}\u{03B4}\u{03AE}",
                "\u{03A9}\u{0399}\u{0394}\u{0397}",
            ),
            (
                "\u{1FE5}\u{03AE}\u{03BC}\u{03B1}\u{03C4}\u{03B1}",
                "\u{03A1}\u{0397}\u{039C}\u{0391}\u{03A4}\u{0391}",
            ),
            ("\u{03AE}", "\u{0389}"),
        ] {
            assert_eq!(
                normalize_ci_from_normalized_cs(input),
                normalize_ci_from_normalized_cs(greek_uppercase),
                "input: {input:?}, Greek uppercase: {greek_uppercase:?}"
            );
        }
    }

    #[test]
    fn ci_from_cs_soft_dotted_dot_stripped() {
        // Cyrillic і (U+0456) is Soft_Dotted: dot above is stripped.
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{0456}\u{0307}"),
            "\u{0456}"
        );
        // Cyrillic ј (U+0458) is Soft_Dotted: dot above is stripped.
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{0458}\u{0307}"),
            "\u{0458}"
        );
        // Latin į (U+012F) is Soft_Dotted: dot above is stripped.
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{012F}\u{0307}"),
            "\u{012F}"
        );
        // Greek yot (U+03F3) is Soft_Dotted: dot above is stripped.
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{03F3}\u{0307}"),
            "\u{03F3}"
        );
    }

    #[test]
    fn ci_from_cs_removed_greek_above_does_not_block_dot_stripping() {
        let expected = "\u{03F3}\u{0347}\u{0375}";
        for input in [
            "\u{037F}\u{0344}\u{0347}\u{0307}\u{0375}",
            "\u{037F}\u{0347}\u{0307}\u{0375}",
        ] {
            let cs = normalize_cs(input).unwrap();
            assert_eq!(
                normalize_ci_from_normalized_cs(&cs),
                expected,
                "input: {input:?}"
            );
        }
    }

    #[test]
    fn ci_from_cs_non_soft_dotted_dot_preserved() {
        // e is NOT Soft_Dotted: dot above is preserved (and NFC-composes to ė).
        assert_eq!(normalize_ci_from_normalized_cs("e\u{0307}"), "\u{0117}");
    }

    #[test]
    fn ci_from_cs_ypogegrammeni() {
        assert_eq!(normalize_ci_from_normalized_cs("\u{0345}"), "\u{03B9}");

        // Both orderings CS-normalize to "\u{0305}\u{0345}" (overline CCC=230 < ypogegrammeni CCC=240).
        // Ypogegrammeni case-folds to ι (U+03B9).
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{0305}\u{0345}"),
            "\u{0305}\u{03B9}"
        );
    }

    #[test]
    fn ci_from_cs_composed_ypogegrammeni() {
        // U+1FC3 (ᾳ) = η + ypogegrammeni → η + ι after case fold.
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{1FC3}"),
            "\u{03B7}\u{03B9}"
        );
    }

    #[test]
    fn ci_from_cs_final_sigma_with_ypogegrammeni_contexts() {
        for (uppercase, lowercase) in [
            ("\u{0345}\u{03A3}", "\u{0345}\u{03C3}"),
            ("\u{0391}\u{0345}\u{03A3}", "\u{03B1}\u{0345}\u{03C2}"),
            ("\u{0391}\u{03A3}\u{0345}", "\u{03B1}\u{03C2}\u{0345}"),
            (
                "\u{0391}\u{03A3}\u{0345}\u{0391}",
                "\u{03B1}\u{03C3}\u{0345}\u{03B1}",
            ),
        ] {
            let uppercase = normalize_cs(uppercase).unwrap();
            let lowercase = normalize_cs(lowercase).unwrap();
            assert_eq!(
                normalize_ci_from_normalized_cs(&uppercase),
                normalize_ci_from_normalized_cs(&lowercase),
                "uppercase: {uppercase:?}, lowercase: {lowercase:?}"
            );
        }
    }

    #[test]
    fn ci_from_cs_casing_induced_noncanonical_order() {
        // Unicode Standard Table 5-5: U+01F0 LATIN SMALL LETTER J WITH CARON
        // followed by U+0323 COMBINING DOT BELOW.
        let original = normalize_cs("\u{01F0}\u{0323}").unwrap();
        let uppercase = normalize_cs("J\u{030C}\u{0323}").unwrap();
        assert_eq!(original, "\u{01F0}\u{0323}");
        assert_eq!(uppercase, "J\u{0323}\u{030C}");
        assert_eq!(
            normalize_ci_from_normalized_cs(&original),
            normalize_ci_from_normalized_cs(&uppercase)
        );
    }

    #[test]
    fn ci_from_cs_ligature_ffl() {
        // Ligature U+FB04 is preserved by CS normalization, then case-folded to "ffl".
        assert_eq!(normalize_ci_from_normalized_cs("\u{FB04}"), "ffl");
        assert_eq!(normalize_ci_from_normalized_cs("ffl"), "ffl");
        assert_eq!(normalize_ci_from_normalized_cs("FFL"), "ffl");
        assert_eq!(normalize_ci_from_normalized_cs("Ffl"), "ffl");
    }

    #[test]
    fn ci_from_cs_deseret() {
        assert_eq!(normalize_ci_from_normalized_cs("\u{10400}"), "\u{10428}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{10428}"), "\u{10428}");
    }

    #[test]
    fn ci_from_cs_cherokee() {
        // Cherokee case-folds to uppercase to preserve stability across Unicode versions.
        assert_eq!(normalize_ci_from_normalized_cs("\u{13A0}"), "\u{13A0}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{AB70}"), "\u{13A0}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{13F0}"), "\u{13F0}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{13F8}"), "\u{13F0}");
    }

    #[test]
    fn ci_from_cs_ohm_omega() {
        // Ohm sign (U+2126) and Omega (U+03A9) both CS-normalize to Ω (U+03A9).
        assert_eq!(normalize_ci_from_normalized_cs("\u{03A9}"), "\u{03C9}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{03C9}"), "\u{03C9}");
    }

    #[test]
    fn ci_from_cs_angstrom() {
        // Angstrom (U+212B) and Å (U+00C5) both CS-normalize to Å (U+00C5).
        assert_eq!(normalize_ci_from_normalized_cs("\u{00C5}"), "\u{00E5}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{00E5}"), "\u{00E5}");
    }

    #[test]
    fn ci_from_cs_micro_sign() {
        assert_eq!(normalize_ci_from_normalized_cs("\u{00B5}"), "\u{03BC}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{03BC}"), "\u{03BC}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{039C}"), "\u{03BC}");
    }

    #[test]
    fn ci_from_cs_dz_digraph() {
        // U+01F1 DZ, U+01F2 Dz, U+01F3 dz (ligatures) all fold to U+01F3.
        // The ASCII pairs "DZ"/"dz" fold to "dz" instead — they are distinct.
        assert_eq!(normalize_ci_from_normalized_cs("\u{01F1}"), "\u{01F3}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{01F2}"), "\u{01F3}");
        assert_eq!(normalize_ci_from_normalized_cs("\u{01F3}"), "\u{01F3}");
    }

    #[test]
    fn ci_from_cs_sharp_s_variants() {
        // All sharp s and "ss" variants normalize to "ss".
        assert_eq!(normalize_ci_from_normalized_cs("ss"), "ss");
        assert_eq!(normalize_ci_from_normalized_cs("SS"), "ss");
        assert_eq!(normalize_ci_from_normalized_cs("sS"), "ss");
        assert_eq!(normalize_ci_from_normalized_cs("Ss"), "ss");
        assert_eq!(normalize_ci_from_normalized_cs("\u{00DF}"), "ss"); // ß
        assert_eq!(normalize_ci_from_normalized_cs("\u{1E9E}"), "ss"); // ẞ
    }

    #[test]
    fn ci_from_cs_greek_sigma_variants() {
        // All sigma variants normalize to σ (U+03C3).
        assert_eq!(normalize_ci_from_normalized_cs("\u{03A3}"), "\u{03C3}"); // Σ
        assert_eq!(normalize_ci_from_normalized_cs("\u{03C3}"), "\u{03C3}"); // σ
        assert_eq!(normalize_ci_from_normalized_cs("\u{03C2}"), "\u{03C3}"); // ς
        // Lunate sigma ϲ/Ϲ fold to ϲ, not σ.
        assert_eq!(normalize_ci_from_normalized_cs("\u{03F2}"), "\u{03F2}"); // ϲ
        assert_eq!(normalize_ci_from_normalized_cs("\u{03F9}"), "\u{03F2}"); // Ϲ
    }

    #[test]
    fn ci_from_cs_hello() {
        assert_eq!(normalize_ci_from_normalized_cs("Hello.txt"), "hello.txt");
        assert_eq!(normalize_ci_from_normalized_cs("hello.txt"), "hello.txt");
        assert_eq!(normalize_ci_from_normalized_cs("HELLO.TXT"), "hello.txt");
    }

    #[test]
    fn ci_from_cs_nfc_nfd_equivalent() {
        // Both É (U+00C9) and E+\u{0301} CS-normalize to É (U+00C9).
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{00C9}.txt"),
            "\u{00E9}.txt"
        );
    }

    #[test]
    fn ci_from_cs_japanese_unchanged() {
        let result = normalize_ci_from_normalized_cs("日本語.txt");
        assert_eq!(result.as_ref(), "日本語.txt");
        assert!(matches!(result, Cow::Borrowed(_)));
    }

    #[test]
    fn ci_from_cs_idempotent() {
        let first = normalize_ci_from_normalized_cs("Hello.txt");
        let second = normalize_ci_from_normalized_cs(&first);
        assert_eq!(first, second);
        assert!(matches!(second, Cow::Borrowed(_)));
    }

    #[test]
    fn ci_from_cs_already_folded_borrows() {
        let result = normalize_ci_from_normalized_cs("hello.txt");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result.as_ref(), "hello.txt");
    }

    #[test]
    fn normalize_space_vs_nbsp_distinct() {
        // Regular space and non-breaking space produce different normalized forms.
        let space = normalize_cs("a b").unwrap();
        let nbsp = normalize_cs("a\u{00A0}b").unwrap();
        assert_ne!(space, nbsp);
    }

    // --- Zero Width Joiner / Non-Joiner ---

    #[test]
    fn normalize_cs_preserves_zwj() {
        let result = normalize_cs("a\u{200D}b").unwrap();
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "a\u{200D}b");
    }

    #[test]
    fn normalize_cs_preserves_zwnj() {
        let result = normalize_cs("a\u{200C}b").unwrap();
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "a\u{200C}b");
    }

    #[test]
    fn ci_from_cs_removes_zwj() {
        assert_eq!(normalize_ci_from_normalized_cs("a\u{200D}b"), "ab");
    }

    #[test]
    fn ci_from_cs_removes_zwnj() {
        assert_eq!(normalize_ci_from_normalized_cs("a\u{200C}b"), "ab");
    }

    #[test]
    fn ci_from_cs_removes_ignorables_before_dot_stripping() {
        for input in [
            "i\u{200C}\u{0307}",
            "i\u{200D}\u{0307}",
            "i\u{034F}\u{0307}",
        ] {
            assert_eq!(normalize_ci_from_normalized_cs(input), "i", "{input:?}");
        }
    }

    #[test]
    fn ci_from_cs_reorders_marks_after_removing_ignorables() {
        assert_eq!(
            normalize_ci_from_normalized_cs("e\u{0315}\u{034F}\u{0323}"),
            "\u{1EB9}\u{0315}"
        );
        assert_eq!(
            normalize_ci_from_normalized_cs("\u{1FB3}\u{034F}\u{0323}"),
            "α\u{0323}ι"
        );
    }

    #[test]
    fn normalize_cs_trims_default_ignorables_at_edges() {
        for (input, expected) in [
            ("report.\u{200D}\u{200C}", "report"),
            ("report\u{200D}.", "report\u{200D}"),
            ("\u{200D} report", "report"),
            (" \u{200D}report", "report"),
            ("\u{200D}report", "report"),
            (
                " \u{200D}\u{2003}\u{2060}report\u{FE0F}．\u{034F} ",
                "report\u{FE0F}",
            ),
            ("✈\u{FE0F}", "✈\u{FE0F}"),
            ("a.\u{200D} b", "a.\u{200D} b"),
        ] {
            assert_eq!(normalize_cs(input).unwrap(), expected, "{input:?}");
        }
    }
}
