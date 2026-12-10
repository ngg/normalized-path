//! Opinionated cross-platform, optionally case-insensitive path normalization.
//!
//! This crate provides [`PathElementCS`] (case-sensitive), [`PathElementCI`]
//! (case-insensitive), and [`PathElement`] (runtime-selected) -- types that take a
//! raw path element name, validate it, normalize it to a canonical form, and compute
//! an OS-compatible presentation form.
//!
//! # Design goals and non-goals
//!
//! **Goals:**
//!
//! - The normalization procedure is identical on every platform -- the same input
//!   always produces the same normalized bytes regardless of the host OS.
//! - Subject to the non-goals below, case-sensitive normalization produces the
//!   same value for names a supported case-sensitive filesystem treats as
//!   equivalent (e.g. NFC vs NFD on macOS). Case-insensitive normalization
//!   extends this guarantee to case-insensitive filesystems.
//! - The normalized form is always in NFC (Unicode Normalization Form C), the
//!   most widely used and compact canonical form.
//! - Normalization is idempotent: normalizing an already-normalized name always
//!   produces the same name unchanged.
//! - The OS-compatible form of a name, when normalized again, produces the same
//!   normalized value as the original input (round-trip stability).
//! - Subject to OS restrictions that this crate does not handle (see the non-goals
//!   below), every valid name is representable on every supported OS.  Characters
//!   that Windows would reject or silently alter are mapped to visually similar safe
//!   alternatives.
//! - In case-insensitive mode, names differing only in case normalize identically,
//!   including edge cases from Armenian, Azerbaijani, Dutch, Greek, Lithuanian, and
//!   Turkish casing rules (see [Normalization pipeline](#normalization-pipeline)).
//!
//! **Non-goals:**
//!
//! - Both modes require valid UTF-8 and apply the same
//!   [filename validation rules](#normalization-pipeline). These rules exclude
//!   some names that a particular OS accepts.
//! - A name taken directly from the OS may produce a different OS-compatible form
//!   after normalization.  For example, a file named `" hello.txt"` (leading space)
//!   will have the space trimmed, so its OS-compatible form is `"hello.txt"`.
//! - The target filesystem can reject the OS-compatible form. For example,
//!   Linux preserves `:` in `a:b`, which exFAT rejects. A name may also
//!   exceed the OS's path element length limit, or on Apple
//!   platforms the filesystem may require names in Unicode Stream-Safe Text Format
//!   which the OS-compatible form does not enforce.
//! - Windows 8.3 short file names (e.g. `PROGRA~1`) are not handled.
//! - In both case-sensitivity modes, the equivalence guarantee excludes filename
//!   matches that depend on Unicode compatibility normalization (NFKC or NFKD).
//!   For example, `①.txt` and `1.txt` have different normalized forms. `OpenZFS`
//!   datasets with `normalization=formKC` or `normalization=formKD` use
//!   compatibility normalization for filename lookup.
//! - Visually similar names can have different normalized forms. For example, a
//!   regular space (U+0020) and a non-breaking space (U+00A0) differ when they
//!   occur inside a name. The case-sensitive normalized form preserves the
//!   ligature `ﬁ` (U+FB01). In case-insensitive mode, case folding expands it to `fi`.
//! - Fullwidth and ASCII variants of the same character (e.g. `Ａ` vs `A`) are
//!   deliberately normalized to the same form.  Users who need to distinguish
//!   them cannot use this crate.
//! - In case-insensitive mode, Turkish İ (U+0130), dotless ı (U+0131), and
//!   ASCII I/i are all deliberately normalized to the same form.  Users who
//!   need to distinguish them cannot use case-insensitive mode.
//! - In case-insensitive mode, Armenian U+0587 (և), the letter Yew, is deliberately
//!   normalized to the same form as both U+0565 (ե) followed by U+0582 (ւ) and
//!   U+0565 (ե) followed by U+057E (վ).
//! - In case-insensitive mode, the Greek diacritics and dialytika distinctions
//!   listed under **Greek mark removal** are deliberately discarded.  Users who
//!   need to preserve those distinctions cannot use case-insensitive mode.
//! - Invalid UTF-8 byte sequences in `from_bytes`/`from_os_str` are rejected.
//! - Names containing unassigned Unicode code points are rejected.  This makes it
//!   much more likely that normalization results for accepted names remain stable
//!   when upgrading to a future Unicode version (see [Unicode version](#unicode-version)).
//! - Path separators and multi-component paths are not handled.  This crate
//!   operates on a single path element (one name between separators).  Support
//!   for full paths may be added in a future version.
//! - Android versions before 6 (API level 23) are not supported.  Earlier
//!   versions used Java Modified UTF-8 for filesystem paths, encoding
//!   supplementary characters as CESU-8 surrogate pairs.
//!
//! # Normalization pipeline
//!
//! Every path element name goes through the following steps during construction:
//!
//! 0. **UTF-8 validation** (only for `from_bytes`/`from_os_str`) --
//!    the input must be valid UTF-8; invalid byte sequences are rejected with
//!    [`ErrorKind::InvalidUtf8`].
//!
//! 1. **NFD decomposition** -- canonical decomposition to reorder combining marks.
//!    This is needed because macOS stores filenames in a form close to NFD, so an
//!    NFD input and an NFC input must produce the same result.  Decomposing first
//!    ensures combining marks are in canonical order before subsequent steps.
//!
//! 2. **Fullwidth-to-ASCII mapping** -- maps fullwidth forms (U+FF01--U+FF5E) to their
//!    ASCII equivalents (U+0021--U+007E).  The Windows OS-compatibility step (see below)
//!    maps certain ASCII characters to fullwidth to avoid Windows restrictions.  This
//!    step ensures that the OS-compatible form normalizes back to the same value.
//!
//! 3. **Edge trimming** -- strip leading non-control Unicode `White_Space`
//!    and assigned default-ignorable characters.
//!    In the trailing run of ASCII periods, non-control whitespace, and
//!    assigned default-ignorable characters, trim from the first period or
//!    whitespace onward. For example, `"report.\u{200D}"` becomes
//!    `"report"`, and `"report\u{200D}."` becomes `"report\u{200D}"` in the
//!    case-sensitive form.
//!
//! 4. **Validation** -- rejects names that are empty after trimming (including
//!    `.`, `..`, and names made entirely of assigned default-ignorable
//!    characters). It also rejects names containing `/`, null bytes (`\0`),
//!    Unicode `Control` characters, or unassigned Unicode characters.
//!    Control characters are invisible and can break terminals and tools. Some
//!    OSes reject or silently drop them. Unassigned characters are rejected to
//!    ensure normalization stability across Unicode versions (see [Unicode
//!    version](#unicode-version)).
//!
//! 5. **NFC composition** -- canonical composition to produce the compact, standard form.
//!
//! In **case-insensitive** mode, additional steps are applied after the above:
//!
//! 6. **NFD decomposition** -- canonically decompose the case-sensitive normalized form.
//!
//! 7. **Default-ignorable removal** -- remove characters with the Unicode
//!    `Default_Ignorable_Code_Point` property. If any were removed, apply NFD
//!    again to reorder newly adjacent combining marks.
//!
//! 8. **Unicode canonical caseless mapping** -- apply locale-independent full
//!    case folding. Unicode canonical caseless matching (Definition D145) uses
//!    `NFD(toCasefold(NFD(X)))`. The previous step leaves the name in NFD. For
//!    Unicode 18.0.0, case folding preserves NFD, so the outer NFD is a no-op.
//!
//! 9. **Greek mark removal and iota reordering** -- remove U+0300, U+0301,
//!    U+0302, U+0303, U+0304, U+0306, U+0308, U+0311, U+0313, U+0314, U+0342,
//!    U+0343, and U+0344 when the nearest preceding starter is a Greek letter
//!    or the mark is in a run containing a spacing iota (U+03B9, ι) and no
//!    other starters.  In each run of iotas and nonstarters (characters with a
//!    nonzero canonical combining class), move the remaining nonstarters before
//!    the iotas.  A Greek letter has the Unicode `Script` property `Greek`
//!    and a `General_Category` in the letter group.
//!
//!    ICU Greek uppercasing removes Greek accent, breathing, and length marks
//!    and may preserve or add dialytika.  It can remove a mark that ends up
//!    on a spacing iota, even if the mark originally followed a non-Greek
//!    letter.  This makes `éι` (`"\u{00E9}\u{03B9}"`) and
//!    `eι` (`"e\u{03B9}"`) normalize identically.
//!
//!    Uppercasing U+0345 COMBINING GREEK YPOGEGRAMMENI produces a spacing
//!    capital iota that a following mark can attach to.
//!    For example, Greek alpha with iota subscript and dot below,
//!    `ᾳ̣` (`"\u{1FB3}\u{0323}"`), and its Greek uppercase spelling
//!    `ΑΙ̣` (`"\u{0391}\u{0399}\u{0323}"`) both normalize to
//!    `α̣ι` (`"\u{03B1}\u{0323}\u{03B9}"`).
//!
//! 10. **Dotless-i mapping** -- map U+0131 (ı) to ASCII i.  `toCasefold()` treats
//!     ı as distinct from i (ı folds to itself), yet `toUppercase(ı)` = I even
//!     without locale tailoring, and I folds back to i, creating a collision.
//!
//! 11. **Soft-dotted dot removal** -- strip U+0307 COMBINING DOT ABOVE after any
//!     `Soft_Dotted` character (e.g. i, j, Cyrillic і/ј), unless an intervening
//!     starter or CCC=230 Above combiner blocks it (matching the Unicode
//!     `After_Soft_Dotted` condition).  Because the Greek marks above are removed
//!     first, such a mark does not block U+0307 removal even when its canonical
//!     combining class is 230 (Above).  Lithuanian lowercasing inserts U+0307
//!     after I/J/Į when more accents are above (e.g.
//!     `lt_lowercase("J\u{0301}")` = `j\u{0307}\u{0301}`), while Lithuanian
//!     upper/titlecase removes U+0307 after soft-dotted characters (e.g.
//!     `lt_uppercase("j\u{0307}")` = `J`).  Stripping U+0307 after soft-dotted
//!     characters ensures stability under both directions.
//!
//! 12. **Armenian Yew mapping** -- map Armenian U+057E (վ) to U+0582 (ւ) when
//!     it immediately follows U+0565 (ե).  Case-folding Armenian U+0587 (և),
//!     the letter Yew, produces U+0565 (ե) followed by U+0582 (ւ).  ICU root
//!     upper/title casing produces `ԵՒ`/`Եւ`, which also fold to that sequence.
//!     ICU Armenian upper/title casing instead produces `ԵՎ`/`Եվ`, which fold
//!     to U+0565 (ե) followed by U+057E (վ).  The contextual replacement makes
//!     all of these forms normalize identically.
//!
//! 13. **HFS Plus Georgian mapping** -- map Nuskhuri U+2D00--U+2D25 to
//!     Mkhedruli U+10D0--U+10F5.  [HFS Plus case-insensitive comparison]
//!     pairs Asomtavruli U+10A0--U+10C5 with that Mkhedruli range.  Unicode
//!     case folding maps those Asomtavruli letters to Nuskhuri.  For example,
//!     `Ⴀ` (`"\u{10A0}"`) and `ⴀ` (`"\u{2D00}"`) both normalize to
//!     `ა` (`"\u{10D0}"`).
//!
//!     [HFS Plus case-insensitive comparison]: https://github.com/apple-oss-distributions/hfs/blob/main/core/UCStringCompareData.h#L200-L237
//!
//! 14. **NFC composition** -- canonical composition to produce the compact, standard form.
//!
//! # OS compatibility mapping
//!
//! Each `PathElementGeneric` also computes an **OS-compatible** form suitable for
//! use as an actual path element name on the host operating system. It is derived
//! from the case-sensitive normalized form, by applying the following additional
//! steps:
//!
//! - **Windows**: map forbidden characters (`< > : " \ | ? *`) to their
//!   fullwidth equivalents. In both modes, check for device names using the
//!   case-insensitive normalized form. Take the part before the first ASCII
//!   period, or the whole name if there is no period, and trim trailing ASCII
//!   spaces from that stem. On an exact match with `CON`, `CONIN$`, `CONOUT$`,
//!   `PRN`, `AUX`, `NUL`, `COM0`--`COM9`, `LPT0`--`LPT9`, or the `COM` and
//!   `LPT` variants with `¹`, `²`, or `³`, map the first letter of the Windows
//!   spelling to fullwidth. Spaces and default-ignorable characters that
//!   survived shared edge trimming stay in the emitted spelling.
//!   See the [Windows naming conventions](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file#naming-conventions).
//! - **Apple platforms**: converted using [`CFStringGetFileSystemRepresentation`](https://developer.apple.com/documentation/corefoundation/cfstringgetfilesystemrepresentation(_:_:_:))
//!   as recommended by Apple's documentation (produces a representation similar to NFD).
//! - **Other platforms**: the OS-compatible form is identical to the case-sensitive
//!   normalized form.
//!
//! # Types
//!
//! The core type is [`PathElementGeneric<'a, S>`], parameterized by a case-sensitivity
//! marker `S`:
//!
//! - [`PathElementCS`] = `PathElementGeneric<'a, CaseSensitive>` -- compile-time
//!   case-sensitive path element.
//! - [`PathElementCI`] = `PathElementGeneric<'a, CaseInsensitive>` -- compile-time
//!   case-insensitive path element.
//! - [`PathElement`] = `PathElementGeneric<'a, CaseSensitivity>` -- runtime-selected
//!   case sensitivity via the [`CaseSensitivity`] enum.
//!
//! Use the typed aliases ([`PathElementCS`], [`PathElementCI`]) when the case sensitivity
//! is known at compile time. These implement [`Hash`](core::hash::Hash), which the
//! runtime-dynamic [`PathElement`] does not (since hashing elements with different
//! sensitivities into the same map would violate hash/eq consistency).
//!
//! The zero-sized marker structs [`CaseSensitive`] and [`CaseInsensitive`] are used as
//! type parameters, while the [`CaseSensitivity`] enum provides the same choice at runtime.
//! All three types implement `Into<CaseSensitivity>`.
//!
//! # Unicode version
//!
//! All Unicode operations (NFC, NFD, case folding, property lookups) use
//! **Unicode 18.0.0**. Updating to a newer Unicode version is not considered a
//! semver-breaking change as long as the normalization pipeline produces identical
//! results for all strings consisting of characters assigned in the previous version.
//! If a new Unicode version were to change normalization results for previously
//! assigned characters, that update would be a semver-breaking change.
//!
//! This is unlikely — though not formally guaranteed — due to the following
//! [Character Encoding Stability Policies](https://www.unicode.org/policies/stability_policy.html):
//! - If a string contains only characters from a given version of Unicode, and it
//!   is put into a normalized form in accordance with that version of Unicode, then
//!   the results will be identical to the results of putting that string into a
//!   normalized form in accordance with any subsequent version of Unicode.
//! - Once a character is assigned, its canonical combining class will not change.
//! - Once a character is encoded, its properties may still be changed, but not in
//!   such a way as to change the fundamental identity of the character.
//! - For each string S containing only assigned characters in a given Unicode
//!   version, `toCasefold(toNFKC(S))` under that version is identical to
//!   `toCasefold(toNFKC(S))` under any later version of Unicode.
//! - The `General_Category` property value `Control` (`Cc`) is immutable:
//!   the set of code points with that value will never change.
//!
//! The last known breaking change relevant to this normalization pipeline was in
//! Unicode 6.3.0, released in 2013: the `General_Category` of U+180E MONGOLIAN
//! VOWEL SEPARATOR changed from `Zs` to `Cf`, and related properties including
//! `Bidi_Class`, `White_Space`, and `Other_Default_Ignorable_Code_Point` were
//! updated accordingly.
//!
//! # `no_std` support
//!
//! This crate supports `no_std` environments. Disable the default `std` feature:
//!
//! ```toml
//! [dependencies]
//! normalized-path = { version = "...", default-features = false }
//! ```
//!
//! The `std` feature enables `from_os_str` constructors and
//! `os_str`/`into_os_str` accessors. The `alloc` crate is always required.
//!
//! # Examples
//!
//! ```
//! # use normalized_path::{PathElementCS, PathElementCI};
//! // NFD input (e + combining acute) composes to NFC (é), whitespace is trimmed
//! let pe = PathElementCS::new("  cafe\u{0301}.txt  ")?;
//! assert_eq!(pe.original(), "  cafe\u{0301}.txt  ");
//! assert_eq!(pe.normalized(), "caf\u{00E9}.txt");
//!
//! // Case-insensitive: German ß case-folds to "ss"
//! let pe = PathElementCI::new("Stra\u{00DF}e.txt")?;
//! assert_eq!(pe.original(), "Stra\u{00DF}e.txt");
//! assert_eq!(pe.normalized(), "strasse.txt");
//! # Ok::<(), normalized_path::Error>(())
//! ```
//!
//! The OS-compatible form adapts names for the host filesystem.  On Windows,
//! forbidden characters and reserved device names are mapped to safe alternatives;
//! on Apple, names are converted to a form close to NFD:
//!
//! ```
//! # use normalized_path::PathElementCS;
//! // A name with a Windows-forbidden character and an accented letter
//! let pe = PathElementCS::new("caf\u{00E9} 10:30")?;
//! assert_eq!(pe.normalized(), "caf\u{00E9} 10:30");
//!
//! #[cfg(target_os = "windows")]
//! assert_eq!(pe.os_compatible(), "caf\u{00E9} 10\u{FF1A}30"); // : → fullwidth ：
//!
//! #[cfg(target_vendor = "apple")]
//! assert_eq!(pe.os_compatible(), "cafe\u{0301} 10:30"); // NFC → NFD
//!
//! #[cfg(not(any(target_os = "windows", target_vendor = "apple")))]
//! assert_eq!(pe.os_compatible(), pe.normalized()); // unchanged
//! # Ok::<(), normalized_path::Error>(())
//! ```
//!
//! Equality is based on the normalized form, so different originals can compare equal:
//!
//! ```
//! # use normalized_path::PathElementCS;
//! // NFD (e + combining acute) and NFC (é) normalize to the same form
//! let a = PathElementCS::new("cafe\u{0301}.txt")?;
//! let b = PathElementCS::new("caf\u{00E9}.txt")?;
//! assert_eq!(a, b);
//! assert_ne!(a.original(), b.original());
//! # Ok::<(), normalized_path::Error>(())
//! ```
//!
//! The typed variants implement [`Hash`](core::hash::Hash), so they work in
//! both hash-based and ordered collections:
//!
//! ```
//! # use std::collections::{BTreeSet, HashSet};
//! # use normalized_path::PathElementCI;
//! // Turkish İ, dotless ı, ASCII I, and ASCII i all normalize to the same CI form
//! let names = ["\u{0130}.txt", "\u{0131}.txt", "I.txt", "i.txt"];
//! let set: HashSet<_> = names.iter().map(|n| PathElementCI::new(*n).unwrap()).collect();
//! assert_eq!(set.len(), 1);
//!
//! let tree: BTreeSet<_> = names.iter().map(|n| PathElementCI::new(*n).unwrap()).collect();
//! assert_eq!(tree.len(), 1);
//! ```
//!
//! The runtime-dynamic [`PathElement`] works in ordered collections too. Use one case
//! sensitivity per collection, including for lookups. Never compare elements with
//! different sensitivities. Equality, ordering operators, [`Ord::cmp`], and
//! [`PartialOrd::partial_cmp`] all panic on a mismatch. When the sensitivity is chosen
//! at runtime, check [`PathElement::case_sensitivity`] before comparing.
//!
//! ```
//! # use std::collections::BTreeSet;
//! # use normalized_path::{PathElement, CaseSensitive, CaseInsensitive};
//! // "ss", "SS", "sS", "Ss", sharp s (ß), capital sharp s (ẞ)
//! let names = ["ss", "SS", "sS", "Ss", "\u{00DF}", "\u{1E9E}"];
//!
//! let cs: BTreeSet<_> = names.iter()
//!     .map(|n| PathElement::new(*n, CaseSensitive).unwrap())
//!     .collect();
//! assert_eq!(cs.len(), 6); // case-sensitive: all distinct
//!
//! let ci: BTreeSet<_> = names.iter()
//!     .map(|n| PathElement::new(*n, CaseInsensitive).unwrap())
//!     .collect();
//! assert_eq!(ci.len(), 1); // case-insensitive: all normalize to "ss"
//! ```

#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(clippy::all, clippy::pedantic)]

#[cfg(all(
    test,
    target_family = "wasm",
    any(target_os = "unknown", target_os = "none")
))]
#[macro_use(test)]
extern crate wasm_bindgen_test;

extern crate alloc;

mod case_sensitivity;
mod error;
mod normalize;
mod os;
mod path_element;
mod unicode;
mod utils;

pub use case_sensitivity::CaseInsensitive;
pub use case_sensitivity::CaseSensitive;
pub use case_sensitivity::CaseSensitivity;
pub use error::Error;
pub use error::ErrorKind;
pub use error::Result;
pub use path_element::PathElement;
pub use path_element::PathElementCI;
pub use path_element::PathElementCS;
pub use path_element::PathElementGeneric;

#[cfg(any(feature = "__test", test))]
pub mod test_helpers {
    pub use crate::error::ResultKind;
    pub use crate::normalize::fixup_case_fold;
    pub use crate::normalize::map_fullwidth;
    pub use crate::normalize::normalize_ci_from_normalized_cs;
    pub use crate::normalize::normalize_cs;
    pub use crate::normalize::trim_path_element;
    pub use crate::normalize::validate_path_element;
    pub use crate::os::apple_compatible_from_normalized_cs;
    pub use crate::os::apple_compatible_from_normalized_cs_fallback;
    pub use crate::os::is_reserved_windows_stem;
    pub use crate::os::map_windows_forbidden;
    pub use crate::os::windows_compatible_from_normalized_cs;
    pub use crate::os::windows_stem;
    pub use crate::unicode::case_fold;
    pub use crate::unicode::is_default_ignorable;
    pub use crate::unicode::is_starter;
    pub use crate::unicode::is_whitespace;
    pub use crate::unicode::nfc;
    pub use crate::unicode::nfd;
}
