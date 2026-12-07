//! Derived Traits Error (DTE) fine-grained checkers:
//! - Missing Derived Trait
//! - Wrong Derived Trait

use regex::Regex;

use super::{first_matching_line, Checker};
use crate::checkers::tbe::collect_derives;
use crate::models::{Case, Finding};

pub struct DteChecker;

impl Checker for DteChecker {
    fn name(&self) -> &'static str {
        "dte"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let mut out = Vec::new();
        out.extend(from_error_log(case));
        out.extend(from_config_and_pairs(case));
        out
    }
}

fn from_error_log(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    if err.trim().is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();

    // Wrong/unsupported derive: trait obligations failing for Hash/Eq/Debug/arrays/etc.
    let wrong = Regex::new(
        r"(?i)(the trait bound `.+`: .+ is not satisfied|error\[E0277\].*(Default|Copy|Clone|Hash|PartialEq|Eq|Debug|Ord|PartialOrd)|error\[E0204\]|the trait `Copy` may not be implemented|`std::default::Default` is not implemented|binary operation `==` cannot be applied)",
    )
    .unwrap();
    if wrong.is_match(&err) {
        let line = first_matching_line(&err, |ln| wrong.is_match(ln));
        out.push(Finding::with_sub(
            "dte",
            "dte.wrong_derived_trait",
            "high",
            "Derived trait obligation failed (likely wrong/unsupported derive)",
            truncate(line, 240),
            "DTE",
            "Wrong Derived Trait",
        ));
    }

    // Lifetime bound missing on generic/objc template params.
    let life = Regex::new(
        r"(?i)(error\[E0310\]|may not live long enough|consider adding an explicit lifetime bound)",
    )
    .unwrap();
    if life.is_match(&err) {
        let line = first_matching_line(&err, |ln| life.is_match(ln));
        out.push(Finding::with_sub(
            "dte",
            "dte.missing_lifetime_bound",
            "high",
            "Missing lifetime bound evidence in compiler log",
            truncate(line, 240),
            "DTE",
            "Missing Lifetime Bound",
        ));
        // IT1 often co-labels these as Missing Derived Traits.
        out.push(Finding::with_sub(
            "dte",
            "dte.missing_derived_trait",
            "mid",
            "Lifetime/generic bound failure co-labelled as missing derived traits",
            truncate(line, 240),
            "DTE",
            "Missing Derived Trait",
        ));
    }

    // Exclude union E0740 (`ManuallyDrop`) — that is Missing Wrapper, not Missing Derived.
    let missing = Regex::new(
        r"(?i)(doesn't implement `Debug`|doesn't implement `Clone`|doesn't implement `PartialEq`|consider adding.*#\[derive)",
    )
    .unwrap();
    if missing.is_match(&err)
        && !err.contains("ManuallyDrop")
        && !out.iter().any(|f| f.sub_cause_hint == "Wrong Derived Trait")
    {
        let line = first_matching_line(&err, |ln| missing.is_match(ln));
        out.push(Finding::with_sub(
            "dte",
            "dte.missing_derived_trait",
            "mid",
            "Missing derived trait evidence in compiler log",
            truncate(line, 240),
            "DTE",
            "Missing Derived Trait",
        ));
    }

    out
}

fn from_config_and_pairs(case: &Case) -> Vec<Finding> {
    let script = case.read_text(&["reproduce.sh"]);
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let mut out = Vec::new();

    // `--no-recursive-allowlist` without derive-tweak flags: nested types/derives drop out.
    // Skip when `--with-derive-*` is present — those are usually Wrong Derived instead.
    if Regex::new(r"(?i)--no-recursive-allowlist\b")
        .unwrap()
        .is_match(&script)
        && !Regex::new(r"(?i)--with-derive-")
            .unwrap()
            .is_match(&script)
    {
        out.push(Finding::with_sub(
            "dte",
            "dte.missing_derived_trait",
            "mid",
            "--no-recursive-allowlist often drops nested types/derives",
            "no-recursive-allowlist",
            "DTE",
            "Missing Derived Trait",
        ));
    }

    // Opaque forward-decl `typedef struct X X` with Copy/Clone on ZST is often Wrong Derived.
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let opaque_fwd = Regex::new(r"typedef\s+struct\s+([A-Za-z_][A-Za-z0-9_]*)\s+([A-Za-z_][A-Za-z0-9_]*)\s*;")
        .unwrap()
        .captures_iter(&input)
        .any(|c| c[1] == c[2]);
    if opaque_fwd && !gen.trim().is_empty() {
        let derives = collect_derives(&gen);
        if derives.values().any(|d| {
            d.split(',').any(|t| t.trim() == "Copy") && d.split(',').any(|t| t.trim() == "Clone")
        }) && gen.contains("_unused: [u8; 0]")
        {
            out.push(Finding::with_sub(
                "dte",
                "dte.wrong_derived_trait",
                "mid",
                "opaque forward-declared struct got Copy/Clone on zero-sized body",
                "typedef struct X X + Copy/Clone ZST",
                "DTE",
                "Wrong Derived Trait",
            ));
        }
    }

    // `--no-derive-copy` / `--no-copy`: Wrong when Copy still present, paired Copy stripped,
    // or no reported baseline (IT1 often labels the flag itself Wrong Derived).
    if Regex::new(r"(?i)(--no-derive-copy|--no-copy\b)")
        .unwrap()
        .is_match(&script)
        && !gen.trim().is_empty()
    {
        let gen_map = collect_derives(&gen);
        let still_has_copy = gen_map
            .values()
            .any(|d| d.split(',').any(|t| t.trim() == "Copy"));
        let mut lost_vs_reported = false;
        if !rep.trim().is_empty() {
            let rep_map = collect_derives(&rep);
            for (name, rder) in &rep_map {
                if rder.split(',').any(|t| t.trim() == "Copy") {
                    let g = gen_map.get(name).map(|s| s.as_str()).unwrap_or("");
                    if !g.split(',').any(|t| t.trim() == "Copy") {
                        lost_vs_reported = true;
                        break;
                    }
                }
            }
        }
        if still_has_copy || lost_vs_reported || rep.trim().is_empty() {
            out.push(Finding::with_sub(
                "dte",
                "dte.wrong_derived_trait",
                "mid",
                "reproduce disables Copy derive (--no-derive-copy/--no-copy)",
                "no-copy / no-derive-copy in reproduce.sh",
                "DTE",
                "Wrong Derived Trait",
            ));
        }
        // Fall through: `--with-derive-*` + `--no-derive-*` may still be Missing Derived.
    }

    // `--with-derive-X` but user types lack X.
    // Alone → Wrong Derived; combined with --no-derive-* → Missing Derived (IT1 split).
    if let Some(trait_name) = requested_derive_trait(&script) {
        if !gen.trim().is_empty() {
            let derives = collect_derives(&gen);
            let mut user: Vec<(String, String)> = derives
                .iter()
                .filter(|(n, _)| {
                    !n.starts_with("__Bindgen")
                        && !n.starts_with("__Incomplete")
                        && !n.contains("bindgen")
                })
                .map(|(n, d)| (n.clone(), d.clone()))
                .collect();
            // Also include pub structs/enums that lack any #[derive] — common under
            // allowlist + with-derive failures.
            for caps in Regex::new(r"(?m)^\s*pub\s+(?:struct|enum|union)\s+([A-Za-z_][A-Za-z0-9_]*)")
                .unwrap()
                .captures_iter(&gen)
            {
                let name = caps[1].to_string();
                if name.starts_with("__Bindgen")
                    || name.starts_with("__Incomplete")
                    || name.contains("bindgen")
                {
                    continue;
                }
                if !user.iter().any(|(n, _)| n == &name) {
                    user.push((name, String::new()));
                }
            }
            if !user.is_empty()
                && user
                    .iter()
                    .all(|(_, d)| !d.split(',').any(|t| t.trim() == trait_name))
            {
                let also_no_derive = Regex::new(r"(?i)(--no-derive-|--no-copy\b)")
                    .unwrap()
                    .is_match(&script);
                if also_no_derive {
                    if !out.iter().any(|f| f.sub_cause_hint == "Missing Derived Trait") {
                        out.push(Finding::with_sub(
                            "dte",
                            "dte.missing_derived_trait",
                            "high",
                            &format!("--with-derive-{trait_name} but user types lack `{trait_name}`"),
                            format!("requested {trait_name} missing on user types"),
                            "DTE",
                            "Missing Derived Trait",
                        ));
                    }
                } else if !out.iter().any(|f| f.sub_cause_hint == "Wrong Derived Trait") {
                    out.push(Finding::with_sub(
                        "dte",
                        "dte.wrong_derived_trait",
                        "mid",
                        &format!("requested derive `{trait_name}` did not apply cleanly"),
                        format!("with-derive-{trait_name} ineffective"),
                        "DTE",
                        "Wrong Derived Trait",
                    ));
                }
                return out;
            }
        }
    }

    // Paired derive diffs when reproduce tweaks derives.
    if !Regex::new(r"(?i)(with-derive-|no-derive-|rustified-enum|impl-debug|impl-partialeq)")
        .unwrap()
        .is_match(&script)
    {
        return out;
    }
    if gen.trim().is_empty() || rep.trim().is_empty() {
        return out;
    }
    let rep_map = collect_derives(&rep);
    let gen_map = collect_derives(&gen);
    for (name, rder) in &rep_map {
        let Some(gder) = gen_map.get(name) else {
            if Regex::new(&format!(r"(?m)^\s*pub\s+(?:struct|enum|union)\s+{name}\b"))
                .unwrap()
                .is_match(&gen)
            {
                out.push(Finding::with_sub(
                    "dte",
                    "dte.missing_derived_trait",
                    "mid",
                    &format!("`{name}` lost derive attributes vs reported"),
                    format!("reported=[{rder}] generated=<none>"),
                    "DTE",
                    "Missing Derived Trait",
                ));
                return out;
            }
            continue;
        };
        if gder == rder {
            continue;
        }
        let rset = split_traits(rder);
        let gset = split_traits(gder);
        let missing: Vec<_> = rset.difference(&gset).cloned().collect();
        let extra: Vec<_> = gset.difference(&rset).cloned().collect();
        if !missing.is_empty() {
            out.push(Finding::with_sub(
                "dte",
                "dte.missing_derived_trait",
                "high",
                &format!("`{name}` missing derives vs reported: {}", missing.join(",")),
                format!("reported=[{rder}] generated=[{gder}]"),
                "DTE",
                "Missing Derived Trait",
            ));
        }
        if !extra.is_empty() {
            // Under with-derive/rustified flags, IT1 usually labels extras as Missing Derived
            // (not Wrong). Without those flags, extras are Wrong Derived.
            if Regex::new(r"(?i)(with-derive-|rustified-enum)")
                .unwrap()
                .is_match(&script)
            {
                if !out.iter().any(|f| f.sub_cause_hint == "Missing Derived Trait") {
                    out.push(Finding::with_sub(
                        "dte",
                        "dte.missing_derived_trait",
                        "mid",
                        &format!("derive set drift for `{name}` under derive/rustified flags"),
                        format!("reported=[{rder}] generated=[{gder}]"),
                        "DTE",
                        "Missing Derived Trait",
                    ));
                }
            } else {
                out.push(Finding::with_sub(
                    "dte",
                    "dte.wrong_derived_trait",
                    "high",
                    &format!("`{name}` has different/extra derives vs reported"),
                    format!("reported=[{rder}] generated=[{gder}]"),
                    "DTE",
                    "Wrong Derived Trait",
                ));
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    out
}

fn split_traits(s: &str) -> std::collections::HashSet<String> {
    s.split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

fn requested_derive_trait(script: &str) -> Option<&'static str> {
    let lower = script.to_ascii_lowercase();
    if lower.contains("--with-derive-hash") {
        Some("Hash")
    } else if lower.contains("--with-derive-partialord") || lower.contains("--with-derive-ord") {
        Some("Ord")
    } else if lower.contains("--with-derive-partialeq") || lower.contains("--with-derive-eq") {
        Some("PartialEq")
    } else if lower.contains("--with-derive-default") {
        Some("Default")
    } else {
        None
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
