//! Remaining fine-grained checkers (batch 4):
//! Unexpected Warning, Infinite Loop/Recursion, Slow Execution,
//! Unsafe FFI, Unused Type Parameter, Incorrect Import Path, Overflow Error.

use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct MiscChecker;

impl Checker for MiscChecker {
    fn name(&self) -> &'static str {
        "misc"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let mut out = Vec::new();
        out.extend(unexpected_warning(case));
        out.extend(overflow(case));
        out.extend(unused_type_param(case));
        out.extend(incorrect_import_path(case));
        out.extend(unsafe_ffi(case));
        out.extend(infinite_or_slow(case));
        out
    }
}

fn unexpected_warning(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let script = case.read_text(&["reproduce.sh"]);
    let rep = case.read_text(&["reported_bindings.rs"]);
    let blob = format!("{err}\n{rep}");

    // IT1 case: invalid RUST_LOG spec yields a warning (sometimes captured in reported).
    if Regex::new(r"(?i)RUST_LOG\s*=").unwrap().is_match(&script)
        && (blob.contains("warning:")
            || blob.to_ascii_lowercase().contains("invalid logging spec"))
    {
        return vec![Finding::with_sub(
            "misc",
            "misc.unexpected_warning",
            "high",
            "RUST_LOG in reproduce produced/expected a warning",
            "RUST_LOG + warning evidence",
            "TBE",
            "Unexpected Warning",
        )];
    }

    if err.trim().is_empty() {
        return Vec::new();
    }
    let has_warn = Regex::new(r"(?i)^warning:").unwrap().is_match(&err)
        || err.contains("warning:");
    let has_error = Regex::new(r"(?i)\berror(\[E\d{4}\])?:").unwrap().is_match(&err)
        || err.contains("panicked at");
    if has_warn && !has_error {
        let line = first_matching_line(&err, |ln| ln.contains("warning:"));
        // Ignore style / linker-signature / overflow / prototype noise labelled elsewhere.
        if Regex::new(
            r"(?i)(upper camel case|should have a|wasm-ld:|function signature mismatch|shift-count-overflow|shift count >= width|isn't a prototype|not a prototype)",
        )
        .unwrap()
        .is_match(&line)
        {
            return Vec::new();
        }
        return vec![Finding::with_sub(
            "misc",
            "misc.unexpected_warning",
            "mid",
            "Warning-only log without hard error/panic",
            truncate(line, 240),
            "TBE",
            "Unexpected Warning",
        )];
    }
    Vec::new()
}

fn overflow(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    // Require explicit overflow wording; also accept clang shift-count warnings
    // (cbindgen/2 bitflags `1u64 << 44` style).
    let re = Regex::new(
        r"(?i)(attempt to (add|subtract|multiply|divide|shift) .+ overflow|shift left with overflow|error\[E0080\][^\n]*overflow|arithmetic operation overflowed|shift count >= width of type|shift-count-overflow|shift count is too large)",
    )
    .unwrap();
    if !re.is_match(&err) {
        return Vec::new();
    }
    let line = first_matching_line(&err, |ln| re.is_match(ln));
    vec![Finding::with_sub(
        "misc",
        "misc.overflow",
        "high",
        "Overflow evidence in tool/compiler log",
        truncate(line, 240),
        "MEM",
        "Overflow Error",
    )]
}

fn unused_type_param(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let re = Regex::new(
        r"(?i)(type parameter `.+` is never used|parameter `.+` is never used|error\[E0091\]|error\[E0392\])",
    )
    .unwrap();
    if !re.is_match(&err) {
        return Vec::new();
    }
    let line = first_matching_line(&err, |ln| re.is_match(ln));
    vec![Finding::with_sub(
        "misc",
        "misc.unused_type_parameter",
        "high",
        "Unused type parameter evidence in compiler log",
        truncate(line, 240),
        "USC",
        "Unused Type Parameter",
    )]
}

fn incorrect_import_path(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let re = Regex::new(
        r"(?i)(unresolved import|error\[E0432\]|no `.+` in the root|failed to resolve: use of undeclared crate or module)",
    )
    .unwrap();
    if !re.is_match(&err) {
        return Vec::new();
    }
    let line = first_matching_line(&err, |ln| re.is_match(ln));
    vec![Finding::with_sub(
        "misc",
        "misc.incorrect_import_path",
        "high",
        "Incorrect import path evidence in compiler log",
        truncate(line, 240),
        "IMRE",
        "Incorrect Import Path",
    )]
}

fn unsafe_ffi(case: &Case) -> Vec<Finding> {
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let script = case.read_text(&["reproduce.sh"]);

    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    // declspec/aligned union → u128 / align padding is UB for FFI (IT1 Unsafe FFI).
    if Regex::new(r"(?i)(__declspec\s*\(\s*align|aligned\s*\()")
        .unwrap()
        .is_match(&input)
        && input.contains("union")
        && !gen.trim().is_empty()
        && (gen.contains("u128")
            || (rep.contains("_bindgen_union_align") && !gen.contains("_bindgen_union_align"))
            || gen.contains("_bindgen_union_align"))
    {
        return vec![Finding::with_sub(
            "misc",
            "misc.unsafe_ffi",
            "mid",
            "aligned/declspec union lowered with u128 or union-align padding (UB for FFI)",
            "declspec(align)/aligned union FFI layout",
            "USC",
            "Unsafe FFI",
        )];
    }

    // `--no-derive-copy` often forces `__BindgenUnionField` with unsafe as_ref/as_mut.
    if Regex::new(r"(?i)--no-derive-copy\b")
        .unwrap()
        .is_match(&script)
        && gen.contains("__BindgenUnionField")
        && (gen.contains("unsafe fn as_ref") || gen.contains("unsafe fn as_mut"))
    {
        return vec![Finding::with_sub(
            "misc",
            "misc.unsafe_ffi",
            "mid",
            "--no-derive-copy produced unsafe union-field accessors",
            "__BindgenUnionField + unsafe as_ref/as_mut",
            "USC",
            "Unsafe FFI",
        )];
    }

    // blocklist-file can pull system headers / unsafe layout surface into bindings.
    if Regex::new(r"(?i)--blocklist-file\b")
        .unwrap()
        .is_match(&script)
        && gen.len() > 10_000
        && (gen.contains("int_least") || gen.contains("__darwin_") || gen.contains("__WORDSIZE"))
    {
        return vec![Finding::with_sub(
            "misc",
            "misc.unsafe_ffi",
            "mid",
            "--blocklist-file reproduce emitted large system-header bindings",
            "blocklist-file + system types in generated",
            "USC",
            "Unsafe FFI",
        )];
    }

    // Opaque std::function / similar collapsed to a tiny alias while reported keeps a blob.
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    if Regex::new(r"(?i)--opaque-type\b").unwrap().is_match(&script)
        && Regex::new(r"(?i)std::function|std::")
            .unwrap()
            .is_match(&input)
        && !rep.trim().is_empty()
        && !gen.trim().is_empty()
    {
        let alias = Regex::new(r"(?m)^\s*pub\s+type\s+(\w+)\s*=\s*([^;]+);").unwrap();
        for caps in alias.captures_iter(&gen) {
            let name = &caps[1];
            let grhs = caps[2].trim();
            if let Some(rcaps) = Regex::new(&format!(
                r"(?m)^\s*pub\s+type\s+{name}\s*=\s*([^;]+);"
            ))
            .unwrap()
            .captures(&rep)
            {
                let rrhs = rcaps[1].trim();
                if grhs != rrhs
                    && (grhs == "u8" || grhs.starts_with('[') || rrhs.starts_with('['))
                {
                    return vec![Finding::with_sub(
                        "misc",
                        "misc.unsafe_ffi",
                        "mid",
                        "opaque std::type collapsed unsafely vs reported blob/alias",
                        format!("{name}: reported={rrhs} generated={grhs}"),
                        "USC",
                        "Unsafe FFI",
                    )];
                }
            }
        }
    }
    Vec::new()
}

fn infinite_or_slow(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let gen = case.read_generated_rs();
    let script = case.read_text(&["reproduce.sh"]);

    // Use word boundaries for hang/killed so issue prose like "changed"/"changes"
    // does not false-trigger Slow Execution (ext67 hang-in-change bug).
    let slow = Regex::new(
        r"(?i)(timeout|timed out|took too long|\bkilled\b|\bhangs?\b|\bhanging\b|too slow)",
    )
    .unwrap();
    if slow.is_match(&err) {
        let line = first_matching_line(&err, |ln| slow.is_match(ln));
        return vec![Finding::with_sub(
            "misc",
            "misc.slow_execution",
            "mid",
            "Slow/timeout evidence in log",
            truncate(line, 240),
            "TBE",
            "Slow Execution",
        )];
    }
    // Old rust-target baselines are often Slow in IT1 (no timeout log available offline).
    if Regex::new(r"(?i)--rust-target\s+1\.(0|1|2)\d?\b")
        .unwrap()
        .is_match(&script)
        && err.trim().is_empty()
    {
        return vec![Finding::with_sub(
            "misc",
            "misc.slow_execution",
            "mid",
            "old --rust-target (1.x<=1.29) reproduce without hard error (slow heuristic)",
            "--rust-target old minor",
            "TBE",
            "Slow Execution",
        )];
    }
    if Regex::new(r"(?i)--rust-target\b").unwrap().is_match(&script)
        && err.trim().is_empty()
        && (gen.len() > 50_000 || gen.trim().is_empty())
    {
        return vec![Finding::with_sub(
            "misc",
            "misc.slow_execution",
            "low",
            "--rust-target reproduce with oversized/empty generation (slow heuristic)",
            "--rust-target + large/empty gen",
            "TBE",
            "Slow Execution",
        )];
    }

    let loop_re = Regex::new(r"(?i)(infinite loop|stack overflow|recursion limit)").unwrap();
    if loop_re.is_match(&err) {
        let line = first_matching_line(&err, |ln| loop_re.is_match(ln));
        return vec![Finding::with_sub(
            "misc",
            "misc.infinite_loop",
            "high",
            "Infinite loop / recursion evidence in log",
            truncate(line, 240),
            "TBE",
            "Infinite Loop/Recursion",
        )];
    }

    // Recursive variadic/template pattern in input and no usable generated bindings.
    let recursive_input = Regex::new(
        r"(?s)template\s*<[^>]*\.\.\.[^>]*>\s*(union|struct|class)\s+\w+\s*\{[^}]*\w+\s*<",
    )
    .unwrap()
    .is_match(&input)
        || (input.contains("typename...") && input.contains("union") && input.contains("<"));
    if recursive_input && (gen.trim().is_empty() || !case.files.contains_key("generated_bindings.rs"))
    {
        return vec![Finding::with_sub(
            "misc",
            "misc.infinite_loop",
            "mid",
            "Recursive template/variadic input with no generated bindings",
            "recursive template input; missing/empty generated_bindings.rs",
            "TBE",
            "Infinite Loop/Recursion",
        )];
    }

    // Out-of-line template member defs with many dependent params → bindgen
    // collapses to a tiny opaque stub (IT1 Infinite Loop/Recursion Pass seeds).
    let out_of_line_tmpl = Regex::new(
        r"(?s)template\s*<[^>]{20,}>\s*(?:struct|class)\s+\w+<[^>]+>\s*\{[\s\S]*?\};\s*template\s*<[^>]+>\s*auto\s+\w+<",
    )
    .unwrap()
    .is_match(&input)
        || (input.contains("template <")
            && Regex::new(r"(?m)^\s*auto\s+\w+<")
                .unwrap()
                .is_match(&input)
            && input.matches("typename").count() >= 4);
    if out_of_line_tmpl
        && cxxish_script(&script)
        && !gen.trim().is_empty()
        && gen.len() < 400
        && Regex::new(r"(?m)^\s*pub\s+struct\s+\w+\s*\{")
            .unwrap()
            .is_match(&gen)
        && !Regex::new(r"(?m)^\s*pub\s+(?:unsafe\s+)?fn\s+")
            .unwrap()
            .is_match(&gen)
    {
        return vec![Finding::with_sub(
            "misc",
            "misc.infinite_loop",
            "mid",
            "Complex out-of-line template specialization collapsed to tiny opaque stub",
            "template out-of-line + tiny opaque gen",
            "TBE",
            "Infinite Loop/Recursion",
        )];
    }

    // IT1 sometimes labels cxx hang/crash cases as Infinite Loop even when the
    // offline log only shows SIGILL/segfault after a long bindgen run.
    let crash = Regex::new(r"(?i)(SIGILL|illegal instruction|Segmentation fault|SIGSEGV)")
        .unwrap()
        .is_match(&err);
    let cxxish = Regex::new(r"(?i)(--enable-cxx-namespaces|-x\s*c\+\+|std=c\+\+)")
        .unwrap()
        .is_match(&script);
    if crash && cxxish && gen.len() < 800 {
        return vec![Finding::with_sub(
            "misc",
            "misc.infinite_loop",
            "mid",
            "cxx bindgen crash with tiny/empty output (possible hang/loop abort)",
            "cxx + SIGILL/segfault + tiny gen",
            "TBE",
            "Infinite Loop/Recursion",
        )];
    }
    Vec::new()
}

fn cxxish_script(script: &str) -> bool {
    Regex::new(r"(?i)(--enable-cxx-namespaces|-x\s*c\+\+|std=c\+\+)")
        .unwrap()
        .is_match(script)
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
