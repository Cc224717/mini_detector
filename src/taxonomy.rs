//! Canonical sub-cause names + label normalization for scoring.

/// Normalize noisy CSV spellings to a canonical sub-cause name.
pub fn normalize_sub_cause(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("nan") {
        return String::new();
    }
    let lower = s.to_ascii_lowercase();
    match lower.as_str() {
        "panic" => "Panic".into(),
        "sigsegv" | "segmentation fault" => "SIGSEGV".into(),
        "size mismatch" => "Size Mismatch".into(),
        "alignment mismatch" => "Alignment Mismatch".into(),
        "offset mismatch" => "Offset Mismatch".into(),
        "invalid identifier" => "Invalid Identifier".into(),
        // UFC: wrong-but-valid name (distinct from IDRE Invalid Identifier).
        "incorrect identifier" | "incorrect  identifier" => "Incorrect Identifier".into(),
        "incorrect namespace" => "Incorrect Namespace".into(),
        "incorrect declaration order" => "Incorrect Declaration Order".into(),
        "missing macro guards" | "missing macro guard" => "Missing Macro Guards".into(),
        "attribute handling error" => "Attribute Handling Error".into(),
        "lifetime handling error" => "Lifetime Handling Error".into(),
        "missing import statement" | "missing import" => "Missing Import Statement".into(),
        "crate/module parsing failure" | "crate module parsing failure" => {
            "Crate/Module Parsing Failure".into()
        }
        "duplicated const qualifier" | "duplicate const qualifier" => {
            "Duplicated Const Qualifier".into()
        }
        "invalid shim function" | "misgenerated shim function" => {
            "Invalid Shim Function".into()
        }
        "duplicate definition" | "duplicated definition" => "Duplicate Definition".into(),
        "missing type definition" => "Missing Type Definition".into(),
        "missing function definition" => "Missing Function Definition".into(),
        "missing generic argument" => "Missing Generic Argument".into(),
        "missing wrapper" => "Missing Wrapper".into(),
        "missing attribute" => "Missing Attribute".into(),
        "missing constant definition" => "Missing Constant Definition".into(),
        "alias cycle" => "Alias Cycle".into(),
        "name shadowing error" => "Name Shadowing Error".into(),
        "incorrect function signature" => "Incorrect Function Signature".into(),
        "incorrect data type" => "Incorrect Data Type".into(),
        "incorrect mutability" => "Incorrect Mutability".into(),
        "incorrect link name" => "Incorrect Link Name".into(),
        "incorrect constant value" => "Incorrect Constant Value".into(),
        "misbehaving configuration option" => "Misbehaving Configuration Option".into(),
        "wrong derived trait" | "wrong derived traits" => "Wrong Derived Trait".into(),
        "missing derived traits" | "missing derived trait" => "Missing Derived Trait".into(),

        "missing lifetime bound" | "missing lifetime bounds" => "Missing Lifetime Bound".into(),
        "unexpected  warning" | "unexpected warning" => "Unexpected Warning".into(),
        "incorrect import path" => "Incorrect Import Path".into(),
        "infinite loop/recursion" | "infinite loop / recursion" => "Infinite Loop/Recursion".into(),
        "slow" | "slow execution" => "Slow Execution".into(),
        "platform compatibility issue" | "platform" => "Platform Compatibility Issue".into(),
        "version compatibility issue" | "version" => "Version Compatibility Issue".into(),
        "target compatibility issue" | "target" => "Target Compatibility Issue".into(),
        "incorrect comment" | "incorrect comments" => "Incorrect Comment".into(),
        "unsafe ffi" => "Unsafe FFI".into(),
        "unused type parameter" => "Unused Type Parameter".into(),
        "overflow error" | "overflow" => "Overflow Error".into(),
        "missing alias definition" | "missing alias" => "Missing Alias Definition".into(),
        "packed and aligned attribute conflict issue"
        | "packed and aligned attribute conflict" => {
            "Packed and Aligned Attribute Conflict".into()
        }
        _ => s.to_string(),
    }
}

pub fn split_sub_causes(raw: &str) -> Vec<String> {
    raw.replace(';', ",")
        .split(',')
        .map(|p| normalize_sub_cause(p))
        .filter(|p| !p.is_empty())
        .collect()
}

/// Sub-causes currently predicted (batch 1+2+3+4).
pub const IMPLEMENTED_SUB_CAUSES: &[&str] = &[
    // batch 1
    "Panic",
    "SIGSEGV",
    "Size Mismatch",
    "Alignment Mismatch",
    "Offset Mismatch",
    "Invalid Identifier",
    "Duplicate Definition",
    // batch 2
    "Missing Type Definition",
    "Missing Function Definition",
    "Alias Cycle",
    "Name Shadowing Error",
    "Packed and Aligned Attribute Conflict",
    "Missing Derived Trait",
    "Wrong Derived Trait",
    "Missing Lifetime Bound",
    // batch 3
    "Incorrect Function Signature",
    "Incorrect Data Type",
    "Incorrect Mutability",
    "Incorrect Link Name",
    "Incorrect Constant Value",
    "Missing Generic Argument",
    "Missing Wrapper",
    "Missing Attribute",
    "Missing Constant Definition",
    "Misbehaving Configuration Option",
    // batch 4
    "Platform Compatibility Issue",
    "Version Compatibility Issue",
    "Target Compatibility Issue",
    "Incorrect Comment",
    "Unsafe FFI",
    "Unexpected Warning",
    "Overflow Error",
    "Unused Type Parameter",
    "Incorrect Import Path",
    "Infinite Loop/Recursion",
    "Slow Execution",
    "Missing Alias Definition",
    // batch 14 — remaining taxonomy
    "Incorrect Identifier",
    "Incorrect Namespace",
    "Incorrect Declaration Order",
    "Missing Macro Guards",
    "Attribute Handling Error",
    "Lifetime Handling Error",
    "Missing Import Statement",
    "Crate/Module Parsing Failure",
    "Duplicated Const Qualifier",
    "Invalid Shim Function",
];
