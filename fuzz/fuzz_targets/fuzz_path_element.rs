#![no_main]

use icu_casemap::CaseMapper;
use icu_casemap::TitlecaseMapper;
use icu_casemap::options::LeadingAdjustment;
use icu_casemap::options::TitlecaseOptions;
use icu_casemap::options::TrailingCase;
use icu_locale_core::langid;
use libfuzzer_sys::fuzz_target;
use normalized_path::CaseSensitivity;
use normalized_path::ErrorKind;
use normalized_path::PathElement;
use normalized_path::test_helpers::apple_compatible_from_normalized_cs;
#[cfg(target_vendor = "apple")]
use normalized_path::test_helpers::apple_compatible_from_normalized_cs_fallback;
use normalized_path::test_helpers::case_fold;
use normalized_path::test_helpers::fixup_case_fold;
use normalized_path::test_helpers::is_default_ignorable;
use normalized_path::test_helpers::is_reserved_windows_stem;
use normalized_path::test_helpers::is_whitespace;
use normalized_path::test_helpers::map_fullwidth;
use normalized_path::test_helpers::map_windows_forbidden;
use normalized_path::test_helpers::nfc;
use normalized_path::test_helpers::nfd;
use normalized_path::test_helpers::normalize_ci_from_normalized_cs;
use normalized_path::test_helpers::normalize_cs;
use normalized_path::test_helpers::trim_path_element;
use normalized_path::test_helpers::validate_path_element;
use normalized_path::test_helpers::windows_compatible_from_normalized_cs;
use normalized_path::test_helpers::windows_stem;

/// Reverse of `map_fullwidth`: map ASCII printable characters to their fullwidth equivalents.
fn unmap_fullwidth(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '!'..='~' => char::from_u32(c as u32 + 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn check_icu_casing(input: &str, check: impl Fn(&str, &str)) {
    let cm = CaseMapper::new();
    check("case_fold", &case_fold(input));
    check("fold_turkic", &cm.fold_turkic_string(input));

    let tc = TitlecaseMapper::new();
    // Include root and every locale specially handled by Unicode or ICU casing.
    for langid in [
        langid!("und"),
        langid!("tr"),
        langid!("az"),
        langid!("lt"),
        langid!("el"),
        langid!("nl"),
        langid!("hy"),
    ] {
        check(
            &format!("icu_lowercase_{langid}"),
            &cm.lowercase_to_string(input, &langid),
        );
        check(
            &format!("icu_uppercase_{langid}"),
            &cm.uppercase_to_string(input, &langid),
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
                    &format!("icu_titlecase_{langid}_{trailing_name}_{leading_name}"),
                    &tc.titlecase_segment_to_string(input, &langid, opts),
                );
            }
        }
    }
}

fn fuzz_normalize(data: &[u8], cs: CaseSensitivity) -> Result<PathElement<'_>, ErrorKind> {
    // Construct via from_bytes — rejects invalid UTF-8.
    let pe = match PathElement::from_bytes(data, cs) {
        Ok(pe) => pe,
        Err(err) => {
            #[cfg(target_vendor = "apple")]
            assert_ne!(
                err.kind,
                ErrorKind::GetFileSystemRepresentationError,
                "PathElement construction failed with GetFileSystemRepresentationError\n\
                 data: {data:?}"
            );
            return Err(err.kind);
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
    let cs_normalized =
        normalize_cs(input).expect("accepted input failed case-sensitive normalization");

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

    // Case folding and the fixups must preserve whether a name matches a reserved device.
    let ci_normalized = normalize_ci_from_normalized_cs(normalized);
    let reserved = is_reserved_windows_stem(windows_stem(&ci_normalized));
    let check_reserved_name_mapping = |transformation: &str, name: &str| {
        let cs_name = normalize_cs(name).expect("transformed name must be valid in CS mode");
        if reserved {
            assert!(
                cs_name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic()),
                "reserved name starts with non-ASCII-letter after {transformation}\n\
                 normalized: {normalized:?}\n\
                 transformed: {name:?}"
            );
        }

        let windows_spelling = windows_compatible_from_normalized_cs(&cs_name, None);
        // Use the first character after forbidden-character mapping as the baseline.
        let first_letter_changed =
            cs_name.chars().next().map(map_windows_forbidden) != windows_spelling.chars().next();
        assert_eq!(
            first_letter_changed, reserved,
            "Windows mapping of the first character differs after {transformation}\n\
             normalized: {normalized:?}\n\
             transformed: {name:?}\n\
             Windows spelling: {windows_spelling:?}"
        );
    };
    check_reserved_name_mapping("normalization", normalized);
    check_reserved_name_mapping("nfd", &nfd(normalized));
    check_reserved_name_mapping(
        "nfd(fixup_case_fold(case_fold(nfd(...))))",
        &nfd(&fixup_case_fold(&case_fold(&nfd(normalized)))),
    );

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
    let nfc_input = nfc(input);
    check("nfd", &nfd_input);
    check("nfc", &nfc_input);
    check("map_fullwidth", &map_fullwidth(input));
    check("unmap_fullwidth", &unmap_fullwidth(input));

    // The Windows spelling of the CS form must round-trip to the original normalized value.
    let windows_compatible = windows_compatible_from_normalized_cs(&cs_normalized, None);
    let ci_windows_spelling = normalize_ci_from_normalized_cs(&windows_compatible);
    assert!(
        !is_reserved_windows_stem(windows_stem(&ci_windows_spelling)),
        "Windows spelling matches a DOS device\n\
         original input: {input:?}\n\
         Windows spelling: {windows_compatible:?}"
    );
    check("windows_compatible_from_normalized_cs", &windows_compatible);

    // Applying the Apple mapping to the original spelling must preserve its normalized form.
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
    with_suffix.insert_str(0, "\u{034F} \u{FEFF} \u{200D}");
    with_suffix.push('\u{200D}');
    check("trim_edges_with_leading_bom", &with_suffix);

    if cs == CaseSensitivity::Sensitive {
        assert!(
            normalized
                .chars()
                .filter(|&c| is_default_ignorable(c))
                .eq(trim_path_element(&map_fullwidth(&nfd_input))
                    .chars()
                    .filter(|&c| is_default_ignorable(c))),
            "case-sensitive normalization changed default-ignorables after edge trimming\n\
             input: {input:?}\n\
             normalized: {normalized:?}"
        );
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
        assert!(
            !normalized.contains(is_default_ignorable),
            "case-insensitive normalized form retains default-ignorable characters: {normalized:?}"
        );
        if input.contains(is_default_ignorable) {
            let stripped: String = input
                .chars()
                .filter(|&c| !is_default_ignorable(c))
                .collect();
            check("remove_default_ignorables", &stripped);
        }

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

        assert_eq!(
            windows_compatible_from_normalized_cs(&cs_normalized, Some(normalized)),
            windows_compatible,
            "Windows spelling differs when reusing the CI form\n\
             original input: {input:?}\n\
             cs_normalized:  {cs_normalized:?}\n\
             normalized:     {normalized:?}"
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

        // HFS Plus compares these Asomtavruli letters as Mkhedruli.
        let asomtavruli = '\u{10A0}'..='\u{10C5}';
        if input.contains(|c| asomtavruli.contains(&c)) {
            let mapped: String = input
                .chars()
                .map(|c| {
                    if asomtavruli.contains(&c) {
                        char::from_u32(c as u32 - 0x10A0 + 0x10D0).unwrap()
                    } else {
                        c
                    }
                })
                .collect();
            check("hfs_plus_georgian", &mapped);
        }

        // Casing can move marks across an iota. Apply each operation to the
        // original, NFC, and NFD spellings, skipping duplicates.
        check_icu_casing(input, check);
        if nfd_input != input {
            check_icu_casing(&nfd_input, |name, transformed| {
                check(&format!("{name} on NFD"), transformed);
            });
        }
        if nfc_input != input && nfc_input != nfd_input {
            check_icu_casing(&nfc_input, |name, transformed| {
                check(&format!("{name} on NFC"), transformed);
            });
        }
    }

    let os_compatible = pe.os_compatible();
    #[cfg(target_os = "windows")]
    {
        let absolute = std::path::absolute(os_compatible).unwrap_or_else(|err| {
            panic!("Win32 failed to resolve {os_compatible:?} for input {input:?} ({err})")
        });
        assert_eq!(
            absolute.file_name(),
            Some(std::ffi::OsStr::new(os_compatible)),
            "Win32 changed the OS-compatible filename\n\
             input: {input:?}\n\
             OS-compatible: {os_compatible:?}\n\
             absolute path: {absolute:?}"
        );
    }

    // os_compatible round-trip: new(os_compatible) must produce the same normalized form.
    let pe_rt = PathElement::new(os_compatible, cs)
        .expect("assertion error: new failed on os_compatible output");
    assert_eq!(
        normalized,
        pe_rt.normalized(),
        "os_compatible round-trip mismatch\n\
         input:         {input:?}\n\
         os_compatible: {os_compatible:?}\n\
         normalized:    {normalized:?}\n\
         got:           {:?}",
        pe_rt.normalized()
    );
    Ok(pe)
}

fn fuzz_iota_casing(data: &[u8]) {
    let &[starter, before, iota, after, end] = data else {
        return;
    };
    let starters = ["", "e", "I", "j", "α", "η", "ι", "ᾳ", "ῃ", "ῳ"];
    let marks = [
        "", "\u{0301}", "\u{0305}", "\u{0307}", "\u{0308}", "\u{0315}", "\u{0323}", "\u{034F}",
        "\u{05C7}",
    ];
    let iotas = ["", "ι", "Ι", "ιι", "\u{0345}", "\u{0345}\u{0345}"];
    let ends = ["", "ι", "I", "α", "α\u{0323}"];
    let input = [
        starters[usize::from(starter) % starters.len()],
        marks[usize::from(before) % marks.len()],
        iotas[usize::from(iota) % iotas.len()],
        marks[usize::from(after) % marks.len()],
        ends[usize::from(end) % ends.len()],
    ]
    .concat();
    let _ = fuzz_normalize(input.as_bytes(), CaseSensitivity::Insensitive);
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
    match (
        fuzz_normalize(data, CaseSensitivity::Sensitive),
        fuzz_normalize(data, CaseSensitivity::Insensitive),
    ) {
        (Ok(cs), Ok(ci)) => assert_eq!(
            cs.os_compatible(),
            ci.os_compatible(),
            "OS-compatible spelling differs between case sensitivities for {data:?}"
        ),
        (cs, ci) => assert_eq!(
            cs.err(),
            ci.err(),
            "validation differs between case sensitivities for {data:?}"
        ),
    }
    fuzz_iota_casing(data);
});
