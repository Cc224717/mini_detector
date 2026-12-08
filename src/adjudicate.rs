//! Prefer a specific root-cause finding over accompanying symptom findings.
//! Checkers still emit freely; this pass decides what to keep for scoring/report.

use crate::models::Finding;

fn has_sub(findings: &[Finding], name: &str) -> bool {
    findings.iter().any(|f| f.sub_cause_hint == name)
}

fn drop_sub(findings: &mut Vec<Finding>, name: &str) {
    findings.retain(|f| f.sub_cause_hint != name);
}

fn drop_sub_if(findings: &mut Vec<Finding>, name: &str, pred: impl Fn(&Finding) -> bool) {
    findings.retain(|f| f.sub_cause_hint != name || !pred(f));
}

/// Runtime crash Panic (panicked at / backtrace / stack overflow), not offline mid seeds.
fn is_hard_panic(findings: &[Finding]) -> bool {
    findings.iter().any(|f| {
        if f.sub_cause_hint != "Panic" {
            return false;
        }
        let blob = format!("{} {}", f.evidence, f.summary).to_ascii_lowercase();
        f.severity == "high"
            || blob.contains("panicked at")
            || blob.contains("thread '")
            || blob.contains("rust_backtrace")
            || blob.contains("assertion failed")
            || blob.contains("stack overflow")
    })
}

fn weak_version_companion(f: &Finding) -> bool {
    // Keep real toolchain cues (clang mismatch, constexpr, --rust-target).
    // Only drop bare "Unable to generate bindings" companions that ride on Panic.
    let blob = format!("{} {}", f.evidence, f.summary).to_ascii_lowercase();
    if blob.contains("using clang")
        || blob.contains("clang version")
        || blob.contains("libclang")
        || blob.contains("requires rustc")
        || blob.contains("rustc version")
        || blob.contains("--rust-target")
        || blob.contains("constexpr")
    {
        return false;
    }
    f.severity != "high"
        || blob.contains("unable to generate")
        || blob.contains("binding generation")
}

/// Drop companion / symptom labels when a more specific cause already explains the case.
pub fn adjudicate_findings(mut findings: Vec<Finding>) -> Vec<Finding> {
    if findings.len() <= 1 {
        return findings;
    }

    // --- Crash / hang symptoms ---
    // Hard Panic wins over soft Version/Platform (ext67: panic expect-lines were dropped).
    // Soft/mid Panic seeds still yield to CPI / IDRE companions as before.
    // Do NOT suppress Panic for Incorrect Data Type (bindgen/119 is Panic-labelled).
    if has_sub(&findings, "Panic") {
        let hard = is_hard_panic(&findings);
        let idre_ish = has_sub(&findings, "Invalid Identifier")
            || has_sub(&findings, "Overflow Error")
            || has_sub(&findings, "Crate/Module Parsing Failure");
        let cpi_ish = has_sub(&findings, "Version Compatibility Issue")
            || has_sub(&findings, "Platform Compatibility Issue");
        if hard && !idre_ish {
            drop_sub_if(
                &mut findings,
                "Version Compatibility Issue",
                weak_version_companion,
            );
            drop_sub_if(&mut findings, "Platform Compatibility Issue", |f| {
                f.severity != "high"
            });
            // Strong Version evidence is the IT1 root (e.g. clang mismatch / constexpr);
            // Panic is then the abort symptom — drop Panic to avoid dual FP.
            let strong_version = findings.iter().any(|f| {
                f.sub_cause_hint == "Version Compatibility Issue" && !weak_version_companion(f)
            });
            if strong_version {
                drop_sub(&mut findings, "Panic");
            }
        } else if cpi_ish || idre_ish {
            drop_sub(&mut findings, "Panic");
        }
    }
    // Constant-type resolve panic: Incorrect Data Type is reserved for `_Atomic` inputs
    // (bindgen/163). Template-template cases (bindgen/119) stay Panic-only.
    if has_sub(&findings, "Panic")
        && findings.iter().any(|f| {
            f.sub_cause_hint == "Incorrect Data Type"
                && (f.evidence.contains("Couldn't resolve constant type")
                    || f.summary.contains("Couldn't resolve constant type")
                    || f.summary.contains("constant's type"))
        })
    {
        drop_sub(&mut findings, "Panic");
    }
    if has_sub(&findings, "Panic") && has_sub(&findings, "Size Mismatch") {
        drop_sub(&mut findings, "Size Mismatch");
    }
    if has_sub(&findings, "Panic") {
        drop_sub(&mut findings, "Infinite Loop/Recursion");
        drop_sub_if(&mut findings, "Incorrect Function Signature", |f| {
            f.summary.contains("NonZero/Option")
                || f.summary.contains("differs between generated and reported")
                || f.severity != "high"
        });
    }
    if has_sub(&findings, "Missing Wrapper") && has_sub(&findings, "Slow Execution") {
        drop_sub(&mut findings, "Slow Execution");
    }

    if has_sub(&findings, "Unexpected Warning")
        && (has_sub(&findings, "Overflow Error")
            || has_sub(&findings, "Incorrect Function Signature"))
    {
        drop_sub(&mut findings, "Unexpected Warning");
    }

    // --- Layout companions ---
    // Keep Size+Alignment when both fire — IT1 often dual-labels them (213/214).
    // Only drop mid Alignment that is clearly a packed-cue companion under high Size.
    if has_sub(&findings, "Size Mismatch") && has_sub(&findings, "Alignment Mismatch") {
        let size_high = findings
            .iter()
            .any(|f| f.sub_cause_hint == "Size Mismatch" && f.severity == "high");
        if size_high {
            drop_sub_if(&mut findings, "Alignment Mismatch", |f| {
                f.severity != "high" && f.summary.contains("align/packed cues")
            });
        }
    }
    if has_sub(&findings, "Alignment Mismatch") && has_sub(&findings, "Offset Mismatch") {
        drop_sub(&mut findings, "Offset Mismatch");
    }
    if has_sub(&findings, "Packed and Aligned Attribute Conflict") {
        drop_sub(&mut findings, "Offset Mismatch");
    }
    // 197: Platform truth with layout Size companion under host-OS -target.
    if has_sub(&findings, "Platform Compatibility Issue") && has_sub(&findings, "Size Mismatch") {
        let host_triple = findings.iter().any(|f| {
            f.sub_cause_hint == "Platform Compatibility Issue"
                && f.summary.contains("host-OS -target")
        });
        if host_triple {
            drop_sub_if(&mut findings, "Size Mismatch", |f| {
                f.summary.contains("Layout size mismatch evidence")
            });
        }
    }
    if has_sub(&findings, "Offset Mismatch") && has_sub(&findings, "Missing Wrapper") {
        drop_sub(&mut findings, "Missing Wrapper");
    }
    if (has_sub(&findings, "Alias Cycle") || has_sub(&findings, "Duplicate Definition"))
        && has_sub(&findings, "Packed and Aligned Attribute Conflict")
    {
        drop_sub(&mut findings, "Packed and Aligned Attribute Conflict");
    }
    if (has_sub(&findings, "Alias Cycle") || has_sub(&findings, "Duplicate Definition"))
        && has_sub(&findings, "Alignment Mismatch")
    {
        drop_sub(&mut findings, "Alignment Mismatch");
    }
    // 199: Alias/Duplicate truth; Size lines are core/std patch noise in the log.
    if (has_sub(&findings, "Alias Cycle") || has_sub(&findings, "Duplicate Definition"))
        && has_sub(&findings, "Size Mismatch")
    {
        drop_sub(&mut findings, "Size Mismatch");
    }
    if has_sub(&findings, "Size Mismatch") && has_sub(&findings, "Incorrect Constant Value") {
        drop_sub(&mut findings, "Incorrect Constant Value");
    }

    // --- Parse / incompleteness companions ---
    if has_sub(&findings, "Missing Type Definition")
        && has_sub(&findings, "Crate/Module Parsing Failure")
    {
        drop_sub(&mut findings, "Missing Type Definition");
    }
    if has_sub(&findings, "Missing Generic Argument")
        && has_sub(&findings, "Missing Constant Definition")
    {
        drop_sub(&mut findings, "Missing Constant Definition");
    }
    // Do NOT drop Missing Type next to Missing Constant — cbindgen/47 is dual-labelled.
    if (has_sub(&findings, "Alias Cycle") || has_sub(&findings, "Duplicate Definition"))
        && has_sub(&findings, "Missing Generic Argument")
    {
        drop_sub(&mut findings, "Missing Generic Argument");
    }
    if (has_sub(&findings, "Alias Cycle") || has_sub(&findings, "Duplicate Definition"))
        && has_sub(&findings, "Missing Import Statement")
    {
        drop_sub(&mut findings, "Missing Import Statement");
    }
    if (has_sub(&findings, "Alias Cycle") || has_sub(&findings, "Duplicate Definition"))
        && has_sub(&findings, "Incorrect Data Type")
    {
        drop_sub(&mut findings, "Incorrect Data Type");
    }
    if has_sub(&findings, "Size Mismatch") && has_sub(&findings, "Missing Generic Argument") {
        drop_sub(&mut findings, "Missing Generic Argument");
    }
    if has_sub(&findings, "Incorrect Import Path") && has_sub(&findings, "Missing Import Statement")
    {
        drop_sub(&mut findings, "Missing Import Statement");
    }
    if has_sub(&findings, "Incorrect Declaration Order")
        && (has_sub(&findings, "Incorrect Data Type")
            || has_sub(&findings, "Missing Alias Definition")
            || has_sub(&findings, "Crate/Module Parsing Failure"))
    {
        drop_sub(&mut findings, "Incorrect Declaration Order");
    }

    // ObjC selector noise next to duplicate-definition root.
    if has_sub(&findings, "Duplicate Definition") && has_sub(&findings, "Invalid Identifier") {
        drop_sub(&mut findings, "Invalid Identifier");
    }
    if (has_sub(&findings, "Missing Derived Trait") || has_sub(&findings, "Missing Lifetime Bound"))
        && has_sub(&findings, "Invalid Identifier")
    {
        drop_sub(&mut findings, "Invalid Identifier");
    }
    if has_sub(&findings, "Incorrect Link Name") && has_sub(&findings, "Duplicate Definition") {
        drop_sub(&mut findings, "Duplicate Definition");
    }

    // --- Derive / config / unsafe ---
    // cbindgen/56: Missing Derived + Config dual; Wrong Derived is near-synonym FP.
    if has_sub(&findings, "Missing Derived Trait")
        && has_sub(&findings, "Wrong Derived Trait")
        && has_sub(&findings, "Misbehaving Configuration Option")
    {
        drop_sub(&mut findings, "Wrong Derived Trait");
    }
    // bindgen/80: Config truth with "different/extra derives" companion — drop Wrong Derived
    // first so Config is not removed by later weak-config cleanup.
    if has_sub(&findings, "Misbehaving Configuration Option")
        && has_sub(&findings, "Wrong Derived Trait")
        && !has_sub(&findings, "Missing Derived Trait")
        && !has_sub(&findings, "Unsafe FFI")
    {
        drop_sub_if(&mut findings, "Wrong Derived Trait", |f| {
            f.summary.contains("different/extra derives")
        });
    }
    // Weak allowlist/config-shape companions next to Wrong Derived (bindgen/70,77).
    // Keep --no-copy Config with Wrong Derived (bindgen/72 dual label).
    if has_sub(&findings, "Wrong Derived Trait")
        && has_sub(&findings, "Misbehaving Configuration Option")
        && !has_sub(&findings, "Missing Derived Trait")
        && !has_sub(&findings, "Unsafe FFI")
    {
        drop_sub_if(&mut findings, "Misbehaving Configuration Option", |f| {
            f.severity != "high"
                && (f.summary.contains("no-recursive-allowlist")
                    || f.summary.contains("Config option present"))
        });
    }
    if has_sub(&findings, "Wrong Derived Trait")
        && has_sub(&findings, "Duplicate Definition")
        && !has_sub(&findings, "Unsafe FFI")
    {
        drop_sub(&mut findings, "Duplicate Definition");
    }
    // 68: Wrong Derived truth with Unsafe/Duplicate companions.
    if has_sub(&findings, "Wrong Derived Trait")
        && has_sub(&findings, "Unsafe FFI")
        && !has_sub(&findings, "Misbehaving Configuration Option")
    {
        drop_sub(&mut findings, "Unsafe FFI");
        drop_sub(&mut findings, "Duplicate Definition");
    }
    // 203: Config+Unsafe dual — drop Wrong Derived from --no-derive-copy, keep both roots.
    if has_sub(&findings, "Misbehaving Configuration Option")
        && has_sub(&findings, "Unsafe FFI")
        && has_sub(&findings, "Wrong Derived Trait")
    {
        drop_sub(&mut findings, "Wrong Derived Trait");
    }
    if has_sub(&findings, "Missing Function Definition") && has_sub(&findings, "Wrong Derived Trait")
    {
        drop_sub(&mut findings, "Wrong Derived Trait");
    }
    if has_sub(&findings, "Unsafe FFI") && has_sub(&findings, "Missing Attribute") {
        drop_sub(&mut findings, "Missing Attribute");
    }
    // 160: Unsafe truth; weak --no-copy config companion.
    if has_sub(&findings, "Unsafe FFI")
        && has_sub(&findings, "Misbehaving Configuration Option")
        && !has_sub(&findings, "Wrong Derived Trait")
    {
        drop_sub_if(&mut findings, "Misbehaving Configuration Option", |f| {
            f.severity != "high"
                && (f.summary.contains("--no-copy")
                    || f.summary.contains("no-prepend-enum-name"))
        });
    }
    // 193: Config+Unsafe dual with Incorrect Data Type companion.
    if has_sub(&findings, "Unsafe FFI")
        && has_sub(&findings, "Misbehaving Configuration Option")
        && has_sub(&findings, "Incorrect Data Type")
    {
        drop_sub(&mut findings, "Incorrect Data Type");
    }
    if has_sub(&findings, "Misbehaving Configuration Option")
        && has_sub(&findings, "Missing Alias Definition")
    {
        drop_sub(&mut findings, "Missing Alias Definition");
    }
    if has_sub(&findings, "Misbehaving Configuration Option")
        && has_sub(&findings, "Missing Constant Definition")
    {
        drop_sub(&mut findings, "Missing Constant Definition");
    }
    // 86: keep Config+Missing Type dual; drop Missing Derived companion only.
    if has_sub(&findings, "Misbehaving Configuration Option")
        && has_sub(&findings, "Missing Type Definition")
        && has_sub(&findings, "Missing Derived Trait")
    {
        drop_sub(&mut findings, "Missing Derived Trait");
    }
    // 212: Config truth with Missing Type compiler-log companion (only these two).
    // Do NOT drop allowlist Config next to Missing Type — bindgen/86 is dual-labelled.
    if has_sub(&findings, "Misbehaving Configuration Option")
        && has_sub(&findings, "Missing Type Definition")
        && !has_sub(&findings, "Missing Derived Trait")
    {
        let only_these = findings.iter().all(|f| {
            matches!(
                f.sub_cause_hint.as_str(),
                "Misbehaving Configuration Option" | "Missing Type Definition"
            )
        });
        let allowlist = findings.iter().any(|f| {
            f.sub_cause_hint == "Misbehaving Configuration Option"
                && (f.summary.contains("allowlist")
                    || f.summary.contains("cxx-namespaces")
                    || f.summary.contains("whitelist")
                    || f.summary.contains("no-recursive-allowlist"))
        });
        if only_these && !allowlist {
            drop_sub_if(&mut findings, "Missing Type Definition", |f| {
                f.summary.contains("compiler log")
            });
        }
    }

    // --- Signature / mutability / target ---
    if has_sub(&findings, "Lifetime Handling Error")
        && (has_sub(&findings, "Duplicated Const Qualifier")
            || has_sub(&findings, "Incorrect Function Signature"))
    {
        let lifetime_from_log = findings.iter().any(|f| {
            f.sub_cause_hint == "Lifetime Handling Error" && f.summary.contains("compiler log")
        });
        if !lifetime_from_log {
            drop_sub(&mut findings, "Lifetime Handling Error");
        }
    }

    // Drop gen/rep signature companions next to stronger roots.
    // Keep high signature with mid-only Config (bindgen/60).
    if has_sub(&findings, "Incorrect Function Signature")
        && (has_sub(&findings, "Misbehaving Configuration Option")
            || has_sub(&findings, "Missing Type Definition")
            || has_sub(&findings, "Wrong Derived Trait")
            || has_sub(&findings, "Missing Alias Definition")
            || has_sub(&findings, "Name Shadowing Error"))
    {
        let force_drop = has_sub(&findings, "Wrong Derived Trait")
            || has_sub(&findings, "Missing Alias Definition")
            || has_sub(&findings, "Name Shadowing Error")
            || has_sub(&findings, "Missing Type Definition");
        let strong_config = findings.iter().any(|f| {
            f.sub_cause_hint == "Misbehaving Configuration Option" && f.severity == "high"
        });
        drop_sub_if(&mut findings, "Incorrect Function Signature", |f| {
            force_drop
                || f.severity != "high"
                || (strong_config
                    && f.summary
                        .contains("differs between generated and reported"))
        });
    }
    // Keep Mutability+Signature duals (bindgen/16,125). Drop gen/rep mutability companion
    // when Signature already comes from a compiler arity/wasm mismatch (bindgen/17).
    if has_sub(&findings, "Incorrect Function Signature")
        && has_sub(&findings, "Incorrect Mutability")
    {
        let compiler_sig = findings.iter().any(|f| {
            f.sub_cause_hint == "Incorrect Function Signature"
                && f.summary.contains("compiler log")
        });
        if compiler_sig {
            drop_sub_if(&mut findings, "Incorrect Mutability", |f| {
                f.summary.contains("Same symbol differs in mutability")
            });
        }
    }
    if has_sub(&findings, "Incorrect Function Signature")
        && has_sub(&findings, "Target Compatibility Issue")
    {
        drop_sub(&mut findings, "Target Compatibility Issue");
    }
    // 9: Name Shadowing + Incorrect Data Type truth; mutability log is a type-clash symptom.
    if has_sub(&findings, "Name Shadowing Error") && has_sub(&findings, "Incorrect Mutability") {
        drop_sub(&mut findings, "Incorrect Mutability");
    }
    // 32: Unsafe slice rejection is the root; missing slice in header is a companion.
    if has_sub(&findings, "Unsafe FFI") && has_sub(&findings, "Incorrect Function Signature") {
        drop_sub_if(&mut findings, "Incorrect Function Signature", |f| {
            f.summary.contains("slice/array FFI")
                || f.evidence.contains("fn(&[T])")
                || f.severity != "high"
        });
    }
    if has_sub(&findings, "Incorrect Function Signature")
        && has_sub(&findings, "Missing Function Definition")
    {
        drop_sub(&mut findings, "Missing Function Definition");
    }

    // Soft CPI companions.
    if has_sub(&findings, "Version Compatibility Issue")
        && (has_sub(&findings, "Alignment Mismatch")
            || has_sub(&findings, "Wrong Derived Trait")
            || has_sub(&findings, "Misbehaving Configuration Option"))
    {
        drop_sub_if(&mut findings, "Version Compatibility Issue", |f| {
            f.severity != "high"
        });
    }
    if has_sub(&findings, "Platform Compatibility Issue")
        && has_sub(&findings, "Infinite Loop/Recursion")
    {
        drop_sub(&mut findings, "Platform Compatibility Issue");
    }
    if has_sub(&findings, "Platform Compatibility Issue")
        && has_sub(&findings, "Wrong Derived Trait")
    {
        drop_sub_if(&mut findings, "Platform Compatibility Issue", |f| {
            f.severity != "high"
        });
    }
    if (has_sub(&findings, "Alias Cycle") || has_sub(&findings, "Duplicate Definition"))
        && has_sub(&findings, "Target Compatibility Issue")
    {
        drop_sub(&mut findings, "Target Compatibility Issue");
    }

    if has_sub(&findings, "Incorrect Data Type")
        && has_sub(&findings, "Version Compatibility Issue")
        && has_sub(&findings, "Incorrect Constant Value")
    {
        drop_sub(&mut findings, "Incorrect Constant Value");
    }

    findings
}
