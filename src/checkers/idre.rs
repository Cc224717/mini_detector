//! IDRE fine-grained checkers:
//! - Invalid Identifier / Duplicate Definition (batch 1)
//! - Alias Cycle / Name Shadowing Error (batch 2)

use std::collections::{HashMap, HashSet};

use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct IdreChecker;

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final",
    "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
];

impl Checker for IdreChecker {
    fn name(&self) -> &'static str {
        "idre"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let mut findings = Vec::new();
        findings.extend(check_invalid_identifier(case));
        findings.extend(check_duplicate_definition(case));
        findings.extend(check_alias_cycle(case));
        findings.extend(check_name_shadowing(case));
        findings
    }
}

fn check_invalid_identifier(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let input = case.read_text(&["input.h", "input.hpp", "input", "input.m"]);
    let mut out = Vec::new();

    let kw_err = Regex::new(
        r"(?i)(found keyword|expected identifier, found keyword|escape reserved keywords|is a keyword|is a C\+\+ keyword|expected identifier, found `_`|is not a valid Ident)",
    )
    .unwrap();
    if kw_err.is_match(&err) {
        let line = first_matching_line(&err, |ln| kw_err.is_match(ln));
        out.push(Finding::with_sub(
            "idre",
            "idre.invalid_identifier",
            "high",
            "Invalid / reserved identifier evidence in log",
            truncate(line, 240),
            "IDRE",
            "Invalid Identifier",
        ));
        return out;
    }

    // Generated bindings: `pub <keyword>:` field / `pub type <keyword>` without r#
    let field_kw = Regex::new(r"(?m)^\s*pub\s+(?:r#)?([A-Za-z_][A-Za-z0-9_]*)\s*:").unwrap();
    for caps in field_kw.captures_iter(&gen) {
        let name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        if name.starts_with("r#") {
            continue;
        }
        if is_keyword(name) {
            out.push(Finding::with_sub(
                "idre",
                "idre.invalid_identifier",
                "high",
                &format!("Generated field uses Rust keyword `{name}` without r#"),
                truncate(caps.get(0).map(|m| m.as_str()).unwrap_or(""), 240),
                "IDRE",
                "Invalid Identifier",
            ));
            break;
        }
    }

    // C identifier `_` lowered to Rust `__` / invalid anonymous name.
    if Regex::new(r"(?m)\b(?:const|unsigned|signed|char|int|long|short|void|float|double)\s+_[\s\[;]")
        .unwrap()
        .is_match(&input)
        || Regex::new(r"(?m)\b_\s*\[")
            .unwrap()
            .is_match(&input)
    {
        if gen.contains("pub const __:")
            || gen.contains("pub __:")
            || Regex::new(r"(?m)^\s*pub\s+const\s+__\b")
                .unwrap()
                .is_match(&gen)
            || Regex::new(r"(?m)^\s*pub\s+__\s*:")
                .unwrap()
                .is_match(&gen)
        {
            out.push(Finding::with_sub(
                "idre",
                "idre.invalid_identifier",
                "mid",
                "C identifier `_` lowered to Rust `__` / anonymous field name",
                "input `_` → generated `__`",
                "IDRE",
                "Invalid Identifier",
            ));
        }
    }

    // Typedefs that shadow Rust primitive names (`pub type u64 = u64`) → invalid/cyclic id.
    let shadows_prim = Regex::new(
        r"(?m)^\s*pub\s+type\s+(u8|u16|u32|u64|u128|i8|i16|i32|i64|i128|usize|isize|f32|f64)\s*=",
    )
    .unwrap()
    .is_match(&gen);
    let cycle_prim = Regex::new(
        r"cycle detected when processing `(u8|u16|u32|u64|u128|i8|i16|i32|i64|i128|usize|isize|f32|f64)`",
    )
    .unwrap()
    .is_match(&err);
    if shadows_prim || cycle_prim {
        out.push(Finding::with_sub(
            "idre",
            "idre.invalid_identifier",
            "high",
            "Generated type alias shadows a Rust primitive identifier",
            "pub type <primitive> = ... / cycle on primitive name",
            "IDRE",
            "Invalid Identifier",
        ));
    }

    // Objective-C selector / msg_send identifier issues.
    if case
        .read_text(&["input.m", "input.mm"])
        .trim()
        .is_empty()
        == false
        && Regex::new(r"(?i)msg_send|expected type, found `:`|objc")
            .unwrap()
            .is_match(&err)
    {
        out.push(Finding::with_sub(
            "idre",
            "idre.invalid_identifier",
            "mid",
            "Objective-C selector / msg_send identifier parsing failure",
            truncate(
                first_matching_line(&err, |ln| {
                    ln.contains("msg_send") || ln.contains("expected type") || ln.contains(':')
                }),
                240,
            ),
            "IDRE",
            "Invalid Identifier",
        ));
    }

    out
}

fn check_duplicate_definition(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let mut out = Vec::new();

    let dup_err = Regex::new(
        r"(?i)(duplicate definitions with name|the name `.+` is defined multiple times|previous definition of|field `.+` is already declared|error\[E0124\])",
    )
    .unwrap();
    if dup_err.is_match(&err) {
        let line = first_matching_line(&err, |ln| dup_err.is_match(ln));
        out.push(Finding::with_sub(
            "idre",
            "idre.duplicate_definition",
            "high",
            "Duplicate definition evidence in compiler log",
            truncate(line, 240),
            "IDRE",
            "Duplicate Definition",
        ));
        return out;
    }

    // Static scan of generated items: pub struct/type/enum/fn Name
    let item = Regex::new(
        r"(?m)^\s*pub\s+(?:unsafe\s+)?(?:struct|enum|type|fn|union|const|static)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )
    .unwrap();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for caps in item.captures_iter(&gen) {
        let name = caps[1].to_string();
        // Skip tiny / ctor-like names that collide across impl blocks (`mut`, `new`).
        if name.len() <= 3
            || matches!(
                name.as_str(),
                "mut" | "new" | "get" | "set" | "ptr" | "len" | "cap" | "box" | "ref"
            )
        {
            continue;
        }
        *counts.entry(name).or_insert(0) += 1;
    }
    if let Some((name, _)) = counts.into_iter().find(|(_, c)| *c > 1) {
        out.push(Finding::with_sub(
            "idre",
            "idre.duplicate_definition",
            "mid",
            &format!("Generated bindings declare `{name}` more than once"),
            format!("duplicate item name: {name}"),
            "IDRE",
            "Duplicate Definition",
        ));
        return out;
    }

    // Reported baseline declares the same item name twice (type+struct or dual structs).
    if !rep.trim().is_empty() {
        let mut rcounts: HashMap<String, usize> = HashMap::new();
        for caps in item.captures_iter(&rep) {
            let name = caps[1].to_string();
            if name.len() <= 3 || name.starts_with("__bindgen") {
                continue;
            }
            *rcounts.entry(name).or_insert(0) += 1;
        }
        if let Some((name, _)) = rcounts.into_iter().find(|(_, c)| *c > 1) {
            out.push(Finding::with_sub(
                "idre",
                "idre.duplicate_definition",
                "mid",
                &format!("Reported bindings declare `{name}` more than once"),
                format!("duplicate reported item: {name}"),
                "IDRE",
                "Duplicate Definition",
            ));
            return out;
        }
        // Same name as both `pub type X` and `pub struct X` in reported.
        let types: HashSet<_> = Regex::new(r"(?m)^\s*pub\s+type\s+([A-Za-z_][A-Za-z0-9_]*)")
            .unwrap()
            .captures_iter(&rep)
            .map(|c| c[1].to_string())
            .collect();
        let structs: HashSet<_> = Regex::new(r"(?m)^\s*pub\s+struct\s+([A-Za-z_][A-Za-z0-9_]*)")
            .unwrap()
            .captures_iter(&rep)
            .map(|c| c[1].to_string())
            .collect();
        if let Some(name) = types.intersection(&structs).next() {
            out.push(Finding::with_sub(
                "idre",
                "idre.duplicate_definition",
                "mid",
                &format!("Reported has both type and struct named `{name}`"),
                format!("type+struct duplicate: {name}"),
                "IDRE",
                "Duplicate Definition",
            ));
            return out;
        }
    }

    // C++ reopens the same struct name across namespaces AND reported keeps
    // duplicate items (flattened collision). Require reported evidence.
    if input.contains("namespace") && !rep.trim().is_empty() && !gen.trim().is_empty() {
        let mut input_counts = HashMap::<String, usize>::new();
        for caps in Regex::new(r"(?m)^\s*(?:template\s*<[^>]*>\s*)?struct\s+(\w+)")
            .unwrap()
            .captures_iter(&input)
        {
            *input_counts.entry(caps[1].to_string()).or_insert(0) += 1;
        }
        let reopened = input_counts.into_iter().any(|(n, c)| c > 1 && n.len() > 3);
        let mut rep_counts = HashMap::<String, usize>::new();
        for caps in item.captures_iter(&rep) {
            let name = caps[1].to_string();
            if name.len() > 3 {
                *rep_counts.entry(name).or_insert(0) += 1;
            }
        }
        if reopened && rep_counts.values().any(|c| *c > 1) {
            out.push(Finding::with_sub(
                "idre",
                "idre.duplicate_definition",
                "mid",
                "C++ reopens same struct name across namespaces (duplicate risk)",
                "repeated struct name in namespaced input + reported dup",
                "IDRE",
                "Duplicate Definition",
            ));
        }
    }

    out
}

fn check_alias_cycle(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let mut out = Vec::new();

    let cycle_err = Regex::new(
        r"(?i)(cycle detected when processing|completing the cycle|error\[E0391\])",
    )
    .unwrap();
    if cycle_err.is_match(&err) {
        let line = first_matching_line(&err, |ln| cycle_err.is_match(ln));
        out.push(Finding::with_sub(
            "idre",
            "idre.alias_cycle",
            "high",
            "Type alias cycle evidence in compiler log",
            truncate(line, 240),
            "IDRE",
            "Alias Cycle",
        ));
        return out;
    }

    // `pub type Foo = Foo;` trivial self-alias (no regex backrefs in the crate).
    let self_alias = Regex::new(r"(?m)^\s*pub\s+type\s+([A-Za-z_][A-Za-z0-9_]*)\s*=\s*([A-Za-z_][A-Za-z0-9_]*)\s*;")
        .unwrap();
    let mut map = std::collections::HashMap::<String, String>::new();
    for caps in self_alias.captures_iter(&gen) {
        let left = caps[1].to_string();
        let right = caps[2].to_string();
        if left == right {
            out.push(Finding::with_sub(
                "idre",
                "idre.alias_cycle",
                "high",
                "Generated self-referential type alias",
                truncate(caps.get(0).map(|m| m.as_str()).unwrap_or(""), 240),
                "IDRE",
                "Alias Cycle",
            ));
            return out;
        }
        map.insert(left, right);
    }
    // Two-hop cycle: A = B and B = A (also check reported baseline).
    let rep = case.read_text(&["reported_bindings.rs"]);
    for text in [&gen, &rep] {
        let mut m = std::collections::HashMap::<String, String>::new();
        for caps in self_alias.captures_iter(text) {
            m.insert(caps[1].to_string(), caps[2].to_string());
        }
        for (a, b) in &m {
            if let Some(back) = m.get(b) {
                if back == a {
                    out.push(Finding::with_sub(
                        "idre",
                        "idre.alias_cycle",
                        "high",
                        "Type alias two-hop cycle A=B / B=A",
                        format!("{a} = {b}; {b} = {a}"),
                        "IDRE",
                        "Alias Cycle",
                    ));
                    return out;
                }
            }
        }
    }

    // Input mutual typedefs `typedef foo_t foo; typedef enum foo … foo_t` + `pub use self::foo as foo_t`.
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    if Regex::new(r"(?i)typedef\s+\w+\s+\w+\s*;")
        .unwrap()
        .is_match(&input)
        && Regex::new(r"(?m)^\s*pub\s+use\s+self::(\w+)\s+as\s+(\w+)\s*;")
            .unwrap()
            .is_match(&gen)
        && Regex::new(r"(?i)typedef\s+enum\s+\w+")
            .unwrap()
            .is_match(&input)
    {
        out.push(Finding::with_sub(
            "idre",
            "idre.alias_cycle",
            "mid",
            "enum/typedef mutual alias lowered via pub use self::X as Y",
            "typedef enum + typedef alias + pub use self::",
            "IDRE",
            "Alias Cycle",
        ));
    }
    out
}

fn check_name_shadowing(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let script = case.read_text(&["reproduce.sh"]);
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);

    let re = Regex::new(
        r"(?i)(cannot shadow|function parameters cannot shadow|error\[E0530\]|shadows a)",
    )
    .unwrap();
    if re.is_match(&err) {
        let line = first_matching_line(&err, |ln| re.is_match(ln));
        return vec![Finding::with_sub(
            "idre",
            "idre.name_shadowing",
            "high",
            "Name shadowing evidence in compiler log",
            truncate(line, 240),
            "IDRE",
            "Name Shadowing Error",
        )];
    }

    // Dynamic-loading: library wrapper methods / fn fields share names with free symbols.
    if Regex::new(r"(?i)--dynamic-loading\b")
        .unwrap()
        .is_match(&script)
        && !rep.trim().is_empty()
        && rep.contains("libloading")
        && (err.contains("types differ")
            || err.contains("mismatched types")
            || (!gen.contains("libloading") && gen.contains("pub fn ")))
    {
        return vec![Finding::with_sub(
            "idre",
            "idre.name_shadowing",
            "mid",
            "dynamic-loading symbol/wrapper name collision risk",
            "dynamic-loading without libloading wrapper / type clash",
            "IDRE",
            "Name Shadowing Error",
        )];
    }
    Vec::new()
}

fn is_keyword(name: &str) -> bool {
    RUST_KEYWORDS.iter().any(|k| *k == name)
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
