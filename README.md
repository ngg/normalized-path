# normalized-path

[![CI](https://github.com/ngg/normalized-path/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ngg/normalized-path/actions/workflows/ci.yml?query=branch%3Amain)
[![crates.io](https://img.shields.io/crates/v/normalized-path.svg)](https://crates.io/crates/normalized-path)
[![docs.rs](https://docs.rs/normalized-path/badge.svg)](https://docs.rs/normalized-path)

Opinionated cross-platform, optionally case-insensitive path normalization.

See the [API documentation](https://docs.rs/normalized-path) for details and examples.

## Changelog

### 0.3.0 (2026-12-10; MSRV 1.88; Unicode 18.0.0)

* **`normalized()` (CS and CI).** Trim trailing periods (including fullwidth periods) and whitespace in any combination. Also trim Unicode default-ignorables at the start and after trailing periods or whitespace.
* **`normalized()` (CI only).** Remove all remaining default-ignorables, fix combining mark handling around Greek iotas, and match HFS Plus case-insensitive comparison for 38 historical Georgian letter pairs.
* On Windows, `os_compatible()` now checks the CI-normalized form for reserved device names, including `CONIN$` and `CONOUT$`. The check also ignores ASCII spaces immediately before the first period, so `NUL .txt` matches `NUL`.
* `ErrorKind::Empty` replaces `CurrentDirectoryMarker` and `ParentDirectoryMarker` for `.` and `..`. U+FEFF follows the default-ignorable rules, and `ContainsBom` was removed.
* When case sensitivities differ, `PartialOrd::partial_cmp` now panics, as `PartialEq::eq` and `Ord::cmp` already did.

### 0.2.1 (2026-10-22; MSRV 1.88; Unicode 18.0.0)

* Updated to Unicode 18.0.0 (normalization of previously assigned characters is unchanged).

### 0.2.0 (2026-08-16; MSRV 1.85; Unicode 17.0.0)

* **Breaking:** Fixed case-insensitive normalization under Greek and Armenian locale-specific case mappings; affected names now normalize differently.

### 0.1.1 (2026-08-15; MSRV 1.85; Unicode 17.0.0)

* Relaxed ICU4X dependency constraints to allow 2.3.x.

### 0.1.0 (2026-08-13; MSRV 1.85; Unicode 17.0.0)

* First non-0.0.x release.

## License

Licensed under either of

* Apache License, Version 2.0, ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
* MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
