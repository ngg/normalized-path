use alloc::borrow::Cow;

use icu_casemap::CaseMapper;
use icu_normalizer::ComposingNormalizer;
use icu_normalizer::DecomposingNormalizer;
use icu_properties::CodePointMapData;
use icu_properties::CodePointSetData;
use icu_properties::props::CanonicalCombiningClass;
use icu_properties::props::DefaultIgnorableCodePoint;
use icu_properties::props::GeneralCategory;
use icu_properties::props::GeneralCategoryGroup;
use icu_properties::props::Script;
use icu_properties::props::SoftDotted;
use icu_properties::props::WhiteSpace;

/// NFD normalization (canonical decomposition).
#[must_use]
pub fn nfd(s: &str) -> Cow<'_, str> {
    DecomposingNormalizer::new_nfd().normalize(s)
}

/// NFC normalization (canonical composition).
#[must_use]
pub fn nfc(s: &str) -> Cow<'_, str> {
    ComposingNormalizer::new_nfc().normalize(s)
}

/// Unicode `toCasefold()`.
#[must_use]
pub fn case_fold(s: &str) -> Cow<'_, str> {
    CaseMapper::new().fold_string(s)
}

/// Unicode `White_Space` property check.
#[must_use]
pub fn is_whitespace(c: char) -> bool {
    CodePointSetData::new::<WhiteSpace>().contains(c)
}

/// Whether `c` has the Unicode `Default_Ignorable_Code_Point` property.
///
/// This returns `true` for some unassigned code points, such as U+2065.
#[must_use]
pub fn is_default_ignorable(c: char) -> bool {
    CodePointSetData::new::<DefaultIgnorableCodePoint>().contains(c)
}

/// Whether `c` has Canonical Combining Class 0 (a starter).
///
/// Unassigned code points default to this class.
#[must_use]
pub fn is_starter(c: char) -> bool {
    CodePointMapData::<CanonicalCombiningClass>::new().get(c)
        == CanonicalCombiningClass::NotReordered
}

/// Whether `c` has Canonical Combining Class 230 (Above).
#[must_use]
pub fn is_above(c: char) -> bool {
    CodePointMapData::<CanonicalCombiningClass>::new().get(c) == CanonicalCombiningClass::Above
}

/// Whether `c` has the Unicode `Soft_Dotted` property (e.g. i, j, Cyrillic і, ј).
#[must_use]
pub fn is_soft_dotted(c: char) -> bool {
    CodePointSetData::new::<SoftDotted>().contains(c)
}

/// Whether `c` is a letter in the Greek script.
#[must_use]
pub fn is_greek_letter(c: char) -> bool {
    CodePointMapData::<Script>::new().get(c) == Script::Greek
        && GeneralCategoryGroup::Letter.contains(CodePointMapData::<GeneralCategory>::new().get(c))
}

/// Whether `c` has `GeneralCategory::Control` (Cc).
#[must_use]
pub fn is_control(c: char) -> bool {
    CodePointMapData::<GeneralCategory>::new().get(c) == GeneralCategory::Control
}

/// Whether `c` is an assigned character (not `GeneralCategory::Unassigned`).
#[must_use]
pub fn is_assigned(c: char) -> bool {
    CodePointMapData::<GeneralCategory>::new().get(c) != GeneralCategory::Unassigned
}

#[cfg(test)]
mod tests {
    //! # Unicode upgrade compatibility
    //!
    //! In addition to the stability guarantees documented in the crate-level
    //! "Unicode version" section, check these requirements when upgrading Unicode:
    //!
    //! - `White_Space` membership must not change for previously assigned characters;
    //!   `white_space_exhaustive()` pins the complete set.
    //! - `Default_Ignorable_Code_Point` membership must not change for previously
    //!   assigned characters; `default_ignorable_exhaustive()` pins the complete set.
    //!   Canonical normalization and case folding must preserve which characters
    //!   are default-ignorable for the CI removal step.
    //! - `Soft_Dotted` membership must not change for previously assigned characters;
    //!   `soft_dotted_exhaustive()` pins the complete set.
    //! - The intersection of `Script=Greek` and `General_Category=Letter` must not
    //!   change for previously assigned characters; `greek_letter_exhaustive()` pins
    //!   the complete set.
    //! - Default full case-fold mappings must not change for previously assigned
    //!   characters; `case_fold_exhaustive()` pins every non-identity mapping.
    //! - Case folding an NFD string must produce another NFD string because
    //!   `fixup_case_fold()` consumes that output before final NFC composition;
    //!   `case_fold_preserves_nfd()` exhaustively checks scalar mappings and every
    //!   distinct adjacent-boundary shape.
    //! - Every language handled specially by Unicode or ICU case mapping must be
    //!   exercised by `fuzz_path_element`.  If its casing behavior is not stable
    //!   under normalization, `fixup_case_fold()` must account for it.
    //! - Case folding must remain character-wise so that the scalar mapping test proves
    //!   the result for arbitrary strings; `fuzz_path_element` compares whole-string
    //!   folding with concatenated per-character folding.
    //! - Case folding must keep every `Soft_Dotted` character as exactly one
    //!   `Soft_Dotted` character, as required by `fixup_case_fold()`;
    //!   `case_fold_preserves_soft_dotted()` verifies this invariant.
    //!
    //! `above_exhaustive()` and `control_exhaustive()` also pin the CCC=230 and Cc data
    //! used by the implementation, although their old-character stability is guaranteed
    //! by Unicode.
    //!
    //! Run a sufficiently long `fuzz_path_element` campaign to exercise sequence-dependent
    //! normalization, combining-mark, and casing invariants. Snapshot failures caused only
    //! by newly assigned characters are expected updates; changes for previously assigned
    //! characters mean the Unicode update is incompatible.

    use alloc::borrow::Cow;

    use super::CanonicalCombiningClass;
    use super::CodePointMapData;
    use super::case_fold;
    use super::is_above;
    use super::is_assigned;
    use super::is_control;
    use super::is_default_ignorable;
    use super::is_greek_letter;
    use super::is_soft_dotted;
    use super::is_starter;
    use super::is_whitespace;
    use super::nfc;
    use super::nfd;

    // --- nfd / nfc ---

    #[test]
    fn nfd_decomposes() {
        assert_eq!(nfd("\u{00E9}"), "e\u{0301}");
    }

    #[test]
    fn nfc_composes() {
        assert_eq!(nfc("e\u{0301}"), "\u{00E9}");
    }

    #[test]
    fn nfd_ascii_unchanged() {
        let result = nfd("hello");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "hello");
    }

    #[test]
    fn nfc_ascii_unchanged() {
        let result = nfc("hello");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "hello");
    }

    #[test]
    fn nfd_idempotent() {
        let s = "e\u{0301}\u{00F1}\u{00E9}";
        assert_eq!(nfd(&nfd(s)), nfd(s));
    }

    #[test]
    fn nfc_idempotent() {
        let s = "e\u{0301}\u{00F1}\u{00E9}";
        assert_eq!(nfc(&nfc(s)), nfc(s));
    }

    #[test]
    fn nfd_then_nfc_equals_nfc() {
        let s = "e\u{0301}\u{00F1}\u{00E9}";
        assert_eq!(nfc(&nfd(s)), nfc(s));
    }

    #[test]
    fn nfc_then_nfd_equals_nfd() {
        let s = "e\u{0301}\u{00F1}\u{00E9}";
        assert_eq!(nfd(&nfc(s)), nfd(s));
    }

    // --- case_fold ---

    #[test]
    fn case_fold_ascii_lowercase() {
        assert_eq!(case_fold("HELLO"), "hello");
    }

    #[test]
    fn case_fold_ascii_unchanged() {
        let result = case_fold("hello");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "hello");
    }

    #[test]
    fn case_fold_mixed_case() {
        assert_eq!(case_fold("HeLLo"), "hello");
    }

    #[test]
    fn case_fold_german_eszett() {
        assert_eq!(case_fold("\u{00DF}"), "ss");
    }

    #[test]
    fn case_fold_turkish_dotted_i() {
        let folded = case_fold("\u{0130}");
        assert_eq!(folded, "i\u{0307}");
    }

    #[test]
    fn case_fold_greek_sigma() {
        assert_eq!(case_fold("\u{03A3}"), "\u{03C3}");
        assert_eq!(case_fold("\u{03C2}"), "\u{03C3}");
    }

    #[test]
    fn case_fold_ipa_caseless() {
        // IPA characters are caseless — toCasefold() leaves them unchanged.
        let result = case_fold("\u{0250}\u{026A}\u{0283}"); // ɐ ɪ ʃ
        assert!(matches!(result, Cow::Borrowed(_)));
    }

    #[test]
    fn case_fold_cherokee_folds_to_uppercase() {
        // Cherokee lowercase was added after uppercase, so toCasefold() maps
        // lowercase to uppercase for cross-version stability.
        assert_eq!(case_fold("\u{AB70}"), "\u{13A0}"); // ꭰ → Ꭰ
        assert_eq!(case_fold("\u{13A0}"), "\u{13A0}"); // Ꭰ → Ꭰ (unchanged)
    }

    #[test]
    fn case_fold_exhaustive() {
        // The fuzzer verifies that string folding remains character-wise, which lets this scalar test cover all strings.
        // Complete default full case-folding mappings for Unicode 18.0.0.
        // C and F are the mappings used by toCasefold(); characters without
        // one of those entries map to themselves.
        const CASE_FOLDING: &str = include_str!("CaseFolding.txt");

        assert_eq!(
            CASE_FOLDING.lines().next(),
            Some("# CaseFolding-18.0.0.txt")
        );

        let mut mappings = alloc::collections::BTreeMap::new();
        for (line_index, line) in CASE_FOLDING.lines().enumerate() {
            let data = line.split_once('#').map_or(line, |(data, _)| data).trim();
            if data.is_empty() {
                continue;
            }

            let mut fields = data.split(';').map(str::trim);
            let source = fields
                .next()
                .unwrap_or_else(|| panic!("missing source on line {}", line_index + 1));
            let status = fields
                .next()
                .unwrap_or_else(|| panic!("missing status on line {}", line_index + 1));
            let mapping = fields
                .next()
                .unwrap_or_else(|| panic!("missing mapping on line {}", line_index + 1));
            if !matches!(status, "C" | "F") {
                continue;
            }

            let source = u32::from_str_radix(source, 16)
                .unwrap_or_else(|_| panic!("invalid source on line {}", line_index + 1));
            let source = char::from_u32(source).unwrap_or_else(|| {
                panic!("invalid Unicode scalar source on line {}", line_index + 1)
            });
            let mut mapped = alloc::string::String::new();
            for code_point in mapping.split_ascii_whitespace() {
                let code_point = u32::from_str_radix(code_point, 16)
                    .unwrap_or_else(|_| panic!("invalid mapping on line {}", line_index + 1));
                let character = char::from_u32(code_point).unwrap_or_else(|| {
                    panic!(
                        "invalid Unicode scalar in mapping on line {}",
                        line_index + 1
                    )
                });
                mapped.push(character);
            }

            assert!(
                mappings.insert(source, mapped).is_none(),
                "duplicate case-folding source U+{:04X}",
                source as u32
            );
        }

        for &source in mappings.keys() {
            assert!(
                is_assigned(source),
                "case-folding source U+{:04X} is not assigned",
                source as u32
            );
        }

        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if !is_assigned(c) {
                continue;
            }

            let mut encoded = [0; 4];
            let input: &str = c.encode_utf8(&mut encoded);
            let expected = mappings
                .get(&c)
                .map_or(input, alloc::string::String::as_str);
            let folded = case_fold(input);
            assert_eq!(folded, expected, "unexpected case folding for U+{cp:04X}");
            assert_eq!(
                case_fold(&folded),
                folded,
                "case folding the result for U+{cp:04X} changes it"
            );
        }
    }

    #[test]
    fn case_fold_preserves_nfd() {
        // NFD is a per-scalar decomposition requirement plus a canonical-ordering
        // requirement at adjacent scalar boundaries. Case folding is character-wise,
        // so checking every scalar mapping and every distinct boundary shape proves
        // the property for strings of arbitrary length.
        let canonical_combining_class = CodePointMapData::<CanonicalCombiningClass>::new();
        let mut boundary_shapes = alloc::collections::BTreeMap::new();

        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            let mut encoded = [0; 4];
            let input: &str = c.encode_utf8(&mut encoded);
            if nfd(input) != input {
                continue;
            }

            let folded = case_fold(input);
            assert!(!folded.is_empty(), "U+{cp:04X} folds to an empty string");
            assert_eq!(
                nfd(&folded),
                folded,
                "case folding NFD scalar U+{cp:04X} does not produce NFD"
            );

            let first = folded.chars().next().unwrap();
            let last = folded.chars().next_back().unwrap();
            boundary_shapes
                .entry((
                    canonical_combining_class.get(c),
                    canonical_combining_class.get(first),
                    canonical_combining_class.get(last),
                ))
                .or_insert(c);
        }

        for &left in boundary_shapes.values() {
            for &right in boundary_shapes.values() {
                let mut input = alloc::string::String::from(left);
                input.push(right);
                if nfd(&input) != input {
                    continue;
                }

                let folded = case_fold(&input);
                assert_eq!(
                    nfd(&folded),
                    folded,
                    "case folding NFD boundary U+{:04X} U+{:04X} does not produce NFD",
                    left as u32,
                    right as u32
                );
            }
        }
    }

    #[test]
    fn case_fold_preserves_soft_dotted() {
        // Every Soft_Dotted character must fold to itself or to another
        // Soft_Dotted character. fixup_case_fold relies on this invariant.
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if !is_soft_dotted(c) {
                continue;
            }
            let s = alloc::string::String::from(c);
            let folded = case_fold(&s);
            let folded_chars: alloc::vec::Vec<char> = folded.chars().collect();
            assert_eq!(
                folded_chars.len(),
                1,
                "Soft_Dotted U+{cp:04X} folds to multiple characters: {folded:?}"
            );
            assert!(
                is_soft_dotted(folded_chars[0]),
                "Soft_Dotted U+{cp:04X} folds to U+{:04X} which is not Soft_Dotted",
                folded_chars[0] as u32
            );
        }
    }

    #[test]
    fn default_ignorable_exhaustive() {
        // Unicode 18.0.0, including reserved code points in the property.
        // Source: https://www.unicode.org/Public/18.0.0/ucd/DerivedCoreProperties.txt
        #[rustfmt::skip]
        const DEFAULT_IGNORABLE_RANGES: &[core::ops::RangeInclusive<u32>] = &[
            0x00AD..=0x00AD, 0x034F..=0x034F, 0x061C..=0x061C,
            0x115F..=0x1160, 0x17B4..=0x17B5, 0x180B..=0x180F,
            0x200B..=0x200F, 0x202A..=0x202E, 0x2060..=0x206F,
            0x3164..=0x3164, 0xFE00..=0xFE0F, 0xFEFF..=0xFEFF,
            0xFFA0..=0xFFA0, 0xFFF0..=0xFFF8, 0x1BCA0..=0x1BCA3,
            0x1D173..=0x1D17A, 0xE0000..=0xE0FFF,
        ];
        let expected: alloc::vec::Vec<_> =
            DEFAULT_IGNORABLE_RANGES.iter().cloned().flatten().collect();
        let mut found = alloc::vec::Vec::new();
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if is_default_ignorable(c) {
                found.push(cp);
            }
        }
        assert_eq!(found, expected);
    }

    #[test]
    fn property_checks_exclude_unassigned_code_points() {
        let checks = [
            ("is_whitespace", is_whitespace as fn(char) -> bool),
            ("is_above", is_above),
            ("is_soft_dotted", is_soft_dotted),
            ("is_greek_letter", is_greek_letter),
            ("is_control", is_control),
        ];
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if !is_assigned(c) {
                for (name, check) in checks {
                    assert!(!check(c), "{name} returned true for unassigned U+{cp:04X}");
                }
            }
        }
    }

    #[test]
    fn normalization_and_case_fold_preserve_default_ignorables() {
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if !is_assigned(c) {
                continue;
            }
            let mut encoded = [0; 4];
            let input: &str = c.encode_utf8(&mut encoded);
            let decomposed = nfd(input);
            let ignorable = is_default_ignorable(c);
            if ignorable {
                assert_eq!(
                    decomposed, input,
                    "default-ignorable U+{cp:04X} has a canonical decomposition"
                );
            } else {
                assert!(
                    !decomposed.contains(is_default_ignorable),
                    "canonical decomposition of U+{cp:04X} introduces a default-ignorable character"
                );
            }
            assert!(
                case_fold(input)
                    .chars()
                    .all(|mapped| is_default_ignorable(mapped) == ignorable),
                "case folding U+{cp:04X} changes whether the result is default-ignorable"
            );
        }
    }

    #[test]
    fn greek_letter_exhaustive() {
        // Complete intersection of Script=Greek and General_Category=Letter
        // in Unicode 18.0.0.
        // Sources:
        // https://www.unicode.org/Public/18.0.0/ucd/Scripts.txt
        // https://www.unicode.org/Public/18.0.0/ucd/extracted/DerivedGeneralCategory.txt
        #[rustfmt::skip]
        const GREEK_LETTER_RANGES: &[core::ops::RangeInclusive<u32>] = &[
            0x0370..=0x0373, 0x0376..=0x0377, 0x037A..=0x037D,
            0x037F..=0x037F, 0x0386..=0x0386, 0x0388..=0x038A,
            0x038C..=0x038C, 0x038E..=0x03A1, 0x03A3..=0x03E1,
            0x03F0..=0x03F5, 0x03F7..=0x03FF, 0x1D26..=0x1D2A,
            0x1D5D..=0x1D61, 0x1D66..=0x1D6A, 0x1DBF..=0x1DBF,
            0x1F00..=0x1F15, 0x1F18..=0x1F1D, 0x1F20..=0x1F45,
            0x1F48..=0x1F4D, 0x1F50..=0x1F57, 0x1F59..=0x1F59,
            0x1F5B..=0x1F5B, 0x1F5D..=0x1F5D, 0x1F5F..=0x1F7D,
            0x1F80..=0x1FB4, 0x1FB6..=0x1FBC, 0x1FBE..=0x1FBE,
            0x1FC2..=0x1FC4, 0x1FC6..=0x1FCC, 0x1FD0..=0x1FD3,
            0x1FD6..=0x1FDB, 0x1FE0..=0x1FEC, 0x1FF2..=0x1FF4,
            0x1FF6..=0x1FFC, 0x2126..=0x2126, 0xAB65..=0xAB65,
            0x1DFF3..=0x1DFF4,
        ];

        let mut expected = alloc::vec::Vec::new();
        for range in GREEK_LETTER_RANGES {
            for cp in range.clone() {
                expected.push(cp);
            }
        }

        let mut found = alloc::vec::Vec::new();
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if is_greek_letter(c) {
                found.push(cp);
            }
        }
        assert_eq!(found, expected);
    }

    #[test]
    fn soft_dotted_exhaustive() {
        // Complete list of Soft_Dotted characters in Unicode 18.0.0.
        // Source: https://www.unicode.org/Public/18.0.0/ucd/PropList.txt
        #[rustfmt::skip]
        const SOFT_DOTTED: &[u32] = &[
            0x0069, 0x006A,             // LATIN SMALL LETTER I..J
            0x012F,                     // LATIN SMALL LETTER I WITH OGONEK
            0x0249,                     // LATIN SMALL LETTER J WITH STROKE
            0x0268,                     // LATIN SMALL LETTER I WITH STROKE
            0x029D,                     // LATIN SMALL LETTER J WITH CROSSED-TAIL
            0x02B2,                     // MODIFIER LETTER SMALL J
            0x03F3,                     // GREEK LETTER YOT
            0x0456,                     // CYRILLIC SMALL LETTER BYELORUSSIAN-UKRAINIAN I
            0x0458,                     // CYRILLIC SMALL LETTER JE
            0x1D62,                     // LATIN SUBSCRIPT SMALL LETTER I
            0x1D96,                     // LATIN SMALL LETTER I WITH RETROFLEX HOOK
            0x1DA4,                     // MODIFIER LETTER SMALL I WITH STROKE
            0x1DA8,                     // MODIFIER LETTER SMALL J WITH CROSSED-TAIL
            0x1E2D,                     // LATIN SMALL LETTER I WITH TILDE BELOW
            0x1ECB,                     // LATIN SMALL LETTER I WITH DOT BELOW
            0x2071,                     // SUPERSCRIPT LATIN SMALL LETTER I
            0x2148, 0x2149,             // DOUBLE-STRUCK ITALIC SMALL I..J
            0x2C7C,                     // LATIN SUBSCRIPT SMALL LETTER J
            0x1D422, 0x1D423,           // MATHEMATICAL BOLD SMALL I..J
            0x1D456, 0x1D457,           // MATHEMATICAL ITALIC SMALL I..J
            0x1D48A, 0x1D48B,           // MATHEMATICAL BOLD ITALIC SMALL I..J
            0x1D4BE, 0x1D4BF,           // MATHEMATICAL SCRIPT SMALL I..J
            0x1D4F2, 0x1D4F3,           // MATHEMATICAL BOLD SCRIPT SMALL I..J
            0x1D526, 0x1D527,           // MATHEMATICAL FRAKTUR SMALL I..J
            0x1D55A, 0x1D55B,           // MATHEMATICAL DOUBLE-STRUCK SMALL I..J
            0x1D58E, 0x1D58F,           // MATHEMATICAL BOLD FRAKTUR SMALL I..J
            0x1D5C2, 0x1D5C3,           // MATHEMATICAL SANS-SERIF SMALL I..J
            0x1D5F6, 0x1D5F7,           // MATHEMATICAL SANS-SERIF BOLD SMALL I..J
            0x1D62A, 0x1D62B,           // MATHEMATICAL SANS-SERIF ITALIC SMALL I..J
            0x1D65E, 0x1D65F,           // MATHEMATICAL SANS-SERIF BOLD ITALIC SMALL I..J
            0x1D692, 0x1D693,           // MATHEMATICAL MONOSPACE SMALL I..J
            0x1DF1A,                    // LATIN SMALL LETTER I WITH STROKE AND RETROFLEX HOOK
            0x1DF6F,                    // LATIN SMALL LETTER PHONOTYPIC DIPHTHONG AI
            0x1DF70,                    // LATIN SMALL LETTER I WITH PIGTAIL AT BOTTOM
            0x1DF71,                    // LATIN SMALL LETTER STRETCHED I
            0x1DFD9,                    // MODIFIER LETTER SMALL J WITH STROKE
            0x1E04C, 0x1E04D,           // MODIFIER LETTER CYRILLIC SMALL BYELORUSSIAN-UKRAINIAN I..JE
            0x1E068,                    // CYRILLIC SUBSCRIPT SMALL LETTER BYELORUSSIAN-UKRAINIAN I
        ];
        let mut found = alloc::vec::Vec::new();
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if is_soft_dotted(c) {
                found.push(cp);
            }
        }
        assert_eq!(found, SOFT_DOTTED);
    }

    #[test]
    fn above_exhaustive() {
        // Complete list of CCC=230 (Above) character ranges in Unicode 18.0.0.
        // Source: https://www.unicode.org/Public/18.0.0/ucd/UnicodeData.txt
        #[rustfmt::skip]
        const ABOVE_RANGES: &[core::ops::RangeInclusive<u32>] = &[
            0x0300..=0x0314, 0x033D..=0x0344, 0x0346..=0x0346,
            0x034A..=0x034C, 0x0350..=0x0352, 0x0357..=0x0357,
            0x035B..=0x035B, 0x0363..=0x036F, 0x0483..=0x0487,
            0x0592..=0x0595, 0x0597..=0x0599, 0x059C..=0x05A1,
            0x05A8..=0x05A9, 0x05AB..=0x05AC, 0x05AF..=0x05AF,
            0x05C4..=0x05C4, 0x0610..=0x0617, 0x0653..=0x0654,
            0x0657..=0x065B, 0x065D..=0x065E, 0x06D6..=0x06DC,
            0x06DF..=0x06E2, 0x06E4..=0x06E4, 0x06E7..=0x06E8,
            0x06EB..=0x06EC, 0x0730..=0x0730, 0x0732..=0x0733,
            0x0735..=0x0736, 0x073A..=0x073A, 0x073D..=0x073D,
            0x073F..=0x0741, 0x0743..=0x0743, 0x0745..=0x0745,
            0x0747..=0x0747, 0x0749..=0x074A, 0x07EB..=0x07F1,
            0x07F3..=0x07F3, 0x0816..=0x0819, 0x081B..=0x0823,
            0x0825..=0x0827, 0x0829..=0x082D, 0x0897..=0x0898,
            0x089C..=0x089F, 0x08CA..=0x08CE, 0x08D4..=0x08E1,
            0x08E4..=0x08E5, 0x08E7..=0x08E8, 0x08EA..=0x08EC,
            0x08F3..=0x08F5, 0x08F7..=0x08F8, 0x08FB..=0x08FF,
            0x0951..=0x0951, 0x0953..=0x0954, 0x09FE..=0x09FE,
            0x0F82..=0x0F83, 0x0F86..=0x0F87, 0x135D..=0x135F,
            0x17DD..=0x17DD, 0x193A..=0x193A, 0x1A17..=0x1A17,
            0x1A75..=0x1A7C, 0x1AB0..=0x1AB4, 0x1ABB..=0x1ABC,
            0x1AC1..=0x1AC2, 0x1AC5..=0x1AC9, 0x1ACB..=0x1ADC,
            0x1ADE..=0x1AE5, 0x1AE7..=0x1AEA, 0x1AEC..=0x1AED,
            0x1AF0..=0x1AF0, 0x1B6B..=0x1B6B,
            0x1B6D..=0x1B73, 0x1CD0..=0x1CD2, 0x1CDA..=0x1CDB,
            0x1CE0..=0x1CE0, 0x1CF4..=0x1CF4, 0x1CF8..=0x1CF9,
            0x1DC0..=0x1DC1, 0x1DC3..=0x1DC9, 0x1DCB..=0x1DCC,
            0x1DD1..=0x1DF5, 0x1DFB..=0x1DFB, 0x1DFE..=0x1DFE,
            0x20D0..=0x20D1, 0x20D4..=0x20D7, 0x20DB..=0x20DC,
            0x20E1..=0x20E1, 0x20E7..=0x20E7, 0x20E9..=0x20E9,
            0x20F0..=0x20F0, 0x2CEF..=0x2CF1, 0x2DE0..=0x2DFF,
            0xA66F..=0xA66F, 0xA674..=0xA67D, 0xA69E..=0xA69F,
            0xA6F0..=0xA6F1, 0xA8E0..=0xA8F1, 0xAAB0..=0xAAB0,
            0xAAB2..=0xAAB3, 0xAAB7..=0xAAB8, 0xAABE..=0xAABF,
            0xAAC1..=0xAAC1, 0xFE20..=0xFE26, 0xFE2E..=0xFE2F,
            0x10376..=0x1037A, 0x10A0F..=0x10A0F, 0x10A38..=0x10A38,
            0x10AE5..=0x10AE5, 0x10D24..=0x10D27, 0x10D69..=0x10D6D,
            0x10EAB..=0x10EAC, 0x10ECB..=0x10ECB, 0x10ECE..=0x10ECF,
            0x10EF3..=0x10EF3, 0x10EF5..=0x10EF5, 0x10EF7..=0x10EF9,
            0x10F48..=0x10F4A, 0x10F4C..=0x10F4C,
            0x10F82..=0x10F82, 0x10F84..=0x10F84, 0x11100..=0x11102,
            0x11366..=0x1136C, 0x11370..=0x11374, 0x1145E..=0x1145E,
            0x16B30..=0x16B36, 0x1D185..=0x1D189, 0x1D1AA..=0x1D1AD,
            0x1D242..=0x1D244, 0x1E000..=0x1E006, 0x1E008..=0x1E018,
            0x1E01B..=0x1E021, 0x1E023..=0x1E024, 0x1E026..=0x1E02A,
            0x1E08F..=0x1E08F, 0x1E130..=0x1E136, 0x1E2AE..=0x1E2AE,
            0x1E2EC..=0x1E2EF, 0x1E4EF..=0x1E4EF, 0x1E5EE..=0x1E5EE,
            0x1E6E3..=0x1E6E3, 0x1E6E6..=0x1E6E6, 0x1E6EE..=0x1E6EF,
            0x1E6F5..=0x1E6F5, 0x1E944..=0x1E949,
        ];
        let mut expected = alloc::vec::Vec::new();
        for range in ABOVE_RANGES {
            for cp in range.clone() {
                expected.push(cp);
            }
        }
        let mut found = alloc::vec::Vec::new();
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if is_above(c) {
                found.push(cp);
            }
        }
        assert_eq!(found, expected);
    }

    #[test]
    fn white_space_exhaustive() {
        // Complete list of White_Space characters in Unicode 18.0.0.
        // Source: https://www.unicode.org/Public/18.0.0/ucd/PropList.txt
        #[rustfmt::skip]
        const WHITE_SPACE: &[u32] = &[
            0x0009, 0x000A, 0x000B, 0x000C, 0x000D, // <control-0009>..<control-000D>
            0x0020,                     // SPACE
            0x0085,                     // <control-0085>
            0x00A0,                     // NO-BREAK SPACE
            0x1680,                     // OGHAM SPACE MARK
            0x2000, 0x2001, 0x2002, 0x2003, 0x2004, // EN QUAD..FOUR-PER-EM SPACE
            0x2005, 0x2006, 0x2007, 0x2008, 0x2009, 0x200A, // SIX-PER-EM SPACE..HAIR SPACE
            0x2028,                     // LINE SEPARATOR
            0x2029,                     // PARAGRAPH SEPARATOR
            0x202F,                     // NARROW NO-BREAK SPACE
            0x205F,                     // MEDIUM MATHEMATICAL SPACE
            0x3000,                     // IDEOGRAPHIC SPACE
        ];
        let mut found = alloc::vec::Vec::new();
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if is_whitespace(c) {
                found.push(cp);
            }
        }
        assert_eq!(found, WHITE_SPACE);
    }

    // --- is_whitespace ---

    #[test]
    fn is_whitespace_space() {
        assert!(is_whitespace(' '));
    }

    #[test]
    fn is_whitespace_tab() {
        assert!(is_whitespace('\t'));
    }

    #[test]
    fn is_whitespace_newline() {
        assert!(is_whitespace('\n'));
    }

    #[test]
    fn is_whitespace_ideographic_space() {
        assert!(is_whitespace('\u{3000}'));
    }

    #[test]
    fn is_whitespace_no_break_space() {
        assert!(is_whitespace('\u{00A0}'));
    }

    #[test]
    fn is_whitespace_ascii_letter() {
        assert!(!is_whitespace('a'));
    }

    #[test]
    fn is_whitespace_digit() {
        assert!(!is_whitespace('0'));
    }

    #[test]
    fn is_whitespace_combining_mark() {
        assert!(!is_whitespace('\u{0301}'));
    }

    // --- is_starter ---

    #[test]
    fn is_starter_ascii_letter() {
        assert!(is_starter('a'));
    }

    #[test]
    fn is_starter_digit() {
        assert!(is_starter('0'));
    }

    #[test]
    fn is_starter_space() {
        assert!(is_starter(' '));
    }

    #[test]
    fn is_starter_combining_acute() {
        assert!(!is_starter('\u{0301}'));
    }

    #[test]
    fn is_starter_combining_cedilla() {
        assert!(!is_starter('\u{0327}'));
    }

    #[test]
    fn is_starter_combining_dot_above() {
        assert!(!is_starter('\u{0307}'));
    }

    #[test]
    fn is_starter_cjk() {
        assert!(is_starter('日'));
    }

    // --- is_above ---

    #[test]
    fn is_above_combining_acute() {
        assert!(is_above('\u{0301}')); // CCC=230
    }

    #[test]
    fn is_above_combining_dot_above() {
        assert!(is_above('\u{0307}')); // CCC=230
    }

    #[test]
    fn is_above_combining_cedilla() {
        assert!(!is_above('\u{0327}')); // CCC=202
    }

    #[test]
    fn is_above_ascii_letter() {
        assert!(!is_above('a')); // CCC=0
    }

    // --- is_soft_dotted ---

    #[test]
    fn is_soft_dotted_latin_i() {
        assert!(is_soft_dotted('i'));
    }

    #[test]
    fn is_soft_dotted_latin_j() {
        assert!(is_soft_dotted('j'));
    }

    #[test]
    fn is_soft_dotted_cyrillic_i() {
        assert!(is_soft_dotted('\u{0456}')); // CYRILLIC SMALL LETTER BYELORUSSIAN-UKRAINIAN I
    }

    #[test]
    fn is_soft_dotted_cyrillic_je() {
        assert!(is_soft_dotted('\u{0458}')); // CYRILLIC SMALL LETTER JE
    }

    #[test]
    fn is_soft_dotted_latin_i_ogonek() {
        assert!(is_soft_dotted('\u{012F}')); // LATIN SMALL LETTER I WITH OGONEK
    }

    #[test]
    fn is_soft_dotted_uppercase_i() {
        assert!(!is_soft_dotted('I'));
    }

    #[test]
    fn is_soft_dotted_uppercase_j() {
        assert!(!is_soft_dotted('J'));
    }

    #[test]
    fn is_soft_dotted_math_sans_bold_i() {
        assert!(is_soft_dotted('\u{1D5F6}')); // MATHEMATICAL SANS-SERIF BOLD SMALL I
    }

    #[test]
    fn is_soft_dotted_greek_yot() {
        assert!(is_soft_dotted('\u{03F3}')); // GREEK LETTER YOT
    }

    #[test]
    fn is_soft_dotted_latin_i_stroke() {
        assert!(is_soft_dotted('\u{0268}')); // LATIN SMALL LETTER I WITH STROKE
    }

    #[test]
    fn is_soft_dotted_dotless_i() {
        assert!(!is_soft_dotted('\u{0131}')); // ı is NOT Soft_Dotted
    }

    #[test]
    fn is_soft_dotted_dotless_j() {
        assert!(!is_soft_dotted('\u{0237}')); // ȷ is NOT Soft_Dotted
    }

    // --- is_control ---

    #[test]
    fn is_control_null() {
        assert!(is_control('\0'));
    }

    #[test]
    fn is_control_tab() {
        assert!(is_control('\t'));
    }

    #[test]
    fn is_control_newline() {
        assert!(is_control('\n'));
    }

    #[test]
    fn is_control_del() {
        assert!(is_control('\x7F'));
    }

    #[test]
    fn is_control_c1() {
        assert!(is_control('\u{0085}')); // NEXT LINE (NEL)
        assert!(is_control('\u{009F}')); // last C1 control
    }

    #[test]
    fn is_control_space() {
        assert!(!is_control(' '));
    }

    #[test]
    fn is_control_letter() {
        assert!(!is_control('a'));
    }

    #[test]
    fn is_control_bom() {
        assert!(!is_control('\u{FEFF}'));
    }

    #[test]
    fn control_exhaustive() {
        // Complete list of General_Category=Control (Cc) characters.
        // C0: U+0000..U+001F, DEL: U+007F, C1: U+0080..U+009F
        let expected: alloc::vec::Vec<u32> = (0x0000..=0x001F).chain(0x007F..=0x009F).collect();
        let mut found = alloc::vec::Vec::new();
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if is_control(c) {
                found.push(cp);
            }
        }
        assert_eq!(found, expected);
    }

    // --- is_assigned ---

    #[test]
    fn is_assigned_ascii() {
        assert!(is_assigned('a'));
        assert!(is_assigned('0'));
        assert!(is_assigned(' '));
    }

    #[test]
    fn is_assigned_cjk() {
        assert!(is_assigned('日'));
    }

    #[test]
    fn is_assigned_emoji() {
        assert!(is_assigned('\u{1F600}')); // GRINNING FACE
    }

    #[test]
    fn is_assigned_unassigned() {
        assert!(!is_assigned('\u{0378}')); // unassigned in Greek block
    }

    #[test]
    fn is_assigned_pua() {
        // Private Use Area characters are assigned (General_Category=Private_Use).
        assert!(is_assigned('\u{E000}'));
    }

    #[test]
    fn is_assigned_noncharacter() {
        // Noncharacters are permanently reserved and must not appear in interchange.
        // They have General_Category=Cn (Unassigned) and we treat them as such.
        assert!(!is_assigned('\u{FDD0}'));
        assert!(!is_assigned('\u{FFFE}'));
        assert!(!is_assigned('\u{10FFFF}'));
    }

    #[test]
    fn is_assigned_unicode17_saudi_riyal() {
        assert!(is_assigned('\u{20C1}')); // SAUDI RIYAL SIGN (Unicode 17.0.0)
    }

    #[test]
    fn is_assigned_emoji_boundary() {
        assert!(is_assigned('\u{1FA7C}')); // CRUTCH (Unicode 14.0)
        assert!(!is_assigned('\u{1FA7D}')); // unassigned
        assert!(is_assigned('\u{1FAEA}')); // DISTORTED FACE (Unicode 17.0.0)
        assert!(is_assigned('\u{1FAEB}')); // CRACKING FACE (Unicode 18.0.0)
        assert!(!is_assigned('\u{1FAEC}')); // unassigned
    }

    // --- Non-standard characters (unassigned, PUA, noncharacters) ---

    // U+0378: unassigned in Greek block
    // U+E000: Private Use Area
    // U+FDD0: noncharacter
    // U+FFFE: noncharacter
    // U+FFFF: noncharacter
    // U+10FFFF: noncharacter (last valid code point)

    #[test]
    fn nfd_unassigned_unchanged() {
        let result = nfd("\u{0378}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{0378}");
    }

    #[test]
    fn nfd_pua_unchanged() {
        let result = nfd("\u{E000}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{E000}");
    }

    #[test]
    fn nfd_noncharacter_unchanged() {
        for c in ['\u{FDD0}', '\u{FFFE}', '\u{FFFF}', '\u{10FFFF}'] {
            let s = alloc::string::String::from(c);
            let result = nfd(&s);
            assert!(matches!(result, Cow::Borrowed(_)), "NFD changed {c:?}");
            assert_eq!(result.chars().next(), Some(c));
        }
    }

    #[test]
    fn nfc_unassigned_unchanged() {
        let result = nfc("\u{0378}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{0378}");
    }

    #[test]
    fn nfc_pua_unchanged() {
        let result = nfc("\u{E000}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{E000}");
    }

    #[test]
    fn nfc_noncharacter_unchanged() {
        for c in ['\u{FDD0}', '\u{FFFE}', '\u{FFFF}', '\u{10FFFF}'] {
            let s = alloc::string::String::from(c);
            let result = nfc(&s);
            assert!(matches!(result, Cow::Borrowed(_)), "NFC changed {c:?}");
            assert_eq!(result.chars().next(), Some(c));
        }
    }

    #[test]
    fn case_fold_unassigned_unchanged() {
        let result = case_fold("\u{0378}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{0378}");
    }

    #[test]
    fn case_fold_pua_unchanged() {
        let result = case_fold("\u{E000}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{E000}");
    }

    #[test]
    fn case_fold_noncharacter_unchanged() {
        for c in ['\u{FDD0}', '\u{FFFE}', '\u{FFFF}', '\u{10FFFF}'] {
            let s = alloc::string::String::from(c);
            let result = case_fold(&s);
            assert!(
                matches!(result, Cow::Borrowed(_)),
                "case_fold changed {c:?}"
            );
            assert_eq!(result.chars().next(), Some(c));
        }
    }

    #[test]
    fn is_whitespace_unassigned() {
        assert!(!is_whitespace('\u{0378}'));
    }

    #[test]
    fn is_whitespace_pua() {
        assert!(!is_whitespace('\u{E000}'));
    }

    #[test]
    fn is_whitespace_noncharacter() {
        assert!(!is_whitespace('\u{FDD0}'));
        assert!(!is_whitespace('\u{FFFE}'));
        assert!(!is_whitespace('\u{FFFF}'));
        assert!(!is_whitespace('\u{10FFFF}'));
    }

    #[test]
    fn is_starter_unassigned_exhaustive() {
        for cp in 0..=0x10_FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            if !is_assigned(c) {
                assert!(is_starter(c), "unassigned U+{cp:04X} must be a starter");
            }
        }
    }

    #[test]
    fn is_starter_pua() {
        // PUA code points have CCC=0, so they are starters.
        assert!(is_starter('\u{E000}'));
    }

    #[test]
    fn is_starter_noncharacter() {
        assert!(is_starter('\u{FDD0}'));
        assert!(is_starter('\u{FFFE}'));
        assert!(is_starter('\u{FFFF}'));
        assert!(is_starter('\u{10FFFF}'));
    }

    // --- Supplementary plane characters (outside BMP, above U+FFFF) ---

    // Case folding: Deseret script has upper/lower pairs outside BMP.
    #[test]
    fn case_fold_deseret() {
        // U+10400 DESERET CAPITAL LETTER LONG I → U+10428 DESERET SMALL LETTER LONG I
        assert_eq!(case_fold("\u{10400}"), "\u{10428}");
    }

    // Case folding: Mathematical Alphanumeric Symbols are NOT folded by toCasefold()
    // (they have no CaseFolding.txt mapping). They remain unchanged.
    #[test]
    fn case_fold_mathematical_bold_unchanged() {
        let result = case_fold("\u{1D400}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{1D400}");
    }

    // NFD: CJK Compatibility Ideographs Supplement decompose to unified ideographs.
    #[test]
    fn nfd_cjk_compat_supplement() {
        // U+2F800 CJK COMPATIBILITY IDEOGRAPH-2F800 → U+4E3D
        assert_eq!(nfd("\u{2F800}"), "\u{4E3D}");
    }

    // NFC also decomposes CJK compatibility ideographs (they have canonical decompositions).
    #[test]
    fn nfc_cjk_compat_supplement() {
        assert_eq!(nfc("\u{2F800}"), "\u{4E3D}");
    }

    // NFD: Musical symbols with canonical decompositions.
    #[test]
    fn nfd_musical_symbol() {
        // U+1D15E MUSICAL SYMBOL HALF NOTE → U+1D157 VOID NOTEHEAD + U+1D165 COMBINING STEM
        assert_eq!(nfd("\u{1D15E}"), "\u{1D157}\u{1D165}");
    }

    // NFC does NOT recompose musical symbols: U+1D15E is a composition exclusion.
    #[test]
    fn nfc_musical_symbol_composition_exclusion() {
        // The decomposed form stays decomposed under NFC.
        assert_eq!(nfc("\u{1D157}\u{1D165}"), "\u{1D157}\u{1D165}");
    }

    // Non-starters outside BMP: musical combining marks.
    #[test]
    fn is_starter_musical_combining_stem() {
        // U+1D165 MUSICAL SYMBOL COMBINING STEM (CCC=216)
        assert!(!is_starter('\u{1D165}'));
    }

    #[test]
    fn is_starter_musical_combining_augmentation_dot() {
        // U+1D16D MUSICAL SYMBOL COMBINING AUGMENTATION DOT (CCC=226)
        assert!(!is_starter('\u{1D16D}'));
    }

    // Starters outside BMP: emoji, CJK Extension B, Deseret letters.
    #[test]
    fn is_starter_supplementary() {
        assert!(is_starter('\u{1F600}')); // GRINNING FACE
        assert!(is_starter('\u{20000}')); // CJK UNIFIED IDEOGRAPH-20000
        assert!(is_starter('\u{10400}')); // DESERET CAPITAL LETTER LONG I
    }

    // No whitespace exists outside BMP.
    #[test]
    fn is_whitespace_supplementary() {
        assert!(!is_whitespace('\u{1F600}')); // emoji
        assert!(!is_whitespace('\u{20000}')); // CJK Extension B
        assert!(!is_whitespace('\u{10400}')); // Deseret
    }

    // NFD/NFC: supplementary characters without decompositions are unchanged.
    #[test]
    fn nfd_emoji_unchanged() {
        let result = nfd("\u{1F600}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{1F600}");
    }

    #[test]
    fn nfc_emoji_unchanged() {
        let result = nfc("\u{1F600}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{1F600}");
    }

    // Case fold: supplementary characters without case mappings are unchanged.
    #[test]
    fn case_fold_emoji_unchanged() {
        let result = case_fold("\u{1F600}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{1F600}");
    }

    // --- Characters introduced in Unicode 17.0.0 ---

    // U+20C1 SAUDI RIYAL SIGN
    #[test]
    fn nfd_saudi_riyal_unchanged() {
        let result = nfd("\u{20C1}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{20C1}");
    }

    #[test]
    fn nfc_saudi_riyal_unchanged() {
        let result = nfc("\u{20C1}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{20C1}");
    }

    #[test]
    fn case_fold_saudi_riyal_unchanged() {
        let result = case_fold("\u{20C1}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{20C1}");
    }

    #[test]
    fn is_whitespace_saudi_riyal() {
        assert!(!is_whitespace('\u{20C1}'));
    }

    #[test]
    fn is_starter_saudi_riyal() {
        assert!(is_starter('\u{20C1}'));
    }

    // U+2B96 EQUALS SIGN WITH INFINITY ABOVE
    #[test]
    fn nfd_equals_infinity_unchanged() {
        let result = nfd("\u{2B96}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{2B96}");
    }

    #[test]
    fn case_fold_equals_infinity_unchanged() {
        let result = case_fold("\u{2B96}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{2B96}");
    }

    #[test]
    fn is_starter_equals_infinity() {
        assert!(is_starter('\u{2B96}'));
    }

    // Tolong Siki script (U+11DB0..U+11DEF)
    #[test]
    fn nfd_tolong_siki_unchanged() {
        let result = nfd("\u{11DB0}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{11DB0}");
    }

    #[test]
    fn is_starter_tolong_siki() {
        assert!(is_starter('\u{11DB0}'));
    }

    #[test]
    fn is_whitespace_tolong_siki() {
        assert!(!is_whitespace('\u{11DB0}'));
    }

    // Beria Erfe script (U+16EA0..U+16EDF)
    #[test]
    fn nfd_beria_erfe_unchanged() {
        let result = nfd("\u{16EA0}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{16EA0}");
    }

    #[test]
    fn is_starter_beria_erfe() {
        assert!(is_starter('\u{16EA0}'));
    }

    // CJK Unified Ideographs Extension J (U+323B0..U+3347F)
    #[test]
    fn nfd_cjk_extension_j_unchanged() {
        let result = nfd("\u{323B0}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{323B0}");
    }

    #[test]
    fn nfc_cjk_extension_j_unchanged() {
        let result = nfc("\u{323B0}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{323B0}");
    }

    #[test]
    fn case_fold_cjk_extension_j_unchanged() {
        let result = case_fold("\u{323B0}");
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result, "\u{323B0}");
    }

    #[test]
    fn is_starter_cjk_extension_j() {
        assert!(is_starter('\u{323B0}'));
    }

    // --- Characters introduced in Unicode 18.0.0 ---

    #[test]
    fn nfd_unicode18_combining_marks() {
        // U+1ADE COMBINING GRAVE-DOT (CCC=230) and U+1AEE COMBINING
        // DOUBLE GRAVE ACCENT BELOW (CCC=220) are new in Unicode 18.
        // Check decomposition and ordering against their UnicodeData.txt values.
        let expected = "C\u{0327}\u{1AEE}\u{1ADE}";
        assert_eq!(nfd("\u{00C7}\u{1ADE}\u{1AEE}"), expected);

        let result = nfd(expected);
        assert_eq!(result, expected);
        assert!(matches!(result, Cow::Borrowed(_)));
    }

    #[test]
    fn nfc_unicode18_combining_marks() {
        // Reorder the new CCC=220/230 marks after CEDILLA (CCC=202), then
        // compose C + CEDILLA. Unicode 17 treats both new marks as starters.
        let expected = "\u{00C7}\u{1AEE}\u{1ADE}";
        assert_eq!(nfc("C\u{1ADE}\u{1AEE}\u{0327}"), expected);

        let result = nfc(expected);
        assert_eq!(result, expected);
        assert!(matches!(result, Cow::Borrowed(_)));
    }

    #[test]
    fn is_starter_unicode18() {
        assert!(is_starter('\u{18E00}')); // Jurchen letter, CCC=0
        // This new CCC=220 mark is a nonstarter outside the CCC=230 set
        // pinned by above_exhaustive(). Unicode 17 treats it as a starter.
        assert!(!is_starter('\u{1AEE}'));
    }
}
