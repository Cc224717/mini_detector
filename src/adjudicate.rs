//! Prefer a specific root-cause finding over accompanying symptom findings.
//! Checkers still emit freely; this pass decides what to keep for scoring/report.

use crate::models::Finding;

fn has_sub(findings: &[Finding], name: &str) -> bool {
    findings.iter().any(|f| f.sub_cause_hint == name)
}

/// Drop companion / symptom labels when a more specific cause already explains the case.
pub fn adjudicate_findings(mut findings: Vec<Finding>) -> Vec<Finding> {
    if findings.len() <= 1 {
        return findings;
    }

    // Panic is often the crash symptom of a more precise cause.
    // Do NOT suppress for Incorrect Data Type — that FP pair eats true Panic (bindgen/119).
    if has_sub(&findings, "Panic")
        && (has_sub(&findings, "Version Compatibility Issue")
            || has_sub(&findings, "Invalid Identifier")
            || has_sub(&findings, "Overflow Error")
            || has_sub(&findings, "Crate/Module Parsing Failure")
            || has_sub(&findings, "Platform Compatibility Issue"))
    {
        findings.retain(|f| f.sub_cause_hint != "Panic");
    }

    // Warning-only labels yield to overflow / prototype-signature evidence.
    if has_sub(&findings, "Unexpected Warning")
        && (has_sub(&findings, "Overflow Error")
            || has_sub(&findings, "Incorrect Function Signature"))
    {
        findings.retain(|f| f.sub_cause_hint != "Unexpected Warning");
    }

    // Layout: alignment-focused failures should not also keep Size/Offset companions.
    if has_sub(&findings, "Alignment Mismatch") && has_sub(&findings, "Size Mismatch") {
        let align_high = findings
            .iter()
            .any(|f| f.sub_cause_hint == "Alignment Mismatch" && f.severity == "high");
        if align_high {
            findings.retain(|f| f.sub_cause_hint != "Size Mismatch");
        }
    }
    if has_sub(&findings, "Alignment Mismatch") && has_sub(&findings, "Offset Mismatch") {
        findings.retain(|f| f.sub_cause_hint != "Offset Mismatch");
    }
    if has_sub(&findings, "Packed and Aligned Attribute Conflict") {
        findings.retain(|f| f.sub_cause_hint != "Offset Mismatch");
    }

    // Missing Type is often a thin-output side effect of parse failure.
    // Do NOT suppress against Config / Constant / Alias — IT1 often co-labels those.
    if has_sub(&findings, "Missing Type Definition")
        && has_sub(&findings, "Crate/Module Parsing Failure")
    {
        findings.retain(|f| f.sub_cause_hint != "Missing Type Definition");
    }

    // Declaration-order noise next to data/alias/parse bugs (not when Missing Type —
    // cyclical forward-only headers are often dual-labelled order+missing type).
    if has_sub(&findings, "Incorrect Declaration Order")
        && (has_sub(&findings, "Incorrect Data Type")
            || has_sub(&findings, "Missing Alias Definition")
            || has_sub(&findings, "Crate/Module Parsing Failure"))
    {
        findings.retain(|f| f.sub_cause_hint != "Incorrect Declaration Order");
    }

    // Lifetime companion on cxx `&*mut` / duplicate-const cases without a real lifetime log.
    if has_sub(&findings, "Lifetime Handling Error")
        && (has_sub(&findings, "Duplicated Const Qualifier")
            || has_sub(&findings, "Incorrect Function Signature"))
    {
        let lifetime_from_log = findings.iter().any(|f| {
            f.sub_cause_hint == "Lifetime Handling Error" && f.summary.contains("compiler log")
        });
        if !lifetime_from_log {
            findings.retain(|f| f.sub_cause_hint != "Lifetime Handling Error");
        }
    }

    // Signature companions: drop mid-severity noise next to config/lifetime/derive/unsafe.
    // Keep high-severity signatures next to config (bindgen/60 is dual-labelled).
    // Always drop signature next to Missing Alias — Option-alias collapse trips the
    // broad NonZero/Option rule (cbindgen/57).
    if has_sub(&findings, "Incorrect Function Signature")
        && has_sub(&findings, "Missing Alias Definition")
    {
        findings.retain(|f| f.sub_cause_hint != "Incorrect Function Signature");
    } else if has_sub(&findings, "Incorrect Function Signature")
        && (has_sub(&findings, "Lifetime Handling Error")
            || has_sub(&findings, "Wrong Derived Trait")
            || has_sub(&findings, "Unsafe FFI")
            || has_sub(&findings, "Misbehaving Configuration Option"))
    {
        findings.retain(|f| {
            f.sub_cause_hint != "Incorrect Function Signature" || f.severity == "high"
        });
    }

    // Soft version companions next to a concrete layout/derive bug.
    if has_sub(&findings, "Version Compatibility Issue")
        && (has_sub(&findings, "Alignment Mismatch")
            || has_sub(&findings, "Wrong Derived Trait")
            || has_sub(&findings, "Misbehaving Configuration Option"))
    {
        findings.retain(|f| {
            f.sub_cause_hint != "Version Compatibility Issue" || f.severity == "high"
        });
    }
    // Soft platform companions next to hang/derive — but keep with Incorrect Link Name
    // (IT1 often dual-labels MSVC destructor / JNI stdcall cases).
    if has_sub(&findings, "Platform Compatibility Issue")
        && (has_sub(&findings, "Infinite Loop/Recursion")
            || has_sub(&findings, "Wrong Derived Trait"))
    {
        findings.retain(|f| {
            f.sub_cause_hint != "Platform Compatibility Issue" || f.severity == "high"
        });
    }

    findings
}
