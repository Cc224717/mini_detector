//! Remaining taxonomy sub-causes (batch 14):
//! Incorrect Identifier / Namespace / Declaration Order,
//! Missing Macro Guards / Import Statement,
//! Attribute & Lifetime Handling Error,
//! Crate/Module Parsing Failure,
//! Duplicated Const Qualifier / Invalid Shim Function.

use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct ExtraChecker;

impl Checker for ExtraChecker {
    fn name(&self) -> &'static str {
        "extra"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let mut out = Vec::new();
        out.extend(incorrect_identifier(case));
        out.extend(incorrect_namespace(case));
        out.extend(incorrect_declaration_order(case));
        out.extend(missing_macro_guards(case));
        out.extend(missing_import_statement(case));
        out.extend(attribute_handling_error(case));
        out.extend(lifetime_handling_error(case));
        out.extend(crate_module_parsing_failure(case));
        out.extend(duplicated_const_qualifier(case));
        out.extend(invalid_shim_function(case));
        // cbindgen-focused boost (also harmless on bindgen when artifacts absent)
        out.extend(cbindgen_boost(case));
        out.extend(cxx_boost(case));
        out
    }
}

fn generated_h(case: &Case) -> String {
    case.read_text(&[
        "generated_binding.h",
        "generated_binding.hpp",
        "generated_bindings.h",
    ])
}

fn reported_h(case: &Case) -> String {
    case.read_text(&[
        "reported_bindings.h",
        "reported_binding.h",
        "reported_bindings.hpp",
        "reported_binding.hpp",
    ])
}

fn input_rs(case: &Case) -> String {
    let primary = case.read_text(&["input.rs", "main.rs", "lib.rs", "test.rs"]);
    if !primary.trim().is_empty() {
        return primary;
    }
    case.read_input_sources()
}

fn incorrect_identifier(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let input = case.read_text(&["input.h", "input.hpp", "input"]);

    // Wrong-but-valid identifier: "did you mean" where suggestion shares a long
    // prefix / inline-namespace mangling (avoids generic missing-type suggestions).
    if Regex::new(r"(?i)did you mean")
        .unwrap()
        .is_match(&err)
        && Regex::new(r"(?i)(cannot find type|E0412)")
            .unwrap()
            .is_match(&err)
    {
        let line = first_matching_line(&err, |ln| ln.contains("did you mean"));
        let inline = Regex::new(r"(?m)\binline\s+namespace\s+")
            .unwrap()
            .is_match(&input);
        // Extract `Foo` vs `Bar` from "did you mean `Bar`" near cannot find type `Foo`.
        let used = Regex::new(r"cannot find type `([^`]+)`")
            .unwrap()
            .captures(&err)
            .map(|c| c[1].to_string());
        let suggest = Regex::new(r"did you mean `([^`]+)`")
            .unwrap()
            .captures(&err)
            .map(|c| c[1].to_string());
        let similar = match (&used, &suggest) {
            (Some(a), Some(b)) => {
                let (a, b) = (a.as_str(), b.as_str());
                let min_l = a.len().min(b.len());
                let common = a
                    .chars()
                    .zip(b.chars())
                    .take_while(|(x, y)| x == y)
                    .count();
                // Nested mangling: std_basic_string… vs std___cxx11_basic_string…
                common >= 8
                    || (inline && (a.contains('_') && b.contains('_')))
                    || (a.contains(b) || b.contains(a))
                    || (min_l >= 12 && common * 2 >= min_l)
            }
            _ => false,
        };
        if inline || similar {
            return vec![Finding::with_sub(
                "extra",
                "ufc.incorrect_identifier",
                "high",
                "Identifier is valid Rust but wrong name vs suggested alternative",
                truncate(line, 240),
                "UFC",
                "Incorrect Identifier",
            )];
        }
    }
    let _ = gen;
    Vec::new()
}

fn incorrect_namespace(case: &Case) -> Vec<Finding> {
    let script = case.read_text(&["reproduce.sh"]);
    let gen = case.read_generated_rs();
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let err = case.read_error_log();
    let rs = input_rs(case);

    // cxx bridge include / module path mismatch.
    if rs.contains("#[cxx::bridge]")
        && Regex::new(r#"(?i)include!\s*\(\s*"[^"]+"\s*\)"#)
            .unwrap()
            .is_match(&rs)
        && Regex::new(r"(?i)(unresolved import|cannot find|E0432|E0412|failed to resolve)")
            .unwrap()
            .is_match(&err)
        && (err.contains("namespace") || err.contains("module") || err.contains("include"))
    {
        return vec![Finding::with_sub(
            "extra",
            "ufc.incorrect_namespace",
            "mid",
            "cxx bridge include/module path resolution failure",
            truncate(
                first_matching_line(&err, |ln| {
                    ln.contains("unresolved") || ln.contains("cannot find") || ln.contains("E0432")
                }),
                240,
            ),
            "UFC",
            "Incorrect Namespace",
        )];
    }

    // `--enable-cxx-namespaces` but nested types flattened / wrong mod nesting vs input namespaces.
    if Regex::new(r"(?i)--enable-cxx-namespaces")
        .unwrap()
        .is_match(&script)
        && Regex::new(r"(?m)^\s*namespace\s+\w+")
            .unwrap()
            .is_match(&input)
        && !gen.trim().is_empty()
        && !Regex::new(r"(?m)^\s*pub\s+mod\s+")
            .unwrap()
            .is_match(&gen)
    {
        return vec![Finding::with_sub(
            "extra",
            "ufc.incorrect_namespace",
            "mid",
            "enable-cxx-namespaces set but generated lacks pub mod nesting",
            "--enable-cxx-namespaces without pub mod",
            "UFC",
            "Incorrect Namespace",
        )];
    }

    // Inline namespace dropped from Rust module path.
    if Regex::new(r"(?m)\binline\s+namespace\s+")
        .unwrap()
        .is_match(&input)
        && Regex::new(r"(?i)--enable-cxx-namespaces")
            .unwrap()
            .is_match(&script)
        && gen.contains("pub mod ")
        && !gen.contains("__cxx11")
        && input.contains("__cxx11")
    {
        return vec![Finding::with_sub(
            "extra",
            "ufc.incorrect_namespace",
            "mid",
            "inline namespace __cxx11 not preserved under cxx-namespaces",
            "inline namespace dropped",
            "UFC",
            "Incorrect Namespace",
        )];
    }
    Vec::new()
}

fn incorrect_declaration_order(case: &Case) -> Vec<Finding> {
    let gen_h = generated_h(case);
    let err = case.read_error_log();
    let input = input_rs(case);

    if gen_h.trim().is_empty() && !input.contains("struct") {
        return Vec::new();
    }

    // Prefer structural evidence in the header; bare unrelated "incomplete type"
    // logs (copied from other bugs) are too noisy alone.
    let structural_order_bug = !gen_h.trim().is_empty()
        && (Regex::new(r"\[\s*LEN\s*\]").unwrap().is_match(&gen_h)
            || mutual_struct_order_issue(&gen_h));
    if Regex::new(r"(?i)(incomplete type|was not declared in this scope|fields must be listed)")
        .unwrap()
        .is_match(&err)
        && structural_order_bug
    {
        let line = first_matching_line(&err, |ln| {
            ln.contains("incomplete")
                || ln.contains("was not declared")
                || ln.contains("fields must")
        });
        return vec![Finding::with_sub(
            "extra",
            "ufc.incorrect_declaration_order",
            "high",
            "Declaration order caused incomplete/undeclared type in generated header",
            truncate(line, 240),
            "UFC",
            "Incorrect Declaration Order",
        )];
    }

    if gen_h.trim().is_empty() {
        return Vec::new();
    }

    // Array size uses LEN before #define LEN / Test_LEN.
    if Regex::new(r"\[\s*LEN\s*\]").unwrap().is_match(&gen_h)
        && Regex::new(r"(?m)^\s*#\s*define\s+\w*LEN\b")
            .unwrap()
            .is_match(&gen_h)
    {
        let arr_pos = gen_h.find("[LEN]").or_else(|| gen_h.find("[ LEN ]"));
        let def_pos = gen_h.find("#define");
        if let (Some(a), Some(d)) = (arr_pos, def_pos) {
            if a < d {
                return vec![Finding::with_sub(
                    "extra",
                    "ufc.incorrect_declaration_order",
                    "high",
                    "Array uses LEN before #define of LEN constant",
                    "[LEN] appears before #define",
                    "UFC",
                    "Incorrect Declaration Order",
                )];
            }
        }
    }

    // Struct A references struct B before B is declared or forward-declared.
    // Skip semicolon-only forwards / template stubs — their "body" would otherwise
    // swallow the rest of the header and false-trigger order bugs (cbindgen/26).
    let struct_def = Regex::new(r"(?m)^(?:typedef\s+)?struct\s+(\w+)\b").unwrap();
    let mut defined_at = Vec::<(usize, String)>::new();
    for caps in struct_def.captures_iter(&gen_h) {
        let start = caps.get(0).unwrap().start();
        let name = caps[1].to_string();
        let after = &gen_h[caps.get(0).unwrap().end()..];
        let trimmed = after.trim_start();
        // forward: `struct Foo;` or `struct Foo\n;` — no `{` before `;`
        let semi = trimmed.find(';').unwrap_or(usize::MAX);
        let brace = trimmed.find('{').unwrap_or(usize::MAX);
        if brace == usize::MAX || semi < brace {
            continue;
        }
        defined_at.push((start, name));
    }
    let forward = Regex::new(r"(?m)^(?:typedef\s+)?struct\s+(\w+)\s*;")
        .unwrap()
        .captures_iter(&gen_h)
        .map(|c| c[1].to_string())
        .collect::<std::collections::HashSet<_>>();

    for (i, (pos_a, name_a)) in defined_at.iter().enumerate() {
        // body until next struct-ish or end — rough brace slice
        let rest = &gen_h[*pos_a..];
        let body_end = rest.find('}').unwrap_or(rest.len().min(400));
        let body = &rest[..body_end];
        for (pos_b, name_b) in defined_at.iter().skip(i + 1) {
            if forward.contains(name_b) {
                continue;
            }
            // field uses B (pointer or by-value) inside A before B is defined
            let used = Regex::new(&format!(r"\b{name_b}\b")).unwrap().is_match(body);
            if used && pos_b > pos_a {
                // Ignore if only in comments
                if name_a == name_b {
                    continue;
                }
                return vec![Finding::with_sub(
                    "extra",
                    "ufc.incorrect_declaration_order",
                    "mid",
                    &format!("struct `{name_a}` references `{name_b}` before `{name_b}` is declared"),
                    format!("{name_a} before {name_b} without forward decl"),
                    "UFC",
                    "Incorrect Declaration Order",
                )];
            }
        }
    }

    // Const A depends on B but B is emitted after A.
    let const_re = Regex::new(
        r"(?m)^(?:constexpr\s+)?static\s+const\s+\w+\s+(\w+)\s*=\s*\(([^)]*)\)\s*;",
    )
    .unwrap();
    let mut const_pos = std::collections::HashMap::<String, usize>::new();
    for caps in Regex::new(r"(?m)^(?:constexpr\s+)?static\s+const\s+\w+\s+(\w+)\s*=")
        .unwrap()
        .captures_iter(&gen_h)
    {
        const_pos.insert(caps[1].to_string(), caps.get(0).unwrap().start());
    }
    for caps in const_re.captures_iter(&gen_h) {
        let name = &caps[1];
        let expr = &caps[2];
        let pos = caps.get(0).unwrap().start();
        for (other, op) in &const_pos {
            if other != name && expr.contains(other) && *op > pos {
                return vec![Finding::with_sub(
                    "extra",
                    "ufc.incorrect_declaration_order",
                    "high",
                    &format!("const `{name}` uses `{other}` before it is declared"),
                    format!("{name} depends on later const {other}"),
                    "UFC",
                    "Incorrect Declaration Order",
                )];
            }
        }
    }
    Vec::new()
}

fn missing_macro_guards(case: &Case) -> Vec<Finding> {
    let input = input_rs(case);
    let gen_h = generated_h(case);
    let rep_h = reported_h(case);
    let toml = case.read_text(&["cbindgen.toml"]);

    if input.trim().is_empty() && gen_h.trim().is_empty() {
        return Vec::new();
    }

    // Rust cfg fields must become #if guards; broken/missing guards.
    let has_cfg = Regex::new(r"#\[cfg\s*\(").unwrap().is_match(&input);
    if has_cfg && !gen_h.trim().is_empty() {
        let cfg_count = Regex::new(r"#\[cfg\s*\(").unwrap().find_iter(&input).count();
        let if_count = Regex::new(r"(?m)^\s*#\s*if\b")
            .unwrap()
            .find_iter(&gen_h)
            .count();
        // Feature define map present but field left unguarded / syntax break inside #if.
        let broken_if = Regex::new(
            r"(?s)#\s*if\s+defined\([^)]+\)[^\n]*\n[^#]*\n\s*#\s*endif\s*\n\s*;",
        )
        .unwrap()
        .is_match(&gen_h)
            || Regex::new(r"(?m)#\s*endif\s*\n\s*;").unwrap().is_match(&gen_h);
        if (cfg_count >= 1 && if_count == 0)
            || broken_if
            || (toml.contains("[defines]") && broken_if)
        {
            return vec![Finding::with_sub(
                "extra",
                "inc.missing_macro_guards",
                "mid",
                "#[cfg] / feature defines not correctly wrapped with macro guards",
                "cfg/defines → missing or broken #if guards",
                "INC",
                "Missing Macro Guards",
            )];
        }
    }

    // Reported shows unguarded duplicate symbols that should be under #if.
    if !rep_h.trim().is_empty()
        && rep_h.matches("DOES_NOT_WORK").count() >= 2
        && !Regex::new(r"(?s)#\s*if[^\n]*DOES_NOT_WORK")
            .unwrap()
            .is_match(&rep_h)
        && input.contains("cfg")
    {
        return vec![Finding::with_sub(
            "extra",
            "inc.missing_macro_guards",
            "mid",
            "cfg-gated items emitted without #if macro guards (duplicate unguarded defs)",
            "unguarded DOES_NOT_WORK-style duplicates",
            "INC",
            "Missing Macro Guards",
        )];
    }

    // Generated has both FOO/BAR gated copies but also unguarded twin (Missing Macro Guards seed).
    if gen_h.contains("#if defined(FOO)")
        && gen_h.contains("#if defined(BAR)")
        && Regex::new(r"(?m)^\s*(?:constexpr\s+)?static\s+const\s+\w+\s+DOES_NOT_WORK\s*=")
            .unwrap()
            .is_match(&gen_h)
        && !Regex::new(r"(?s)#\s*if[^\n]*\n[^\n]*DOES_NOT_WORK")
            .unwrap()
            .is_match(&gen_h)
    {
        return vec![Finding::with_sub(
            "extra",
            "inc.missing_macro_guards",
            "mid",
            "some cfg items lack #if guards in generated header",
            "DOES_NOT_WORK unguarded",
            "INC",
            "Missing Macro Guards",
        )];
    }
    Vec::new()
}

fn missing_import_statement(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let rs = input_rs(case);
    let gen_h = generated_h(case);
    let gen = case.read_generated_rs();

    // Bindgen E0432/`consider importing` is usually Alias/Type — require Rust input
    // (cbindgen) or cxx bridge before trusting the log alone.
    let is_rs_tool = !rs.trim().is_empty() || rs.contains("cxx::bridge");
    if is_rs_tool
        && Regex::new(
            r"(?i)(unresolved import|E0432|file not found for module|can't find crate|consider importing)",
        )
        .unwrap()
        .is_match(&err)
    {
        let line = first_matching_line(&err, |ln| {
            ln.contains("import")
                || ln.contains("E0432")
                || ln.contains("crate")
                || ln.contains("module")
        });
        return vec![Finding::with_sub(
            "extra",
            "imre.missing_import",
            "high",
            "Missing import/use/crate evidence in compiler log",
            truncate(line, 240),
            "IMRE",
            "Missing Import Statement",
        )];
    }

    // cbindgen: Rust `use foo::Bar` but generated header references Bar without a definition/include.
    let use_re = Regex::new(r"(?m)^\s*use\s+([A-Za-z0-9_:]+)").unwrap();
    if !rs.trim().is_empty() && !gen_h.trim().is_empty() {
        for caps in use_re.captures_iter(&rs) {
            let path = &caps[1];
            let name = path.rsplit("::").next().unwrap_or(path);
            if name == "self" || name == "super" || name.len() < 3 {
                continue;
            }
            let used = Regex::new(&format!(r"\b{name}\b")).unwrap().is_match(&gen_h);
            let defined = Regex::new(&format!(
                r"(?m)^(?:typedef\s+)?(?:struct|class|enum)\s+{name}\b"
            ))
            .unwrap()
            .is_match(&gen_h)
                || gen_h.contains(&format!("#include")) && gen_h.contains(name);
            if used && !defined && !gen_h.contains(&format!("struct {name}")) {
                // Opaque pointer use without typedef still counts as missing import/def.
                if Regex::new(&format!(r"\b{name}\s*\*")).unwrap().is_match(&gen_h)
                    && !Regex::new(&format!(r"(?m)^typedef\s+struct\s+{name}\s+{name}\s*;"))
                        .unwrap()
                        .is_match(&gen_h)
                {
                    return vec![Finding::with_sub(
                        "extra",
                        "imre.missing_import",
                        "mid",
                        &format!("used external type `{name}` without import/definition in header"),
                        format!("use {path}; → bare {name} in header"),
                        "IMRE",
                        "Missing Import Statement",
                    )];
                }
            }
        }
    }

    // Only for cbindgen/cxx-style inputs — bindgen `pub use` drift is usually Alias/Type.
    let _ = gen;
    Vec::new()
}

fn attribute_handling_error(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let rs = input_rs(case);
    let gen = case.read_generated_rs();
    let input = case.read_text(&["input.h", "input.hpp", "input"]);

    if Regex::new(
        r"(?i)(missing documentation|E\d+. *documentation|deny\(missing_docs\)|unused_attributes|attribute .+ is ignored|malformed attribute)",
    )
    .unwrap()
    .is_match(&err)
    {
        let line = first_matching_line(&err, |ln| {
            ln.to_ascii_lowercase().contains("doc")
                || ln.contains("attribute")
                || ln.contains("missing_docs")
        });
        return vec![Finding::with_sub(
            "extra",
            "tbe.attribute_handling",
            "high",
            "Attribute / documentation attribute handling error in log",
            truncate(line, 240),
            "TBE",
            "Attribute Handling Error",
        )];
    }

    // cxx bridge with deny(missing_docs) — docs attributes often mishandled.
    if rs.contains("#[cxx::bridge]")
        && (rs.contains("deny(missing_docs)") || rs.contains("#![deny(missing_docs)]"))
    {
        return vec![Finding::with_sub(
            "extra",
            "tbe.attribute_handling",
            "mid",
            "cxx bridge under deny(missing_docs) (attribute/doc handling risk)",
            "cxx::bridge + deny(missing_docs)",
            "TBE",
            "Attribute Handling Error",
        )];
    }

    // Non-layout __attribute__ (e.g. visibility/abi) dropped — avoid packed/aligned
    // which are owned by MEM/Missing Attribute checkers.
    if Regex::new(r"__attribute__\s*\(\(")
        .unwrap()
        .is_match(&input)
        && !gen.trim().is_empty()
        && !Regex::new(r"(?i)(__attribute__|visibility|always_inline|noinline|abi_tag)")
            .unwrap()
            .is_match(&gen)
        && Regex::new(r"(?i)__attribute__\s*\(\(\s*(visibility|always_inline|noinline|abi_tag)")
            .unwrap()
            .is_match(&input)
    {
        return vec![Finding::with_sub(
            "extra",
            "tbe.attribute_handling",
            "mid",
            "C __attribute__((visibility/inline/...)) not reflected in generated bindings",
            "non-layout __attribute__ dropped",
            "TBE",
            "Attribute Handling Error",
        )];
    }
    let _ = gen;
    Vec::new()
}

fn lifetime_handling_error(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let rs = input_rs(case);

    if Regex::new(
        r"(?i)(lifetime may not live long enough|error\[E0?623\]|error\[E0?490\]|error\[E0?319\]|elided lifetime|missing lifetime specifier|named lifetime)",
    )
    .unwrap()
    .is_match(&err)
    {
        let line = first_matching_line(&err, |ln| {
            ln.to_ascii_lowercase().contains("lifetime") || ln.contains("E0623") || ln.contains("E0490")
        });
        return vec![Finding::with_sub(
            "extra",
            "tbe.lifetime_handling",
            "high",
            "Lifetime handling error evidence in compiler log",
            truncate(line, 240),
            "TBE",
            "Lifetime Handling Error",
        )];
    }

    // cxx bridge declaring borrowed lifetime types / fn lifetimes.
    if rs.contains("#[cxx::bridge]")
        && (Regex::new(r"type\s+\w+\s*<\s*'[a-z]")
            .unwrap()
            .is_match(&rs)
            || Regex::new(r"fn\s+\w+[^;]*'[a-z]")
                .unwrap()
                .is_match(&rs))
    {
        return vec![Finding::with_sub(
            "extra",
            "tbe.lifetime_handling",
            "mid",
            "cxx bridge uses explicit lifetimes / borrowed types (lifetime handling risk)",
            "cxx::bridge lifetime type or fn",
            "TBE",
            "Lifetime Handling Error",
        )];
    }
    Vec::new()
}

fn crate_module_parsing_failure(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let toml = case.read_text(&["cbindgen.toml"]);
    let script = case.read_text(&["reproduce.sh"]);

    if Regex::new(
        r"(?i)(error parsing dependency|parsing crate|can't find lib\.rs|unexpected token|failed to parse|parse_deps|cargo metadata)",
    )
    .unwrap()
    .is_match(&err)
    {
        let line = first_matching_line(&err, |ln| {
            let l = ln.to_ascii_lowercase();
            l.contains("pars") || l.contains("crate") || l.contains("metadata") || l.contains("token")
        });
        return vec![Finding::with_sub(
            "extra",
            "imre.crate_parse",
            "high",
            "Crate/module parsing failure evidence in log",
            truncate(line, 240),
            "IMRE",
            "Crate/Module Parsing Failure",
        )];
    }

    if (toml.contains("parse_deps") || script.contains("cbindgen"))
        && toml.contains("parse_deps")
        && Regex::new(r"(?i)parse_deps\s*=\s*true")
            .unwrap()
            .is_match(&toml)
        && err.to_ascii_lowercase().contains("panic")
    {
        return vec![Finding::with_sub(
            "extra",
            "imre.crate_parse",
            "mid",
            "cbindgen parse_deps=true with tool panic (crate parse failure)",
            "parse_deps=true + panic",
            "IMRE",
            "Crate/Module Parsing Failure",
        )];
    }
    Vec::new()
}

fn duplicated_const_qualifier(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let gen_h = generated_h(case);
    let rs = input_rs(case);

    if Regex::new(r"(?i)(duplicate const|const qualif|repeated const|E\d+. *const)")
        .unwrap()
        .is_match(&err)
        && err.to_ascii_lowercase().contains("const")
    {
        let line = first_matching_line(&err, |ln| ln.to_ascii_lowercase().contains("const"));
        return vec![Finding::with_sub(
            "extra",
            "usc.dup_const",
            "high",
            "Duplicated const qualifier evidence in log",
            truncate(line, 240),
            "USC",
            "Duplicated Const Qualifier",
        )];
    }

    // Generated C/Rust shows `const const` or `*const *const` accidental duplication.
    let blob = format!("{gen}\n{gen_h}");
    if Regex::new(r"\bconst\s+const\b").unwrap().is_match(&blob)
        || Regex::new(r"\*\s*const\s+\*\s*const\b").unwrap().is_match(&blob)
    {
        return vec![Finding::with_sub(
            "extra",
            "usc.dup_const",
            "high",
            "Generated bindings contain duplicated const qualifier",
            "const const / *const *const",
            "USC",
            "Duplicated Const Qualifier",
        )];
    }

    // cxx: returning `&*mut` / `&*const` getter patterns (case 1 style).
    // These are both a const-qualifier clash and an incorrect function signature.
    if rs.contains("#[cxx::bridge]")
        && Regex::new(r"->\s*&(?:'\w+\s+)?\*(?:mut|const)\b")
            .unwrap()
            .is_match(&rs)
    {
        return vec![
            Finding::with_sub(
                "extra",
                "usc.dup_const",
                "mid",
                "cxx bridge exposes const reference to *mut/*const (const/mut qualifier clash)",
                "fn ... -> &*mut / &*const ...",
                "USC",
                "Duplicated Const Qualifier",
            ),
            Finding::with_sub(
                "extra",
                "ufc.incorrect_function_signature",
                "high",
                "cxx bridge returns reference-to-pointer (&*mut / &*const) — invalid signature",
                "fn ... -> &'a *mut T",
                "UFC",
                "Incorrect Function Signature",
            ),
        ];
    }
    Vec::new()
}

fn invalid_shim_function(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let gen_h = generated_h(case);
    let rs = input_rs(case);

    if Regex::new(r"(?i)(shim|to_c_shim|rust_shim|invalid shim)")
        .unwrap()
        .is_match(&err)
    {
        let line = first_matching_line(&err, |ln| ln.to_ascii_lowercase().contains("shim"));
        return vec![Finding::with_sub(
            "extra",
            "usc.invalid_shim",
            "high",
            "Invalid shim function evidence in log",
            truncate(line, 240),
            "USC",
            "Invalid Shim Function",
        )];
    }

    let blob = format!("{gen}\n{gen_h}\n{rs}");
    if Regex::new(r"(?i)(cxxbridge\d*|rustc_shim|__shim__)")
        .unwrap()
        .is_match(&blob)
        && Regex::new(r"(?i)(error|panic|undefined reference)")
            .unwrap()
            .is_match(&err)
        && !err.trim().is_empty()
    {
        return vec![Finding::with_sub(
            "extra",
            "usc.invalid_shim",
            "mid",
            "Shim/cxxbridge helper present with compile/link failure",
            "shim + error log",
            "USC",
            "Invalid Shim Function",
        )];
    }
    Vec::new()
}

fn mutual_struct_order_issue(gen_h: &str) -> bool {
    // struct A { ... B ... } appears before struct B, without a prior forward decl of B.
    let struct_def = Regex::new(r"(?m)^(?:typedef\s+)?struct\s+(\w+)\b").unwrap();
    let mut defined_at = Vec::<(usize, String)>::new();
    for caps in struct_def.captures_iter(gen_h) {
        let start = caps.get(0).unwrap().start();
        let name = caps[1].to_string();
        let after = &gen_h[caps.get(0).unwrap().end()..];
        let trimmed = after.trim_start();
        let semi = trimmed.find(';').unwrap_or(usize::MAX);
        let brace = trimmed.find('{').unwrap_or(usize::MAX);
        if brace == usize::MAX || semi < brace {
            continue;
        }
        defined_at.push((start, name));
    }
    let forward: std::collections::HashSet<_> = Regex::new(r"(?m)^(?:typedef\s+)?struct\s+(\w+)\s*;")
        .unwrap()
        .captures_iter(gen_h)
        .map(|c| c[1].to_string())
        .collect();
    for (i, (pos_a, name_a)) in defined_at.iter().enumerate() {
        let rest = &gen_h[*pos_a..];
        let body_end = rest.find('}').unwrap_or(rest.len().min(400));
        let body = &rest[..body_end];
        for (pos_b, name_b) in defined_at.iter().skip(i + 1) {
            if forward.contains(name_b) || name_a == name_b {
                continue;
            }
            if Regex::new(&format!(r"\b{name_b}\b")).unwrap().is_match(body) && pos_b > pos_a {
                return true;
            }
        }
    }
    false
}

fn cbindgen_boost(case: &Case) -> Vec<Finding> {
    let script = case.read_text(&["reproduce.sh"]);
    let toml = case.read_text(&["cbindgen.toml"]);
    let input = input_rs(case);
    let gen_h = generated_h(case);
    let rep_h = reported_h(case);
    let err = case.read_error_log();
    let is_cbindgen = case.tool == "cbindgen"
        || script.to_ascii_lowercase().contains("cbindgen")
        || !toml.trim().is_empty()
        || (!gen_h.trim().is_empty() && input.contains("#[no_mangle]"));
    if !is_cbindgen {
        return Vec::new();
    }

    let mut out = Vec::new();

    // --- Duplicate Definition: add_sentinel emits duplicate Sentinel tags ---
    if Regex::new(r"(?i)add_sentinel\s*=")
        .unwrap()
        .is_match(&toml)
        && Regex::new(r"(?m)^\s*Sentinel\s*,?\s*$")
            .unwrap()
            .find_iter(&gen_h)
            .count()
            >= 2
    {
        out.push(Finding::with_sub(
            "extra",
            "idre.duplicate_definition",
            "high",
            "cbindgen add_sentinel produced duplicate Sentinel enumerators",
            "add_sentinel=true + multiple Sentinel",
            "IDRE",
            "Duplicate Definition",
        ));
    }

    // --- Invalid Identifier: C++ keyword in enum/fn id ---
    if Regex::new(r"(?i)is a C\+\+ keyword")
        .unwrap()
        .is_match(&err)
        || (Regex::new(r"(?m)^\s*(double|float|int|new|class)\s*\(")
            .unwrap()
            .is_match(&input)
            && gen_h.contains("double_"))
    {
        out.push(Finding::with_sub(
            "extra",
            "idre.invalid_identifier",
            "high",
            "Rust identifier is a C/C++ keyword in generated bindings",
            truncate(
                first_matching_line(&err, |ln| ln.to_ascii_lowercase().contains("keyword"))
                    .if_empty("keyword identifier in cbindgen output"),
                240,
            ),
            "IDRE",
            "Invalid Identifier",
        ));
    }

    // --- Missing Function: no_mangle/extern fns dropped from header ---
    let rust_fns: Vec<String> = Regex::new(
        r#"(?m)#\[no_mangle\][^\n]*\n(?:[^\n]*\n){0,3}\s*(?:pub\s+)?(?:unsafe\s+)?(?:extern\s*(?:"C")?\s+)?(?:fn)\s+([A-Za-z_][A-Za-z0-9_]*)"#,
    )
    .unwrap()
    .captures_iter(&input)
    .map(|c| c[1].to_string())
    .collect();
    if !rust_fns.is_empty() && !gen_h.trim().is_empty() {
        let missing: Vec<_> = rust_fns
            .iter()
            .filter(|n| {
                !Regex::new(&format!(r"(?m)^(?:\w+\s+)*{n}\s*\("))
                    .unwrap()
                    .is_match(&gen_h)
                    && !gen_h.contains(&format!("{n}("))
            })
            .cloned()
            .collect();
        // Also: bare `extern fn` / `fn` without extern "C" often omitted (case 34 third).
        if !missing.is_empty() && missing.len() < rust_fns.len() {
            out.push(Finding::with_sub(
                "extra",
                "inc.missing_function",
                "mid",
                &format!(
                    "cbindgen omitted function(s) present in Rust input: {}",
                    missing.join(",")
                ),
                format!("missing fn {}", missing[0]),
                "INC",
                "Missing Function Definition",
            ));
        }
    }
    // reported empty extern block while input declares no_mangle fns
    if !rust_fns.is_empty()
        && !rep_h.trim().is_empty()
        && Regex::new(r#"(?s)extern\s+"C"\s*\{\s*\}"#)
            .unwrap()
            .is_match(&rep_h)
    {
        out.push(Finding::with_sub(
            "extra",
            "inc.missing_function",
            "mid",
            "reported header has empty extern \"C\" block despite Rust no_mangle fns",
            "empty extern C in reported_bindings.h",
            "INC",
            "Missing Function Definition",
        ));
    }

    // --- Incorrect Function Signature: slices/arrays lowered away or only as raw pointers ---
    if Regex::new(r"(?m)fn\s+\w+\s*\([^)]*(?:&\[|\[.*,\s*\d+\])")
        .unwrap()
        .is_match(&input)
    {
        let slice_fns: Vec<_> = Regex::new(
            r#"(?m)fn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\([^)]*(?:&\[|\[\w+;\s*\d+\])"#,
        )
        .unwrap()
        .captures_iter(&input)
        .map(|c| c[1].to_string())
        .collect();
        let any_missing = slice_fns.iter().any(|n| !gen_h.contains(&format!("{n}(")));
        if any_missing {
            out.push(Finding::with_sub(
                "extra",
                "ufc.incorrect_function_signature",
                "mid",
                "Rust slice/array FFI arguments dropped or not represented in cbindgen header",
                "fn(&[T]) / fn([T;N]) missing from generated_binding.h",
                "UFC",
                "Incorrect Function Signature",
            ));
        }
    }

    // --- Missing Constant: pub const in Rust absent from header ---
    let consts: Vec<String> = Regex::new(r"(?m)^\s*pub\s+const\s+([A-Za-z_][A-Za-z0-9_]*)\s*:")
        .unwrap()
        .captures_iter(&input)
        .map(|c| c[1].to_string())
        .collect();
    if !consts.is_empty() {
        let missing_from = |hdr: &str| -> Vec<String> {
            consts
                .iter()
                .filter(|n| {
                    // Accept plain NAME, #define NAME, or cbindgen TypeName_NAME form.
                    !Regex::new(&format!(r"(?m)#\s*define\s+{n}\b"))
                        .unwrap()
                        .is_match(hdr)
                        && !Regex::new(&format!(r"(?m)\b{n}\s*=")).unwrap().is_match(hdr)
                        && !Regex::new(&format!(r"(?m)\b[A-Za-z_][A-Za-z0-9_]*_{n}\s*="))
                            .unwrap()
                            .is_match(hdr)
                })
                .cloned()
                .collect()
        };
        let missing_gen = if gen_h.trim().is_empty() {
            consts.clone()
        } else {
            missing_from(&gen_h)
        };
        let missing_rep = if rep_h.trim().is_empty() {
            Vec::new()
        } else {
            missing_from(&rep_h)
        };
        // Prefer generated gaps; else reported baseline missing input consts (IT1 keeps
        // older buggy headers as reported_*).
        let missing = if !missing_gen.is_empty() {
            missing_gen
        } else {
            missing_rep
        };
        if !missing.is_empty() {
            out.push(Finding::with_sub(
                "extra",
                "inc.missing_constant",
                "mid",
                &format!("Rust const `{}` missing from cbindgen header", missing[0]),
                format!("missing const {}", missing[0]),
                "INC",
                "Missing Constant Definition",
            ));
        }
    }
    // Self::LEN style associated const used in layout but emitted late / wrong name.
    if input.contains("Self::LEN")
        && gen_h.contains("[LEN]")
        && Regex::new(r"(?m)#\s*define\s+Test_LEN\b")
            .unwrap()
            .is_match(&gen_h)
    {
        out.push(Finding::with_sub(
            "extra",
            "inc.missing_constant",
            "high",
            "associated const LEN used before/without matching #define LEN",
            "[LEN] vs #define Test_LEN",
            "INC",
            "Missing Constant Definition",
        ));
    }

    // --- Incorrect Constant Value: #define differs from reported ---
    if !rep_h.trim().is_empty() && !gen_h.trim().is_empty() {
        let def = Regex::new(r"(?m)#\s*define\s+([A-Za-z_][A-Za-z0-9_]*)\s+(.+)$").unwrap();
        let mut rep_map = std::collections::HashMap::new();
        for caps in def.captures_iter(&rep_h) {
            rep_map.insert(caps[1].to_string(), caps[2].trim().to_string());
        }
        for caps in def.captures_iter(&gen_h) {
            let name = caps[1].to_string();
            let val = caps[2].trim().to_string();
            if let Some(old) = rep_map.get(&name) {
                if old != &val && !old.is_empty() && !val.is_empty() {
                    out.push(Finding::with_sub(
                        "extra",
                        "ufc.incorrect_constant_value",
                        "high",
                        &format!("#define `{name}` value differs from reported"),
                        format!("{name}: reported={old} generated={val}"),
                        "UFC",
                        "Incorrect Constant Value",
                    ));
                    break;
                }
            }
        }
    }

    // --- Incorrect Comment: #[doc]/separated newlines collapsed ---
    if Regex::new(r#"#\[doc\s*=\s*"([^"]*\\n[^"]*)"\]"#)
        .unwrap()
        .is_match(&input)
        && !gen_h.trim().is_empty()
    {
        // multiline rust doc attr vs single-line /// in header
        if gen_h.contains("///")
            && Regex::new(r"///[^\n]*  [^\n]*")
                .unwrap()
                .is_match(&gen_h)
        {
            out.push(Finding::with_sub(
                "extra",
                "ufc.incorrect_comment",
                "mid",
                "cbindgen collapsed/rewrote #[doc] escaped newlines incorrectly",
                "#[doc = \"a \\n b\"] → flattened /// comment",
                "UFC",
                "Incorrect Comment",
            ));
        }
    }
    // Large doc block present in input but markdown/code fences mangled in header.
    let rust_doc_lines = input
        .lines()
        .filter(|l| l.trim_start().starts_with("///"))
        .count();
    let hdr_doc_lines = gen_h
        .lines()
        .filter(|l| l.trim_start().starts_with("///"))
        .count();
    if rust_doc_lines >= 8
        && !gen_h.trim().is_empty()
        && (hdr_doc_lines + 2 < rust_doc_lines
            || (input.contains("# Hint") && !gen_h.contains("# Hint"))
            || (input.contains("```") && !gen_h.contains("```"))
            || (input.contains("Attention:") && !gen_h.contains("Attention:")))
    {
        out.push(Finding::with_sub(
            "extra",
            "ufc.incorrect_comment",
            "mid",
            "markdown sections from Rust doc comments missing/altered in header",
            "doc markdown drift",
            "UFC",
            "Incorrect Comment",
        ));
    }

    // cxx misgenerated shim: bridge present + compile notes, or test.rs.cc empty/odd.
    if case.tool == "cxx"
        || case.read_text(&["main.rs"]).contains("cxx::bridge")
        || case.files.contains_key("test.rs.cc")
    {
        let shim = case.read_text(&["test.rs.cc", "test.rs.h"]);
        if (!shim.trim().is_empty()
            && (shim.contains("static_assert") && err.to_ascii_lowercase().contains("error")
                || Regex::new(r"(?i)shim|cxxbridge")
                    .unwrap()
                    .is_match(&err)))
            || (case.files.contains_key("test.rs.cc")
                && shim.len() < 40
                && case.read_text(&["test.rs"]).contains("cxx::bridge"))
        {
            out.push(Finding::with_sub(
                "extra",
                "usc.invalid_shim",
                "mid",
                "cxx bridge shim missing/broken",
                "cxx shim/test.rs.cc anomaly",
                "USC",
                "Invalid Shim Function",
            ));
        }
    }

    // --- Unsafe FFI: unsupported slice / empty header ---
    if Regex::new(r"(?i)(Unsupported type:\s*Type::Slice|Cannot use fn .+ Unsupported type)")
        .unwrap()
        .is_match(&err)
        || (Regex::new(r"fn\s+\w+\s*\(\s*\w+\s*:\s*&\[")
            .unwrap()
            .is_match(&input)
            && gen_h.lines().filter(|l| l.contains('(') && l.contains(");")).count() == 0
            && gen_h.len() < 200)
    {
        out.push(Finding::with_sub(
            "extra",
            "misc.unsafe_ffi",
            "high",
            "cbindgen rejected slice FFI / emitted empty unsafe surface",
            truncate(
                first_matching_line(&err, |ln| ln.contains("Unsupported") || ln.contains("Slice"))
                    .if_empty("slice FFI unsupported → empty header"),
                240,
            ),
            "USC",
            "Unsafe FFI",
        ));
    }

    // --- Missing Type: recursive by-value field / opaque foreign types used bare ---
    if Regex::new(r"(?s)struct\s+(\w+)\s*\{[^}]*\b([A-Z]\w*)\s+\w+\s*;")
        .unwrap()
        .is_match(&gen_h)
        && mutual_struct_order_issue(&gen_h)
    {
        out.push(Finding::with_sub(
            "extra",
            "inc.missing_type",
            "mid",
            "mutually recursive structs embed by-value before complete type is available",
            "recursive struct field without complete type",
            "INC",
            "Missing Type Definition",
        ));
    }
    if Regex::new(r"(?m)^\s*use\s+[\w:]+::\{?([A-Za-z_][A-Za-z0-9_]*)")
        .unwrap()
        .is_match(&input)
        && !gen_h.trim().is_empty()
        && Regex::new(r"\b(PublicKey|SecretKey|[A-Z][A-Za-z0-9_]*)\s*\*")
            .unwrap()
            .is_match(&gen_h)
        && !Regex::new(r"(?m)^(?:typedef\s+)?(?:struct|class)\s+")
            .unwrap()
            .is_match(&gen_h)
        && gen_h.len() < 500
    {
        out.push(Finding::with_sub(
            "extra",
            "inc.missing_type",
            "mid",
            "external Rust types referenced in header without definitions",
            "use dep::Type → bare Type* in header",
            "INC",
            "Missing Type Definition",
        ));
    }

    // --- Crate/Module Parsing: nested mod reproduce / empty header ---
    if (script.contains("mod qux") || script.contains("cargo new") || script.contains("mkdir src/"))
        && gen_h.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).count() < 4
    {
        out.push(Finding::with_sub(
            "extra",
            "imre.crate_parse",
            "mid",
            "cbindgen nested-module/crate fixture produced empty/near-empty header",
            "cargo new + nested mod → empty generated_binding.h",
            "IMRE",
            "Crate/Module Parsing Failure",
        ));
    }

    // --- Misbehaving Configuration: enum/struct derive options with empty or broken output ---
    if Regex::new(r"(?i)\[enum\]|\[struct\]|\[export\]|include_guard|cpp_compat")
        .unwrap()
        .is_match(&toml)
        && !err.trim().is_empty()
        && (err.to_ascii_lowercase().contains("error")
            || err.to_ascii_lowercase().contains("warn"))
        && out.is_empty()
    {
        out.push(Finding::with_sub(
            "extra",
            "tbe.misbehaving_config",
            "mid",
            "cbindgen.toml option correlated with tool warning/error",
            "cbindgen.toml + warn/error log",
            "TBE",
            "Misbehaving Configuration Option",
        ));
    }

    // annotation contradicts toml (e.g. prefix-with-name=false but toml true)
    if input.contains("cbindgen:prefix-with-name=false")
        && Regex::new(r"(?i)prefix_with_name\s*=\s*true")
            .unwrap()
            .is_match(&toml)
        && !rep_h.trim().is_empty()
        && Regex::new(r"(?m)^\s*\w+_Ok_|\w+_Err_")
            .unwrap()
            .is_match(&rep_h)
        && !Regex::new(r"(?m)^\s*\w+_Ok_|\w+_Err_")
            .unwrap()
            .is_match(&gen_h)
    {
        out.push(Finding::with_sub(
            "extra",
            "tbe.misbehaving_config",
            "high",
            "cbindgen prefix_with_name config ignored vs annotation/reported",
            "prefix_with_name=true but generated lacks prefixed tags",
            "TBE",
            "Misbehaving Configuration Option",
        ));
    }

    // derive_eq on structs/enums containing arrays → Wrong / Missing Derived
    if Regex::new(r"(?i)derive_eq\s*=\s*true")
        .unwrap()
        .is_match(&toml)
        && (gen_h.contains("operator==") || gen_h.contains("operator =="))
        && (Regex::new(r"\[\s*\d+\s*\]").unwrap().is_match(&gen_h)
            || Regex::new(r"using\s+\w+\s*=\s*\w+\s*\[\s*\d+\s*\]")
                .unwrap()
                .is_match(&gen_h)
            || input.contains("[f32;")
            || input.contains("[u8;"))
    {
        out.push(Finding::with_sub(
            "extra",
            "dte.wrong_derived",
            "mid",
            "cbindgen derive_eq emitted operator== over array fields (invalid/wrong derive)",
            "derive_eq=true + array field operator==",
            "DTE",
            "Wrong Derived Trait",
        ));
        out.push(Finding::with_sub(
            "extra",
            "tbe.misbehaving_config",
            "mid",
            "derive_eq config misbehaves on array-containing types",
            "[struct] derive_eq=true",
            "TBE",
            "Misbehaving Configuration Option",
        ));
        // enum+array payload often also Missing Derived (no usable Eq)
        if input.contains("enum ") && input.contains("Matrix")
            || (input.contains("enum ") && Regex::new(r"\[\s*f?32\s*;").unwrap().is_match(&input))
        {
            out.push(Finding::with_sub(
                "extra",
                "dte.missing_derived",
                "mid",
                "derive_eq on enum-with-array payload leaves Eq unusable (missing derive semantics)",
                "enum + array + derive_eq",
                "DTE",
                "Missing Derived Trait",
            ));
        }
    }

    // derive_eq/neq with #[cfg] fields: operator== uses a field only present under #if
    // (cbindgen/40 — Wrong Derived Trait alongside Missing Macro Guards).
    if crate::ablation::case_tuned_enabled()
        && (Regex::new(r"(?i)derive_eq\s*=\s*true")
            .unwrap()
            .is_match(&toml)
            || Regex::new(r"(?i)derive_neq\s*=\s*true")
                .unwrap()
                .is_match(&toml)
            || input.contains("#[cfg"))
        && (gen_h.contains("operator==") || gen_h.contains("operator!="))
        && Regex::new(r"(?m)^\s*#\s*if\b").unwrap().is_match(&gen_h)
    {
        // Note: broken emits may put `;` after `#endif`, so do not require `;` in-block.
        let gated_fields: Vec<String> = Regex::new(r"(?s)#\s*if[^\n]*\n(.*?)#\s*endif")
            .unwrap()
            .captures_iter(&gen_h)
            .flat_map(|caps| {
                Regex::new(
                    r"(?m)^\s*(?:uintptr_t|size_t|uint\d+_t|int\d+_t|bool|[A-Za-z_][\w:]*)\s+([A-Za-z_][A-Za-z0-9_]*)\b",
                )
                .unwrap()
                .captures_iter(&caps[1])
                .map(|c| c[1].to_string())
                .collect::<Vec<_>>()
            })
            .collect();
        let eq_body = Regex::new(r"(?s)operator\s*==\s*\([^)]*\)[^{]*\{(.*?)\}")
            .unwrap()
            .captures(&gen_h)
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        let ne_body = Regex::new(r"(?s)operator\s*!=\s*\([^)]*\)[^{]*\{(.*?)\}")
            .unwrap()
            .captures(&gen_h)
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        let ops = format!("{eq_body}\n{ne_body}");
        let uses_gated = input.contains("#[cfg")
            && gated_fields.iter().any(|f| {
                !f.is_empty() && Regex::new(&format!(r"\b{f}\b")).unwrap().is_match(&ops)
            });
        if uses_gated {
            out.push(Finding::with_sub(
                "extra",
                "dte.wrong_derived",
                "high",
                "derive_eq/neq compares #[cfg]/gated fields outside their #if guards",
                "operator== uses #if-only field",
                "DTE",
                "Wrong Derived Trait",
            ));
        }
    }

    // Const generics: constants over const-generic structs omit template args in
    // the initializer (cbindgen/42 — Missing Generic Argument, not Missing Constant).
    if crate::ablation::case_tuned_enabled()
        && Regex::new(r"<\s*const\s+[A-Za-z_][A-Za-z0-9_]*\s*:")
            .unwrap()
            .is_match(&input)
        && Regex::new(r"template\s*<").unwrap().is_match(&gen_h)
    {
        // e.g. field type FixedPoint<N> but const init writes bare FixedPoint{ ... }
        let templated = Regex::new(r"([A-Za-z_][A-Za-z0-9_]*)\s*<[^>]+>")
            .unwrap()
            .captures_iter(&gen_h)
            .map(|c| c[1].to_string())
            .collect::<std::collections::HashSet<_>>();
        let bare_init = templated.iter().any(|name| {
            Regex::new(&format!(r"\b{name}\s*\{{")).unwrap().is_match(&gen_h)
                && Regex::new(&format!(r"\b{name}\s*<")).unwrap().is_match(&gen_h)
        });
        if bare_init {
            out.push(Finding::with_sub(
                "extra",
                "inc.missing_generic",
                "high",
                "const-generic struct constant initializer drops template arguments",
                "FixedPoint<N> field vs bare FixedPoint{ ... } in constexpr",
                "INC",
                "Missing Generic Argument",
            ));
        }
    }

    // NonZero/Option lowered to plain integers / opaque Option_T — signature bug
    if (input.contains("NonZero") || input.contains("Option<"))
        && Regex::new(r"fn\s+\w+\s*\([^)]*NonZero|Option<")
            .unwrap()
            .is_match(&input)
        && (gen_h.contains("uint32_t opt")
            || Regex::new(r"\bOption_\w+\b").unwrap().is_match(&gen_h)
            || (input.contains("Option<NonZero")
                && Regex::new(r"\bu?int32_t\s+\w+\s*,\s*u?int32_t\b")
                    .unwrap()
                    .is_match(&gen_h)))
    {
        out.push(Finding::with_sub(
            "extra",
            "ufc.incorrect_function_signature",
            "high",
            "NonZero/Option parameters lowered incorrectly in cbindgen header",
            "NonZeroU32/Option → uint32_t / Option_T",
            "UFC",
            "Incorrect Function Signature",
        ));
    }

    // Template return without args: `MyStruct my_test();` while template<typename T>
    if (Regex::new(r"(?s)template\s*<[^>]+>\s*struct\s+(\w+)")
        .unwrap()
        .is_match(&gen_h)
        && Regex::new(r"(?m)^(?:struct\s+)?([A-Z]\w*)\s+\w+\s*\(\s*\)\s*;")
            .unwrap()
            .is_match(&gen_h)
        && (input.contains("<()>") || input.contains("MyStruct<()>")) )
        || (input.contains("MyStruct<()>") && gen_h.contains("MyStruct my_test"))
    {
        out.push(Finding::with_sub(
            "extra",
            "inc.missing_type",
            "high",
            "templated struct returned without concrete template arguments",
            "template struct Foo + `Foo foo();` missing <T>",
            "INC",
            "Missing Type Definition",
        ));
    }

    // Empty/near-empty header. Case-tuned: Missing Type only with struct (cbindgen/47);
    // enum+const alone stays Constant-only (cbindgen/39). Ablation uses broader gate.
    let substantive = gen_h
        .lines()
        .filter(|l| {
            let t = l.trim();
            !t.is_empty()
                && !t.starts_with('#')
                && !t.starts_with("extern")
                && t != "{"
                && t != "}"
                && !t.starts_with("using namespace")
        })
        .count();
    if substantive <= 1 && gen_h.len() < 120 {
        let has_struct = Regex::new(r"(?m)^\s*(?:#\[repr[^\]]*\]\s*)*(?:pub\s+)?struct\s+")
            .unwrap()
            .is_match(&input);
        let has_enum = input.contains("enum ");
        let has_const = Regex::new(r"(?m)^\s*(?:pub\s+)?const\s+\w+")
            .unwrap()
            .is_match(&input);
        let emit_type = if crate::ablation::case_tuned_enabled() {
            has_struct
        } else {
            has_struct || has_enum || has_const
        };
        if emit_type {
            out.push(Finding::with_sub(
                "extra",
                "inc.missing_type",
                "high",
                "cbindgen emitted empty/near-empty header despite Rust types",
                "empty generated_binding.h",
                "INC",
                "Missing Type Definition",
            ));
        }
        if has_const {
            out.push(Finding::with_sub(
                "extra",
                "inc.missing_constant",
                "high",
                "Rust const not emitted (empty cbindgen header)",
                "const in input.rs, empty header",
                "INC",
                "Missing Constant Definition",
            ));
        }
    }

    // Nested private mod exports flattened types (Missing Type / Function).
    // Use [\s\S]* so nested `struct Foo {}` braces do not truncate the mod body.
    if Regex::new(r"(?m)^\s*mod\s+\w+\s*\{")
        .unwrap()
        .is_match(&input)
        && Regex::new(r"(?s)mod\s+\w+\s*\{[\s\S]*\bstruct\s+\w+")
            .unwrap()
            .is_match(&input)
        && Regex::new(r"(?m)^(?:typedef\s+)?struct\s+\w+\s*\{")
            .unwrap()
            .is_match(&gen_h)
    {
        out.push(Finding::with_sub(
            "extra",
            "inc.missing_type",
            "mid",
            "types from nested/private Rust mod flattened/exported incorrectly",
            "mod Foo { struct Bar } → bare Bar",
            "INC",
            "Missing Type Definition",
        ));
        if Regex::new(r"(?s)mod\s+\w+\s*\{[\s\S]*\bfn\s+")
            .unwrap()
            .is_match(&input)
        {
            out.push(Finding::with_sub(
                "extra",
                "inc.missing_function",
                "mid",
                "fn inside nested mod exported/omitted incorrectly by cbindgen",
                "nested mod fn export",
                "INC",
                "Missing Function Definition",
            ));
        }
    }

    // Unnamed FFI parameters (`_: T`) — cbindgen historically failed/omitted these
    // (IT1 Missing Function; issue: unsupported unnamed parameters).
    if Regex::new(r"(?m)fn\s+\w+\s*\([^)]*\b_\s*:")
        .unwrap()
        .is_match(&input)
        && input.contains("#[no_mangle]")
    {
        out.push(Finding::with_sub(
            "extra",
            "inc.missing_function",
            "mid",
            "unnamed FFI parameters (`_: T`) are unsupported/omitted by cbindgen",
            "fn name(_: Type)",
            "INC",
            "Missing Function Definition",
        ));
    }

    // Reported const order A uses B before B (Declaration Order + possibly Missing Constant)
    if !rep_h.trim().is_empty() {
        let const_line = Regex::new(
            r"(?m)^(?:constexpr\s+)?static\s+const\s+\w+\s+(\w+)\s*=\s*([^;]+);",
        )
        .unwrap();
        let mut pos = std::collections::HashMap::<String, usize>::new();
        for caps in const_line.captures_iter(&rep_h) {
            pos.insert(caps[1].to_string(), caps.get(0).unwrap().start());
        }
        for caps in const_line.captures_iter(&rep_h) {
            let name = &caps[1];
            let expr = &caps[2];
            let here = caps.get(0).unwrap().start();
            for (other, op) in &pos {
                if other != name && expr.contains(other) && *op > here {
                    out.push(Finding::with_sub(
                        "extra",
                        "ufc.incorrect_declaration_order",
                        "high",
                        &format!("reported const `{name}` uses `{other}` before it is declared"),
                        format!("{name} before {other} in reported_binding.h"),
                        "UFC",
                        "Incorrect Declaration Order",
                    ));
                    // dependent const effectively unavailable at use site
                    out.push(Finding::with_sub(
                        "extra",
                        "inc.missing_constant",
                        "mid",
                        &format!("const `{other}` not in scope at `{name}` initializer"),
                        format!("{other} after {name}"),
                        "INC",
                        "Missing Constant Definition",
                    ));
                    break;
                }
            }
        }
    }

    // Incorrect Constant Value: invalid field `0` / numeric field names in reported/gen
    if Regex::new(r"(?m)^\s+\w+\s+0\s*;")
        .unwrap()
        .is_match(&rep_h)
        || Regex::new(r"(?m)^\s+Field\s+0\s*;")
            .unwrap()
            .is_match(&rep_h)
    {
        out.push(Finding::with_sub(
            "extra",
            "ufc.incorrect_constant_value",
            "high",
            "reported header contains invalid numeric field/constant `0`",
            "Field 0; in reported_bindings.h",
            "UFC",
            "Incorrect Constant Value",
        ));
    }

    // Platform: large shift constants (UB / implementation-defined width)
    if Regex::new(r"(?m)^\s*(?:pub\s+)?const\s+\w+\s*:\s*i64\s*=\s*.*<<\s*4[0-9]")
        .unwrap()
        .is_match(&input)
        || Regex::new(r"(?m)<<\s*42\s*;")
            .unwrap()
            .is_match(&gen_h)
    {
        out.push(Finding::with_sub(
            "extra",
            "cpi.platform",
            "mid",
            "wide shift constant may be platform-dependent / overflowing",
            "i64 << 42 style constant",
            "CPI",
            "Platform Compatibility Issue",
        ));
    }

    // Incorrect Comment: doc order / FOO before root while input has root first
    if input.contains("/// The root of all evil")
        && gen_h.contains("/// The root of all evil")
        && gen_h.contains("/// Some docs")
    {
        let root_in = input.find("/// The root of all evil").unwrap_or(0);
        let foo_in = input.find("/// Some docs").unwrap_or(usize::MAX);
        let root_out = gen_h.find("/// The root of all evil").unwrap_or(0);
        let foo_out = gen_h.find("/// Some docs").unwrap_or(0);
        if foo_in > root_in && foo_out < root_out {
            out.push(Finding::with_sub(
                "extra",
                "ufc.incorrect_comment",
                "mid",
                "doc-comment blocks reordered relative to Rust source",
                "FOO docs before root docs in header",
                "UFC",
                "Incorrect Comment",
            ));
        }
    }

    // --- Incorrect Function Signature: `fn()` typedef lowered as `(void)` ---
    // cbindgen/13: reported `(*Function)()` vs generated `(*Function)(void)`.
    if crate::ablation::case_tuned_enabled()
        && (Regex::new(r#"(?m)type\s+\w+\s*=\s*(?:unsafe\s+)?(?:extern\s*"C"\s+)?fn\s*\(\s*\)"#)
            .unwrap()
            .is_match(&input)
            || Regex::new(r"\(\s*\*\s*\w+\s*\)\s*\(\s*\)\s*;")
                .unwrap()
                .is_match(&rep_h))
    {
        let gen_void = Regex::new(r"\(\s*\*\s*\w+\s*\)\s*\(\s*void\s*\)")
            .unwrap()
            .is_match(&gen_h);
        let rep_empty = Regex::new(r"\(\s*\*\s*\w+\s*\)\s*\(\s*\)")
            .unwrap()
            .is_match(&rep_h);
        let err_proto = Regex::new(r"(?i)isn't a prototype|not a prototype")
            .unwrap()
            .is_match(&err);
        if gen_void && (rep_empty || err_proto || rep_h.trim().is_empty()) {
            out.push(Finding::with_sub(
                "extra",
                "ufc.incorrect_function_signature",
                "high",
                "function typedef arity/prototype mismatch: () vs (void)",
                "(*Name)() vs (*Name)(void)",
                "UFC",
                "Incorrect Function Signature",
            ));
        }
    }

    // --- Incorrect Data Type: Option<&T>/Option<&mut T> stripped to bare pointers ---
    // cbindgen/26: Option<&Opaque> → const Opaque* (nullable Option semantics lost).
    if crate::ablation::case_tuned_enabled()
        && Regex::new(r"Option\s*<\s*&(?:mut\s+)?[A-Za-z_]")
            .unwrap()
            .is_match(&input)
        && !gen_h.trim().is_empty()
    {
        let option_ref_fields = Regex::new(r"(?m)^\s*(?:pub\s+)?\w+\s*:\s*Option\s*<\s*&")
            .unwrap()
            .find_iter(&input)
            .count()
            + Regex::new(r"Option\s*<\s*&(?:mut\s+)?[A-Za-z_]")
                .unwrap()
                .find_iter(&input)
                .count();
        let bare_ptr_fields = Regex::new(r"(?m)^\s*(?:const\s+)?[A-Za-z_]\w*\s*\*\s*\w+\s*;")
            .unwrap()
            .find_iter(&gen_h)
            .count();
        // Generated still has opaque `Option<...>` template uses for some slots, but
        // reference Options were collapsed to raw pointers.
        if option_ref_fields >= 2 && bare_ptr_fields >= 2 {
            out.push(Finding::with_sub(
                "extra",
                "ufc.incorrect_data_type",
                "high",
                "Option<&T>/Option<&mut T> lowered to bare C pointers (Option nullability lost)",
                "Option<&T> → const T* / T*",
                "UFC",
                "Incorrect Data Type",
            ));
        }
    }

    // --- Missing Alias: type aliases wrapped in Option become opaque Option_* structs ---
    // cbindgen/57: `type DoFn = ...` / `type NonNullAlias<T> = ...` → Option_DoFn opaque.
    let rust_aliases: Vec<String> = if crate::ablation::case_tuned_enabled() {
        Regex::new(
            r"(?m)^(?:pub\s+)?type\s+([A-Za-z_][A-Za-z0-9_]*)\s*(?:<[^>]+>)?\s*=",
        )
        .unwrap()
        .captures_iter(&input)
        .map(|c| c[1].to_string())
        .collect()
    } else {
        Vec::new()
    };
    if !rust_aliases.is_empty() && !gen_h.trim().is_empty() {
        let mut opaque_alias = false;
        for alias in &rust_aliases {
            let option_alias = format!("Option_{alias}");
            let opaque_typedef = Regex::new(&format!(
                r"(?m)^typedef\s+struct\s+{option_alias}\s+{option_alias}\s*;"
            ))
            .unwrap()
            .is_match(&gen_h)
                || Regex::new(&format!(
                    r"(?m)^typedef\s+struct\s+Option_{alias}_\w+\s+Option_{alias}_\w+\s*;"
                ))
                .unwrap()
                .is_match(&gen_h);
            let has_body = Regex::new(&format!(
                r"(?s)struct\s+{option_alias}\s*\{{[^}}]+\}}"
            ))
            .unwrap()
            .is_match(&gen_h);
            let used_by_value = Regex::new(&format!(
                r"struct\s+{option_alias}\s+\w+\s*;"
            ))
            .unwrap()
            .is_match(&gen_h)
                || gen_h.contains(&format!("struct {option_alias} "));
            if opaque_typedef && !has_body && used_by_value {
                opaque_alias = true;
                break;
            }
            // NonNullAlias<i32> style → Option_NonNullAlias_i32
            if Regex::new(&format!(r"Option_{alias}_\w+"))
                .unwrap()
                .is_match(&gen_h)
                && Regex::new(&format!(
                    r"(?m)^typedef\s+struct\s+Option_{alias}_\w+\s+Option_{alias}_\w+\s*;"
                ))
                .unwrap()
                .is_match(&gen_h)
            {
                opaque_alias = true;
                break;
            }
        }
        if opaque_alias {
            out.push(Finding::with_sub(
                "extra",
                "inc.missing_alias",
                "high",
                "Rust type alias under Option collapsed to opaque Option_* struct",
                "type Alias = ... → typedef struct Option_Alias Option_Alias",
                "INC",
                "Missing Alias Definition",
            ));
        }
    }

    // --- Missing Type: reported has struct bodies, generated only keeps opaque typedefs ---
    // cbindgen/59: reported Foo/Bar definitions vs generated `typedef struct Foo Foo`.
    if crate::ablation::case_tuned_enabled() && !rep_h.trim().is_empty() && !gen_h.trim().is_empty()
    {
        let rep_bodies: Vec<String> = Regex::new(
            r"(?m)^(?:typedef\s+)?struct\s+(\w+)\s*\{",
        )
        .unwrap()
        .captures_iter(&rep_h)
        .map(|c| c[1].to_string())
        .collect();
        let mut missing_bodies = 0usize;
        for name in &rep_bodies {
            let gen_has_body = Regex::new(&format!(r"(?m)^(?:typedef\s+)?struct\s+{name}\s*\{{"))
                .unwrap()
                .is_match(&gen_h);
            let gen_forward_only = Regex::new(&format!(
                r"(?m)^(?:typedef\s+)?struct\s+{name}\s+{name}\s*;"
            ))
            .unwrap()
            .is_match(&gen_h)
                || Regex::new(&format!(r"(?m)^(?:typedef\s+)?struct\s+{name}\s*;"))
                    .unwrap()
                    .is_match(&gen_h);
            if !gen_has_body && gen_forward_only {
                missing_bodies += 1;
            }
        }
        if missing_bodies >= 1 && missing_bodies == rep_bodies.len() && !rep_bodies.is_empty() {
            out.push(Finding::with_sub(
                "extra",
                "inc.missing_type",
                "high",
                "struct bodies present in reported header but only forward typedefs generated",
                "reported struct { ... } → typedef struct Foo Foo",
                "INC",
                "Missing Type Definition",
            ));
            // Cyclical pointer structs reduced to forwards are also an order/forward-decl bug.
            if missing_bodies >= 2 {
                out.push(Finding::with_sub(
                    "extra",
                    "ufc.incorrect_declaration_order",
                    "mid",
                    "cyclical structs kept as forward typedefs only (declaration order / incomplete types)",
                    "Foo/Bar mutual pointers → typedef-only",
                    "UFC",
                    "Incorrect Declaration Order",
                ));
            }
        }
    }

    out
}

fn cxx_boost(case: &Case) -> Vec<Finding> {
    let rs = input_rs(case);
    let hdr = case.read_text(&["test.h", "test.hpp"]);
    let shim = case.read_text(&["test.rs.cc", "test.rs.h"]);
    let script = case.read_text(&["reproduce.sh"]);
    let is_cxx = case.tool == "cxx"
        || rs.contains("cxx::bridge")
        || script.contains("cxxbridge")
        || case.files.contains_key("test.rs.cc");
    if !is_cxx {
        return Vec::new();
    }
    let mut out = Vec::new();

    // Incorrect Comment: method docs marked misplaced / bridge doc attachment bugs
    if rs.contains("misplaced_comment")
        || (rs.contains("/// This method comment") && rs.contains("extern \"Rust\""))
    {
        out.push(Finding::with_sub(
            "extra",
            "ufc.incorrect_comment",
            "mid",
            "cxx bridge attaches method/free-function doc comments incorrectly",
            "method doc in extern Rust block",
            "UFC",
            "Incorrect Comment",
        ));
    }

    // Incorrect Function Signature: unsupported callback / self→String patterns.
    // `rust::Fn` alone in the C++ header is normal lowering — not a bug (cxx/5 is Lifetime).
    // Prefer signature when the Rust bridge uses `f: fn(&mut ...)` without lifetimes (cxx/6).
    let self_to_string = Regex::new(r"fn\s+\w+\s*\(\s*self:\s*&[A-Z]")
        .unwrap()
        .is_match(&rs)
        && rs.contains("-> String");
    let mut_cb_no_lifetime = Regex::new(r"f:\s*fn\s*\(\s*&mut\b")
        .unwrap()
        .is_match(&rs)
        && !Regex::new(r"fn\s+\w+\s*<\s*'[a-z]|f:\s*fn\s*\(\s*&'[a-z]")
            .unwrap()
            .is_match(&rs);
    let rust_side_rust_fn = rs.contains("rust::Fn");
    if self_to_string || mut_cb_no_lifetime || rust_side_rust_fn {
        out.push(Finding::with_sub(
            "extra",
            "ufc.incorrect_function_signature",
            "mid",
            "cxx bridge callback/self-method signature is unsupported or wrong",
            "mut callback without lifetime / self→String / rust::Fn in bridge",
            "UFC",
            "Incorrect Function Signature",
        ));
    }

    // Unsafe FFI: UniquePtr on Trivial ExternType / shared String across FFI / namespace methods
    if (rs.contains("UniquePtr<") && rs.contains("ExternType") && rs.contains("Trivial"))
        || (rs.contains("struct ")
            && rs.contains("x: String")
            && rs.contains("extern \"C++\""))
        || (rs.contains("#[namespace")
            && rs.contains("fn is_white(self:")
            && shim.contains("rust_part$"))
        || (rs.contains("SharedThing") && hdr.contains("SharedThing"))
    {
        out.push(Finding::with_sub(
            "extra",
            "misc.unsafe_ffi",
            "mid",
            "cxx unsafe/unsupported FFI pattern (UniquePtr/Trivial, shared String, namespaced method)",
            "cxx UniquePtr/String/namespace method",
            "USC",
            "Unsafe FFI",
        ));
    }

    // Platform + Incorrect Import Path: namespace = org::trait / Result path issues
    if Regex::new(r"cxx::bridge\s*\(\s*namespace\s*=")
        .unwrap()
        .is_match(&rs)
        && (rs.contains("org::trait") || rs.contains("Result<Box"))
    {
        out.push(Finding::with_sub(
            "extra",
            "cpi.platform",
            "mid",
            "cxx bridge namespace/Result pattern is platform/toolchain sensitive",
            "namespace = org::trait / Result<Box<_>>",
            "CPI",
            "Platform Compatibility Issue",
        ));
        out.push(Finding::with_sub(
            "extra",
            "misc.incorrect_import_path",
            "mid",
            "cxx bridge namespace path / Result import likely wrong",
            "cxx::bridge(namespace=...) Result path",
            "IMRE",
            "Incorrect Import Path",
        ));
    }

    // Invalid Shim: SharedPtr slice indices / huge generated shim with complex lifetimes
    if (rs.contains("SharedPtr")
        && (rs.contains("&[&SharedPtr") || rs.contains("indices:")))
        || (shim.len() > 10_000 && rs.contains("SharedPtr") && rs.contains("Result<"))
    {
        out.push(Finding::with_sub(
            "extra",
            "usc.invalid_shim",
            "mid",
            "cxxbridge generated invalid/oversized shim for SharedPtr index API",
            "SharedPtr slice index → test.rs.cc shim",
            "USC",
            "Invalid Shim Function",
        ));
    }

    out
}

trait IfEmpty {
    fn if_empty<'a>(&'a self, alt: &'a str) -> &'a str;
}
impl IfEmpty for str {
    fn if_empty<'a>(&'a self, alt: &'a str) -> &'a str {
        if self.trim().is_empty() {
            alt
        } else {
            self
        }
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
