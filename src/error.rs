use alloc::string::String;

/// The kind of error that occurred during path element normalization or validation.
///
/// See [`Error`] for the full error type, which also carries the original input string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// The path element is empty after normalization (including `.` and `..`).
    Empty,

    /// The name contains a forward slash (`/`), which is a path separator.
    ContainsForwardSlash,

    /// The name contains a null byte (`\0`), which all OSes treat as a string
    /// terminator, silently truncating the name.
    ContainsNullByte,

    /// The name contains a character with the Unicode `Control` general category,
    /// excluding null which has its own variant.
    ContainsControlCharacter,

    /// The name contains a BOM (U+FEFF).
    ContainsBom,

    /// The byte input is not valid UTF-8.
    InvalidUtf8,

    /// The name contains a Unicode code point that is not assigned in the
    /// version of Unicode used by this crate.
    ContainsUnassignedChar,

    /// Apple's `CFStringGetFileSystemRepresentation` failed.
    /// This should never occur in practice, since validation runs before this.
    #[cfg(any(target_vendor = "apple", docsrs))]
    #[cfg_attr(docsrs, doc(cfg(target_vendor = "apple")))]
    GetFileSystemRepresentationError,
}

impl core::fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Empty => {
                f.write_str("path element is empty after normalization (including . and ..)")
            }
            Self::ContainsForwardSlash => f.write_str("path element contains a forward slash"),
            Self::ContainsNullByte => f.write_str("path element contains a null byte"),
            Self::ContainsControlCharacter => {
                f.write_str("path element contains a control character")
            }
            Self::ContainsBom => f.write_str("path element contains a BOM"),
            Self::InvalidUtf8 => f.write_str("path element contains invalid UTF-8"),
            Self::ContainsUnassignedChar => {
                f.write_str("path element contains an unassigned character")
            }
            #[cfg(any(target_vendor = "apple", docsrs))]
            Self::GetFileSystemRepresentationError => f.write_str(
                "path element conversion with CFStringGetFileSystemRepresentation failed",
            ),
        }
    }
}

/// An error that occurred during path element normalization or validation.
///
/// Contains the [`ErrorKind`] and the original input string that caused the error.
///
/// ```
/// use normalized_path::{ErrorKind, PathElementCS};
///
/// assert!(PathElementCS::new("hello.txt").is_ok());
///
/// assert_eq!(PathElementCS::new("a/b").unwrap_err().original, "a/b");
///
/// assert_eq!(PathElementCS::new("").unwrap_err().kind, ErrorKind::Empty);
/// assert_eq!(PathElementCS::new(".").unwrap_err().kind, ErrorKind::Empty);
/// assert_eq!(PathElementCS::new("..").unwrap_err().kind, ErrorKind::Empty);
/// assert_eq!(PathElementCS::new("a/b").unwrap_err().kind, ErrorKind::ContainsForwardSlash);
/// assert_eq!(PathElementCS::new("a\0b").unwrap_err().kind, ErrorKind::ContainsNullByte);
/// assert_eq!(PathElementCS::new("a\x01b").unwrap_err().kind, ErrorKind::ContainsControlCharacter);
/// assert_eq!(PathElementCS::new("\u{FEFF}a").unwrap_err().kind, ErrorKind::ContainsBom);
/// assert_eq!(PathElementCS::from_bytes(b"\xff").unwrap_err().kind, ErrorKind::InvalidUtf8);
/// assert_eq!(PathElementCS::new("\u{0378}").unwrap_err().kind, ErrorKind::ContainsUnassignedChar);
/// ```
#[derive(Debug, Clone)]
pub struct Error {
    /// The kind of error.
    pub kind: ErrorKind,
    /// The original input string that caused the error.
    pub original: String,
}

impl Error {
    /// Creates a new [`Error`] from an [`ErrorKind`] and the original input string.
    #[must_use]
    pub fn new(kind: ErrorKind, original: impl Into<String>) -> Self {
        Self {
            kind,
            original: original.into(),
        }
    }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.original.is_empty() {
            write!(f, "{}", self.kind)
        } else {
            write!(f, "{}: {:?}", self.kind, self.original)
        }
    }
}

impl core::error::Error for Error {}

/// A [`Result`](core::result::Result) type alias defaulting to this crate's [`Error`].
pub type Result<T, E = Error> = core::result::Result<T, E>;

/// A [`Result`](core::result::Result) type alias using [`ErrorKind`] directly.
///
/// Used by internal normalization functions that do not have access to the
/// original input string. The [`PathElement`](crate::PathElementGeneric) constructors
/// convert `ResultKind` into [`Result`] by attaching the original.
pub type ResultKind<T> = Result<T, ErrorKind>;

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::ToString;

    use super::Error;
    use super::ErrorKind;

    #[test]
    fn error_kind_display() {
        assert_eq!(
            ErrorKind::Empty.to_string(),
            "path element is empty after normalization (including . and ..)"
        );
        assert_eq!(
            ErrorKind::ContainsForwardSlash.to_string(),
            "path element contains a forward slash"
        );
        assert_eq!(
            ErrorKind::ContainsNullByte.to_string(),
            "path element contains a null byte"
        );
        assert_eq!(
            ErrorKind::ContainsControlCharacter.to_string(),
            "path element contains a control character"
        );
        assert_eq!(
            ErrorKind::ContainsBom.to_string(),
            "path element contains a BOM"
        );
        assert_eq!(
            ErrorKind::InvalidUtf8.to_string(),
            "path element contains invalid UTF-8"
        );
        assert_eq!(
            ErrorKind::ContainsUnassignedChar.to_string(),
            "path element contains an unassigned character"
        );
    }

    #[test]
    fn error_display_with_original() {
        let err = Error::new(ErrorKind::ContainsForwardSlash, "a/b");
        assert_eq!(
            format!("{err}"),
            "path element contains a forward slash: \"a/b\""
        );
    }

    #[test]
    fn error_display_empty_original() {
        let err = Error::new(ErrorKind::Empty, "");
        assert_eq!(
            format!("{err}"),
            "path element is empty after normalization (including . and ..)"
        );
    }

    #[test]
    fn error_debug() {
        let err = Error::new(ErrorKind::Empty, ".");
        let debug = format!("{err:?}");
        assert!(debug.contains("Empty"));
        assert!(debug.contains('.'));
    }

    #[test]
    fn path_element_error_has_original() {
        let err = crate::PathElementCS::new("a/b").unwrap_err();
        assert_eq!(err.kind, ErrorKind::ContainsForwardSlash);
        assert_eq!(err.original, "a/b");
    }

    #[test]
    fn path_element_error_empty() {
        let err = crate::PathElementCS::new("").unwrap_err();
        assert_eq!(err.kind, ErrorKind::Empty);
        assert_eq!(err.original, "");
    }

    #[test]
    fn path_element_error_dot() {
        let err = crate::PathElementCI::new(".").unwrap_err();
        assert_eq!(err.kind, ErrorKind::Empty);
        assert_eq!(err.original, ".");
    }

    #[test]
    fn path_element_error_dotdot() {
        let err = crate::PathElementCS::new("..").unwrap_err();
        assert_eq!(err.kind, ErrorKind::Empty);
        assert_eq!(err.original, "..");
    }

    #[test]
    fn path_element_error_null_byte() {
        let err = crate::PathElementCS::new("a\0b").unwrap_err();
        assert_eq!(err.kind, ErrorKind::ContainsNullByte);
        assert_eq!(err.original, "a\0b");
    }

    #[test]
    fn path_element_error_control_character() {
        let err = crate::PathElementCS::new("a\x01b").unwrap_err();
        assert_eq!(err.kind, ErrorKind::ContainsControlCharacter);
        assert_eq!(err.original, "a\x01b");
    }

    #[test]
    fn path_element_error_bom() {
        let err = crate::PathElementCS::new("\u{FEFF}hello").unwrap_err();
        assert_eq!(err.kind, ErrorKind::ContainsBom);
        assert_eq!(err.original, "\u{FEFF}hello");
    }

    #[test]
    fn path_element_error_whitespace_trimmed_to_empty() {
        let err = crate::PathElementCS::new("   ").unwrap_err();
        assert_eq!(err.kind, ErrorKind::Empty);
        assert_eq!(err.original, "   ");
    }
}
