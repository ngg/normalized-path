#![no_main]

use icu_casemap::CaseMapper;
use icu_casemap::TitlecaseMapper;
use icu_casemap::options::LeadingAdjustment;
use icu_casemap::options::TitlecaseOptions;
use icu_casemap::options::TrailingCase;
use icu_locale_core::langid;
use libfuzzer_sys::fuzz_target;
use normalized_path::CaseSensitivity;
use normalized_path::PathElement;
use normalized_path::test_helpers::apple_compatible_from_normalized_cs;
#[cfg(target_vendor = "apple")]
use normalized_path::test_helpers::apple_compatible_from_normalized_cs_fallback;
use normalized_path::test_helpers::case_fold;
use normalized_path::test_helpers::fixup_case_fold;
use normalized_path::test_helpers::is_reserved_on_windows;
use normalized_path::test_helpers::is_whitespace;
use normalized_path::test_helpers::map_fullwidth;
use normalized_path::test_helpers::nfc;
use normalized_path::test_helpers::nfd;
use normalized_path::test_helpers::normalize_ci_from_normalized_cs;
use normalized_path::test_helpers::normalize_cs;
use normalized_path::test_helpers::validate_path_element;
use normalized_path::test_helpers::windows_compatible_from_normalized_cs;

/// Reverse of `map_fullwidth`: map ASCII printable characters to their fullwidth equivalents.
fn unmap_fullwidth(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '!'..='~' => char::from_u32(c as u32 + 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn fuzz_normalize(data: &[u8], cs: CaseSensitivity) {
    // Construct via from_bytes — rejects invalid UTF-8.
    let pe = match PathElement::from_bytes(data, cs) {
        Ok(pe) => pe,
        Err(err) => {
            #[cfg(target_vendor = "apple")]
            assert_ne!(
                err.kind,
                normalized_path::ErrorKind::GetFileSystemRepresentationError,
                "PathElement construction failed with GetFileSystemRepresentationError\n\
                 data: {data:?}"
            );
            let _ = err;
            return;
        }
    };
    let input = pe.original();
    let normalized = pe.normalized();

    // If from_bytes succeeded, the data must be valid UTF-8.
    let s = core::str::from_utf8(data).expect("from_bytes succeeded on invalid UTF-8");
    assert_eq!(
        input, s,
        "from_bytes original differs from raw UTF-8 input\n data: {data:?}"
    );

    validate_path_element(input).expect("validate_path_element must accept original");
    validate_path_element(normalized).expect("validate_path_element must accept normalized output");
    validate_path_element(pe.os_compatible())
        .expect("validate_path_element must accept os_compatible output");

    // from_bytes and new must produce the same original.
    let pe_str =
        PathElement::new(s, cs).expect("PathElement::new failed on input that from_bytes accepted");
    assert_eq!(
        input,
        pe_str.original(),
        "new original differs from input\n\
         input: {input:?}"
    );

    // is_normalized and is_os_compatible must agree with value comparison.
    assert_eq!(
        pe.is_normalized(),
        pe.original() == pe.normalized(),
        "is_normalized mismatch\n\
         original:   {:?}\n\
         normalized: {:?}",
        pe.original(),
        pe.normalized()
    );
    assert_eq!(
        pe.is_os_compatible(),
        pe.original() == pe.os_compatible(),
        "is_os_compatible mismatch\n\
         original:      {:?}\n\
         os_compatible: {:?}",
        pe.original(),
        pe.os_compatible()
    );

    // is_reserved_on_windows must be stable under NFD and NFD→casefold→fixup_case_fold→NFD.
    assert_eq!(
        is_reserved_on_windows(normalized),
        is_reserved_on_windows(&nfd(normalized)),
        "is_reserved_on_windows mismatch after nfd\n\
         normalized: {normalized:?}"
    );
    assert_eq!(
        is_reserved_on_windows(normalized),
        is_reserved_on_windows(&nfd(&fixup_case_fold(&case_fold(&nfd(normalized))))),
        "is_reserved_on_windows mismatch after nfd(fixup_case_fold(case_fold(nfd(...))))\n\
         normalized: {normalized:?}"
    );
    if is_reserved_on_windows(normalized) {
        assert!(
            normalized.chars().next().unwrap().is_ascii_alphabetic(),
            "reserved name starts with non-ASCII-letter\n\
             normalized: {normalized:?}"
        );
    }

    let check = |name: &str, transformed: &str| {
        let Ok(pe) = PathElement::new(transformed, cs) else {
            panic!(
                "normalize failed after {name}\n\
                 original input: {input:?}\n\
                 transformed:    {transformed:?}\n\
                 normalized:       {normalized:?}"
            );
        };
        assert_eq!(
            normalized,
            pe.normalized(),
            "normalize mismatch after {name}\n\
             original input: {input:?}\n\
             transformed:    {transformed:?}\n\
             normalized:       {normalized:?}\n\
             got:            {:?}",
            pe.normalized()
        );
    };

    let nfd_input = nfd(input);
    check("nfd", &nfd_input);
    check("nfc", &nfc(input));
    check("map_fullwidth", &map_fullwidth(input));
    check("unmap_fullwidth", &unmap_fullwidth(input));

    // Applying an OS mapping to the original spelling must preserve its normalized form.
    check(
        "windows_compatible_from_normalized_cs",
        &windows_compatible_from_normalized_cs(input),
    );
    check(
        "apple_compatible_from_normalized_cs",
        &apple_compatible_from_normalized_cs(input).unwrap(),
    );
    #[cfg(target_vendor = "apple")]
    check(
        "apple_compatible_from_normalized_cs_fallback",
        &apple_compatible_from_normalized_cs_fallback(input),
    );

    check("trim", input.trim());
    check(
        "trim_periods_and_whitespace",
        input
            .trim_start_matches(is_whitespace)
            .trim_end_matches(|c| matches!(c, '.' | '．') || is_whitespace(c)),
    );

    let suffix_chars = ['.', '．', ' ', '\u{00A0}', '\u{2003}', '\u{3000}'];
    let mut with_suffix = input.to_owned();
    with_suffix.extend(
        data.iter()
            .map(|&byte| suffix_chars[usize::from(byte) % suffix_chars.len()]),
    );
    check("trailing_periods_and_whitespace", &with_suffix);

    if cs == CaseSensitivity::Sensitive {
        let from_normalized = PathElement::new(normalized, cs)
            .expect("assertion error: new failed on case-sensitive normalized output");
        assert_eq!(
            pe.os_compatible(),
            from_normalized.os_compatible(),
            "os_compatible differs after case-sensitive normalization\n\
             input: {input:?}\n\
             normalized: {normalized:?}"
        );
    } else {
        // fixup_case_fold() consumes case-folded NFD directly, so case folding must preserve NFD.
        let folded_nfd_input = case_fold(&nfd_input);
        assert_eq!(
            nfd(&folded_nfd_input),
            folded_nfd_input,
            "case_fold does not preserve NFD\n\
             input:       {input:?}\n\
             nfd input:   {nfd_input:?}\n\
             folded NFD:  {folded_nfd_input:?}"
        );

        // Post-case-fold fixup is only applied in CI mode.
        check("fixup_case_fold", &fixup_case_fold(input));

        // Applying CS normalization first must give the same result in CI.
        let cs_normalized =
            normalize_cs(input).expect("accepted input failed case-sensitive normalization");
        check("normalize_sensitive", &cs_normalized);

        // Compare the standalone CI stage with the constructor.
        let ci_from_cs = normalize_ci_from_normalized_cs(&cs_normalized);
        assert_eq!(
            normalized, ci_from_cs,
            "CI mismatch after normalize_ci_from_normalized_cs\n\
             original input: {input:?}\n\
             cs_normalized:  {cs_normalized:?}\n\
             ci_from_cs:     {ci_from_cs:?}\n\
             normalized:       {normalized:?}"
        );

        // CI-normalized output must already be CS-stable.
        assert_eq!(
            normalized,
            normalize_cs(normalized).unwrap(),
            "normalize_cs(normalize_ci(input)) != normalize_ci(input)\n\
             original input: {input:?}\n\
             normalized:     {normalized:?}"
        );

        check("ascii_lowercase", &input.to_ascii_lowercase());
        check("ascii_uppercase", &input.to_ascii_uppercase());

        // D145 requires NFD before case folding because U+0345 COMBINING GREEK
        // YPOGEGRAMMENI (CCC 240) case-folds to U+03B9 (a starter), changing
        // canonical ordering. Check the NFD form for U+0345 since precomposed
        // characters like U+1FC3 (ᾳ) contain it only after decomposition.
        let case_input = if nfd_input.contains('\u{0345}') {
            &*nfd_input
        } else {
            input
        };
        check("case_fold", &case_fold(case_input));
        let cm = CaseMapper::new();
        check("fold_turkic", &cm.fold_turkic_string(case_input));

        let tc = TitlecaseMapper::new();
        let check_locale = |langid: &icu_locale_core::LanguageIdentifier| {
            let tag = langid.to_string();
            check(
                &format!("icu_lowercase_{tag}"),
                &cm.lowercase_to_string(case_input, langid),
            );
            check(
                &format!("icu_uppercase_{tag}"),
                &cm.uppercase_to_string(case_input, langid),
            );
            for (trailing, trailing_name) in [
                (TrailingCase::Lower, "lower"),
                (TrailingCase::Unchanged, "unchanged"),
            ] {
                for (leading, leading_name) in [
                    (LeadingAdjustment::Auto, "auto"),
                    (LeadingAdjustment::None, "none"),
                    (LeadingAdjustment::ToCased, "cased"),
                ] {
                    let mut opts = TitlecaseOptions::default();
                    opts.trailing_case = Some(trailing);
                    opts.leading_adjustment = Some(leading);
                    check(
                        &format!("icu_titlecase_{tag}_{trailing_name}_{leading_name}"),
                        &tc.titlecase_segment_to_string(case_input, langid, opts),
                    );
                }
            }
        };
        check_locale(&langid!("und"));
        // Languages handled specially by Unicode or ICU case mapping. Each must
        // be fuzzed, and fixup_case_fold() must account for casing behavior that
        // is not stable under normalization.
        check_locale(&langid!("tr"));
        check_locale(&langid!("az"));
        check_locale(&langid!("lt"));
        check_locale(&langid!("el"));
        check_locale(&langid!("nl"));
        check_locale(&langid!("hy"));
    }

    // os_compatible round-trip: new(os_compatible) must produce the same normalized form.
    let pe_rt = PathElement::new(pe.os_compatible(), cs)
        .expect("assertion error: new failed on os_compatible output");
    assert_eq!(
        normalized,
        pe_rt.normalized(),
        "os_compatible round-trip mismatch\n\
         input:         {input:?}\n\
         os_compatible: {:?}\n\
         normalized:    {normalized:?}\n\
         got:           {:?}",
        pe.os_compatible(),
        pe_rt.normalized()
    );
}

fuzz_target!(|data: &[u8]| {
    if data.len() > 255 {
        return;
    }
    if let Ok(s) = core::str::from_utf8(data) {
        // case_fold_exhaustive() pins every scalar mapping; this verifies that they still compose character-wise.
        let mut folded_by_character = String::with_capacity(s.len());
        for c in s.chars() {
            let mut encoded = [0; 4];
            folded_by_character.push_str(&case_fold(c.encode_utf8(&mut encoded)));
        }
        let folded = case_fold(s);
        assert_eq!(
            folded, folded_by_character,
            "case_fold is not character-wise\n\
             input: {s:?}"
        );

        #[cfg(target_vendor = "apple")]
        if !s.contains('\0') {
            assert!(
                apple_compatible_from_normalized_cs(s).is_ok(),
                "apple_compatible_from_normalized_cs failed\n\
                 input: {s:?}"
            );
        }
    }
    fuzz_normalize(data, CaseSensitivity::Sensitive);
    fuzz_normalize(data, CaseSensitivity::Insensitive);
});
