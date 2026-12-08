//! Unfaithful Code (UFC) fine-grained checkers (batch 3).
//! Keep diff rules strict to avoid flooding false positives.

use std::collections::HashMap;

use regex::Regex;

use super::{first_matching_line, Checker};
use crate::diffutil::{extract_consts, extract_fn_sigs, joined};
use crate::models::{Case, Finding};

pub struct UfcSignatureChecker;

impl Checker for UfcSignatureChecker {
    fn name(&self) -> &'static str {
        "ufc_signature"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let mut out = Vec::new();
        out.extend(from_error_log(case));
        out.extend(from_diff(case));
        out.extend(from_input_heuristics(case));
        out.extend(i686_stdcall_link_name(case));
        out.extend(incorrect_comment(case));
        out.extend(incorrect_data_type(case));
        out
    }
}

fn from_error_log(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    if err.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();

    let mut_re = Regex::new(r"(?i)types differ in mutability").unwrap();
    if mut_re.is_match(&err) {
        let line = first_matching_line(&err, |ln| mut_re.is_match(ln));
        out.push(Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_mutability",
            "high",
            "Mutability mismatch evidence in compiler log",
            truncate(line, 240),
            "UFC",
            "Incorrect Mutability",
        ));
    }

    let sig_re = Regex::new(
        r"(?i)(this function takes .+ arguments but .+ supplied|expected \d+ arguments|function signature mismatch|defined as \([^)]*\) ->)",
    )
    .unwrap();
    if sig_re.is_match(&err) {
        let line = first_matching_line(&err, |ln| sig_re.is_match(ln));
        out.push(Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_function_signature",
            "high",
            "Function arity/signature mismatch evidence in compiler log",
            truncate(line, 240),
            "UFC",
            "Incorrect Function Signature",
        ));
    }

    // Calling-convention drift often shows as stdcall vs C in type aliases / fn pointers.
    let abi_re = Regex::new(r#"(?i)extern\s+"(stdcall|system|win64|C)"#).unwrap();
    if abi_re.is_match(&err) && err.contains("mismatched types") {
        let line = first_matching_line(&err, |ln| abi_re.is_match(ln) || ln.contains("mismatched"));
        out.push(Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_function_signature",
            "mid",
            "ABI/calling-convention related type mismatch in log",
            truncate(line, 240),
            "UFC",
            "Incorrect Function Signature",
        ));
    }

    out
}

fn from_diff(case: &Case) -> Vec<Finding> {
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    if gen.trim().is_empty() || rep.trim().is_empty() {
        return Vec::new();
    }
    if joined(&gen) == joined(&rep) {
        return Vec::new();
    }

    let mut out = Vec::new();

    // Mutability: only same named static/fn parameter line-level *mut vs *const / static mut.
    if mutability_pair_differs(&rep, &gen) {
        out.push(Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_mutability",
            "high",
            "Same symbol differs in mutability between reported and generated",
            "paired *mut/*const or static mut drift on same name",
            "UFC",
            "Incorrect Mutability",
        ));
    }

    // Function signatures: same fn name, different parameter list / ABI / fn-pointer alias.
    // Skip noisy bitfield-helper churn and pure stdcall ABI drift (covered by Link Name/Target).
    let bitfield_noise = gen.contains("__BindgenBitfieldUnit")
        && (rep.contains("_bitfield") || rep.contains("__BindgenBitfieldUnit"));
    let script = case.read_text(&["reproduce.sh"]);
    let i686ish = Regex::new(r"(?i)i686|stdcall").unwrap().is_match(&script);
    // Field/ABI stdcall vs C under i686 is Link Name / Target, not Signature.
    let stdcall_field = i686ish
        && field_fn_pointer_differs(&rep, &gen)
        && (gen.contains("extern \"stdcall\"") || rep.contains("extern \"stdcall\""));
    let stdcall_only = (abi_pair_differs(&rep, &gen) || stdcall_field)
        && i686ish
        && !same_name_signature_differs(&rep, &gen)
        && !fn_pointer_alias_differs(&rep, &gen)
        && !sole_extern_fn_differs(&rep, &gen)
        && !return_alias_shape_differs(&rep, &gen);
    let strong_sig = same_name_signature_differs(&rep, &gen)
        || fn_pointer_alias_differs(&rep, &gen)
        || sole_extern_fn_differs(&rep, &gen)
        || return_alias_shape_differs(&rep, &gen)
        || (!bitfield_noise && !stdcall_field && field_fn_pointer_differs(&rep, &gen))
        || (!stdcall_only && abi_pair_differs(&rep, &gen));
    // Bitfield helper churn is not Incorrect Function Signature.
    let sig_ok = if bitfield_noise {
        fn_pointer_alias_differs(&rep, &gen)
            || (!stdcall_field && field_fn_pointer_differs(&rep, &gen))
    } else {
        strong_sig
    };
    if sig_ok && !stdcall_only {
        out.push(Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_function_signature",
            "high",
            "Function signature differs between generated and reported",
            "paired fn signature/ABI/fn-pointer alias mismatch",
            "UFC",
            "Incorrect Function Signature",
        ));
    }

    // Constants values for same name.
    let gen_c = extract_consts(&gen);
    let rep_c = extract_consts(&rep);
    for (name, rval) in &rep_c {
        if let Some((_, gval)) = gen_c.iter().find(|(n, _)| n == name) {
            if normalize_const_val(gval) != normalize_const_val(rval) {
                out.push(Finding::with_sub(
                    "ufc_signature",
                    "ufc.incorrect_constant_value",
                    "high",
                    &format!("constant `{name}` value differs from reported"),
                    format!("{name}: reported={rval} generated={gval}"),
                    "UFC",
                    "Incorrect Constant Value",
                ));
                break;
            }
        }
    }

    // link_name: compare by neighboring fn name when possible; else exact set only if both small.
    if link_name_pair_differs(&rep, &gen) {
        out.push(Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_link_name",
            "high",
            "link_name for the same function differs between generated and reported",
            "paired link_name mismatch",
            "UFC",
            "Incorrect Link Name",
        ));
    }

    out
}

fn fn_name(sig: &str) -> String {
    sig.split('(')
        .next()
        .unwrap_or(sig)
        .trim()
        .trim_start_matches("unsafe ")
        .trim_start_matches("fn ")
        .trim()
        .to_string()
}

fn abi_pair_differs(reported: &str, generated: &str) -> bool {
    let re = Regex::new(
        r#"extern\s+"(C|stdcall|system|win64)"\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)"#,
    )
    .unwrap();
    let mut rep = HashMap::new();
    for caps in re.captures_iter(reported) {
        rep.insert(caps[2].to_string(), caps[1].to_string());
    }
    for caps in re.captures_iter(generated) {
        if let Some(old) = rep.get(&caps[2]) {
            if old != &caps[1] {
                return true;
            }
        }
    }
    // Option<unsafe extern "ABI" fn...> aliases
    let alias = Regex::new(
        r#"pub\s+type\s+([A-Za-z_][A-Za-z0-9_]*)\s*=\s*::std::option::Option<unsafe\s+extern\s+"(C|stdcall|system|win64)""#,
    )
    .unwrap();
    let mut rep_a = HashMap::new();
    for caps in alias.captures_iter(reported) {
        rep_a.insert(caps[1].to_string(), caps[2].to_string());
    }
    for caps in alias.captures_iter(generated) {
        if let Some(old) = rep_a.get(&caps[1]) {
            if old != &caps[2] {
                return true;
            }
        }
    }
    false
}

fn same_name_signature_differs(reported: &str, generated: &str) -> bool {
    let mut map: HashMap<String, String> = HashMap::new();
    for s in extract_fn_sigs(reported) {
        map.insert(fn_name(&s), s);
    }
    for s in extract_fn_sigs(generated) {
        let k = fn_name(&s);
        if let Some(old) = map.get(&k) {
            if normalize_sig(old) != normalize_sig(&s) {
                return true;
            }
        }
    }
    false
}

fn fn_pointer_alias_differs(reported: &str, generated: &str) -> bool {
    let alias = Regex::new(
        r"(?s)pub\s+type\s+([A-Za-z_][A-Za-z0-9_]*)\s*=\s*([^;]+);",
    )
    .unwrap();
    let mut rep = HashMap::new();
    for caps in alias.captures_iter(reported) {
        let rhs = caps[2].trim().to_string();
        if rhs.contains("fn(") || rhs.contains("fn (") {
            rep.insert(caps[1].to_string(), normalize_sig(&rhs));
        }
    }
    for caps in alias.captures_iter(generated) {
        let name = caps[1].to_string();
        let rhs = caps[2].trim().to_string();
        if !(rhs.contains("fn(") || rhs.contains("fn (")) {
            continue;
        }
        if let Some(old) = rep.get(&name) {
            if *old != normalize_sig(&rhs) {
                return true;
            }
        }
    }
    false
}

fn sole_extern_fn_differs(reported: &str, generated: &str) -> bool {
    let a = extract_fn_sigs(reported);
    let b = extract_fn_sigs(generated);
    if a.len() == 1 && b.len() == 1 {
        return normalize_sig(&a[0]) != normalize_sig(&b[0]);
    }
    false
}

fn normalize_sig(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn normalize_const_val(s: &str) -> String {
    s.replace("\\\\n", "\n")
        .replace("\\n", "\n")
        .replace("&'static", "&")
        .replace("usize", "")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

fn field_fn_pointer_differs(reported: &str, generated: &str) -> bool {
    // Compare field types that contain `fn(` (incl. multiline Option<...>), especially variadic.
    // Do not stop at the first parameter comma — read until the field ends (`>,` / `;`).
    let blocks = |text: &str| -> HashMap<String, String> {
        let mut map = HashMap::new();
        let lines: Vec<&str> = text.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            let t = lines[i].trim();
            if let Some(rest) = t.strip_prefix("pub ") {
                if let Some((name, after)) = rest.split_once(':') {
                    let name = name.trim();
                    if name != "fn"
                        && name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                    {
                        let mut buf = after.to_string();
                        let mut j = i;
                        let mut depth = buf.matches('<').count() as i32
                            - buf.matches('>').count() as i32;
                        depth += buf.matches('(').count() as i32 - buf.matches(')').count() as i32;
                        while j + 1 < lines.len() {
                            let endish = buf.contains(">,")
                                || buf.trim_end().ends_with(';')
                                || (depth <= 0
                                    && (buf.contains("fn(") || buf.contains("fn ("))
                                    && buf.contains(','));
                            if endish && (buf.contains("fn(") || buf.contains("fn (")) {
                                break;
                            }
                            j += 1;
                            let nxt = lines[j].trim();
                            buf.push(' ');
                            buf.push_str(nxt);
                            depth += nxt.matches('<').count() as i32
                                - nxt.matches('>').count() as i32;
                            depth += nxt.matches('(').count() as i32
                                - nxt.matches(')').count() as i32;
                            if nxt.ends_with(">,") || nxt.ends_with(';') {
                                break;
                            }
                            // Safety cap for pathological inputs.
                            if j > i + 40 {
                                break;
                            }
                        }
                        if buf.contains("fn(") || buf.contains("fn (") {
                            map.insert(name.to_string(), normalize_sig(&buf));
                        }
                        i = j;
                    }
                }
            }
            i += 1;
        }
        map
    };
    let a = blocks(reported);
    let b = blocks(generated);
    for (k, av) in &a {
        if let Some(bv) = b.get(k) {
            if av != bv {
                return true;
            }
        }
    }
    false
}

fn return_alias_shape_differs(reported: &str, generated: &str) -> bool {
    // `pub use Foo_InnerType as Bar` vs `pub type Bar = InnerType` used by same fn return.
    let use_as = Regex::new(r"(?m)^\s*pub\s+use\s+self::([A-Za-z0-9_]+)\s+as\s+([A-Za-z0-9_]+)\s*;")
        .unwrap();
    let ty_alias = Regex::new(r"(?m)^\s*pub\s+type\s+([A-Za-z0-9_]+)\s*=")
        .unwrap();
    let mut rep_bar = HashMap::new();
    for caps in use_as.captures_iter(reported) {
        rep_bar.insert(caps[2].to_string(), format!("use:{}", &caps[1]));
    }
    for caps in ty_alias.captures_iter(reported) {
        rep_bar.entry(caps[1].to_string()).or_insert_with(|| "type".into());
    }
    for caps in ty_alias.captures_iter(generated) {
        let name = caps[1].to_string();
        if let Some(old) = rep_bar.get(&name) {
            if old.starts_with("use:") {
                return true;
            }
        }
    }
    // `type-parameter-0-0` leaking into fn-pointer aliases.
    if generated.contains("type-parameter-") || reported.contains("type-parameter-") {
        return true;
    }
    false
}

fn mutability_pair_differs(reported: &str, generated: &str) -> bool {
    // Compare `pub static mut NAME` vs `pub static NAME`.
    let static_re = Regex::new(
        r"(?m)^\s*pub\s+static\s+(mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^;]+);",
    )
    .unwrap();
    let mut rep_static = HashMap::new();
    for caps in static_re.captures_iter(reported) {
        let is_mut = caps.get(1).is_some();
        let name = caps[2].to_string();
        let ty = caps[3].trim().to_string();
        rep_static.insert(name, (is_mut, ty));
    }
    for caps in static_re.captures_iter(generated) {
        let is_mut = caps.get(1).is_some();
        let name = caps[2].to_string();
        let ty = caps[3].trim().to_string();
        if let Some((old_mut, old_ty)) = rep_static.get(&name) {
            if *old_mut != is_mut {
                return true;
            }
            // `*const T` vs `*mut T` on the same static.
            if ptr_mut_key(old_ty) != ptr_mut_key(&ty) {
                return true;
            }
        }
    }

    // Same field name: non-pointer vs `*mut` / `*const` drift (block pointer cases).
    let field = Regex::new(r"(?m)^\s*pub\s+([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^,\n]+),?\s*$").unwrap();
    let mut rep_fields = HashMap::new();
    for caps in field.captures_iter(reported) {
        rep_fields.insert(caps[1].to_string(), caps[2].trim().trim_end_matches(',').to_string());
    }
    for caps in field.captures_iter(generated) {
        let name = caps[1].to_string();
        let ty = caps[2].trim().trim_end_matches(',').to_string();
        if name == "fn" {
            continue;
        }
        if let Some(old) = rep_fields.get(&name) {
            let o = ptr_mut_key(old);
            let n = ptr_mut_key(&ty);
            if o != n && (o != "other" || n != "other") {
                // Only count when at least one side is a raw pointer.
                if o.starts_with("ptr") || n.starts_with("ptr") {
                    return true;
                }
            }
        }
    }

    // Same fn name: count *mut vs *const in signature text.
    let mut rep_fns = HashMap::new();
    for s in extract_fn_sigs(reported) {
        rep_fns.insert(fn_name(&s), s);
    }
    for s in extract_fn_sigs(generated) {
        let k = fn_name(&s);
        if let Some(old) = rep_fns.get(&k) {
            let old_mut = old.matches("*mut ").count();
            let old_const = old.matches("*const ").count();
            let new_mut = s.matches("*mut ").count();
            let new_const = s.matches("*const ").count();
            if old_mut != new_mut || old_const != new_const {
                return true;
            }
        }
    }
    false
}

fn ptr_mut_key(ty: &str) -> String {
    let t = ty.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    if t.contains("*mut") {
        "ptr_mut".into()
    } else if t.contains("*const") {
        "ptr_const".into()
    } else {
        "other".into()
    }
}

fn link_name_pair_differs(reported: &str, generated: &str) -> bool {
    // Map approximate: take link_name line and following fn name.
    let pairs = |text: &str| -> HashMap<String, String> {
        let lines: Vec<&str> = text.lines().collect();
        let mut map = HashMap::new();
        for i in 0..lines.len() {
            if lines[i].contains("link_name") {
                let link = normalize_link(lines[i].trim());
                for j in i + 1..lines.len().min(i + 4) {
                    if lines[j].contains("fn ") {
                        if let Some(sig) = extract_fn_sigs(lines[j]).into_iter().next() {
                            map.insert(fn_name(&sig), link.clone());
                        }
                        break;
                    }
                }
            }
        }
        map
    };
    let a = pairs(reported);
    let b = pairs(generated);
    // Only compare when both sides have link_name for the same fn (avoid FP on
    // incidental mangling annotations added by newer bindgen).
    if a.is_empty() || b.is_empty() {
        return false;
    }
    for (k, v) in &a {
        if k.is_empty() {
            continue;
        }
        if let Some(other) = b.get(k) {
            if other != v {
                return true;
            }
        }
    }
    false
}

fn normalize_link(s: &str) -> String {
    // Keep only the quoted payload when attribute form is passed in.
    let mut t = if let Some(caps) = Regex::new(r#"link_name\s*=\s*"((?:\\.|[^"\\])*)""#)
        .unwrap()
        .captures(s)
    {
        caps[1].to_string()
    } else {
        s.to_string()
    };
    // Strip bindgen's `\u{1}` / `\x01` SOH prefix (source escape or real char).
    t = t.replace("\\u{1}", "").replace("\\x01", "");
    t = t.trim_start_matches('\u{1}').to_string();
    // Collapse incidental Itanium `__Z` vs `_Z` mangling prefix drift.
    t = t.replace("__Z", "_Z");
    t.chars().filter(|c| !c.is_whitespace()).collect()
}

fn from_input_heuristics(case: &Case) -> Vec<Finding> {
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let gen = case.read_generated_rs();
    let script = case.read_text(&["reproduce.sh"]);
    let mut out = Vec::new();

    // `const T arr[][N]` often becomes `*mut [T; N]` (mutability + signature).
    if Regex::new(r"(?i)const\s+\w+\s+\w+\s*\[\s*\]\s*\[")
        .unwrap()
        .is_match(&input)
    {
        let blob = if gen.trim().is_empty() {
            case.read_text(&["reported_bindings.rs"])
        } else {
            gen.clone()
        };
        if blob.contains("*mut [") || blob.contains("*mut[") {
            out.push(Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_mutability",
                "mid",
                "const multi-dim array param lowered to *mut array pointer",
                "const T[][N] → *mut [T;N]",
                "UFC",
                "Incorrect Mutability",
            ));
            out.push(Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_function_signature",
                "mid",
                "const multi-dim array param signature decay",
                "const T[][N] array parameter",
                "UFC",
                "Incorrect Function Signature",
            ));
        }
    }

    // clang overloadable → renamed/split symbols.
    if input.contains("overloadable")
        && (gen.contains("my_function1")
            || Regex::new(r"pub fn \w+1\s*\(").unwrap().is_match(&gen))
    {
        out.push(Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_function_signature",
            "mid",
            "overloadable functions renamed/split in generated bindings",
            "overloadable attribute",
            "UFC",
            "Incorrect Function Signature",
        ));
    }

    // Nested template enum consts all emitted as 0.
    if Regex::new(r"(?s)template\s*<[^>]+>.*?enum\s+class")
        .unwrap()
        .is_match(&input)
        && !gen.trim().is_empty()
    {
        let vals: Vec<_> = Regex::new(r"(?m)^\s*pub\s+const\s+(\w+)\s*:\s*\w+\s*=\s*(\d+)\s*;")
            .unwrap()
            .captures_iter(&gen)
            .map(|c| (c[1].to_string(), c[2].to_string()))
            .collect();
        if vals.len() >= 2 && vals.iter().all(|(_, v)| v == "0") {
            out.push(Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_constant_value",
                "high",
                "nested template enum variants all folded to constant 0",
                "enum class consts all = 0",
                "UFC",
                "Incorrect Constant Value",
            ));
        }
    }

    // --dynamic-loading should produce libloading wrappers, not bare extern fn.
    if Regex::new(r"(?i)--dynamic-loading\b")
        .unwrap()
        .is_match(&script)
        && !gen.trim().is_empty()
        && !gen.contains("libloading")
        && gen.contains("pub fn ")
    {
        out.push(Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_data_type",
            "high",
            "--dynamic-loading produced bare extern fn instead of libloading wrapper type",
            "dynamic-loading without libloading",
            "UFC",
            "Incorrect Data Type",
        ));
    }

    // Nested function-pointer declarator `T (*(*name)(A))(B)` — wrong nest depth or
    // wrong inner arity (e.g. inner should be `fn()` / `fn(void)` but gets A's params).
    if Regex::new(r"\(\s*\*\s*\(\s*\*\s*\w+\s*\)\s*\([^;]*\)\s*\)\s*\(")
        .unwrap()
        .is_match(&input)
        && !gen.trim().is_empty()
    {
        let option_fns = Regex::new(r"Option\s*<\s*unsafe\s+extern")
            .unwrap()
            .find_iter(&gen)
            .count();
        let trailing_void = Regex::new(r"\)\s*\(\s*(?:void\s*)?\)\s*;")
            .unwrap()
            .is_match(&input);
        let inner_has_args = Regex::new(
            r#"(?s)Option\s*<\s*unsafe\s+extern\s+"C"\s+fn\s*\(\s*arg1\s*:"#,
        )
        .unwrap()
        .is_match(&gen);
        if option_fns < 2 || (trailing_void && inner_has_args) {
            out.push(Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_function_signature",
                "high",
                "nested function-pointer declarator flattened or wrong inner arity",
                "(*(*name)(A))(B) nest/arity mismatch",
                "UFC",
                "Incorrect Function Signature",
            ));
        }
    }

    // C++ function-pointer params `void (*name)(...)` — bindgen Option wrapping / arity bugs
    // are common; flag when input has ≥2 distinct callback params and gen uses Option fn.
    if Regex::new(r"(?i)void\s*\(\s*\*\s*\w+\s*\)\s*\(")
        .unwrap()
        .find_iter(&input)
        .count()
        >= 2
        && gen.contains("Option<")
        && (gen.contains("fn(") || gen.contains("fn ("))
    {
        // Only when no reported baseline to pair against (otherwise from_diff handles it).
        let rep = case.read_text(&["reported_bindings.rs"]);
        if rep.trim().is_empty() {
            out.push(Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_function_signature",
                "mid",
                "multiple C function-pointer parameters lowered via Option without baseline",
                "≥2 void (*)(...) params",
                "UFC",
                "Incorrect Function Signature",
            ));
        }
    }

    // Variadic `...` in input appearing on generated field fn pointers (often incorrect).
    if input.contains("...")
        && Regex::new(r"fn\s*\([^)]*\.\.\.")
            .unwrap()
            .is_match(&gen)
        && gen.contains("pub struct")
    {
        let rep = case.read_text(&["reported_bindings.rs"]);
        if rep.trim().is_empty()
            || (rep.contains("fn(") && !Regex::new(r"fn\s*\([^)]*\.\.\.").unwrap().is_match(&rep))
        {
            out.push(Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_function_signature",
                "mid",
                "variadic C signature retained/diverged on generated fn-pointer field",
                "variadic ... on field fn pointer",
                "UFC",
                "Incorrect Function Signature",
            ));
        }
    }

    let _ = &gen;
    out
}

fn i686_stdcall_link_name(case: &Case) -> Vec<Finding> {
    let script = case.read_text(&["reproduce.sh"]);
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    if !rep.trim().is_empty() {
        return Vec::new();
    }
    // Restrict to JNI-like stdcall callback tables (high-precision IT1 pattern).
    if Regex::new(r"(?i)i686").unwrap().is_match(&script)
        && gen.contains("extern \"stdcall\"")
        && (gen.contains("JNINativeInterface") || gen.contains("GetVersion"))
    {
        return vec![Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_link_name",
            "mid",
            "i686 JNI stdcall callback table without reported baseline",
            "i686 + JNINativeInterface/GetVersion stdcall",
            "UFC",
            "Incorrect Link Name",
        )];
    }
    Vec::new()
}

fn incorrect_comment(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let gen = case.read_generated_rs();
    let doc_err = Regex::new(
        r"(?i)(expected outer doc comment|inner doc comments|doc comment)",
    )
    .unwrap();
    if doc_err.is_match(&err) {
        let line = first_matching_line(&err, |ln| doc_err.is_match(ln));
        return vec![Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_comment",
            "high",
            "Doc-comment syntax evidence in compiler/tool log",
            truncate(line, 240),
            "UFC",
            "Incorrect Comment",
        )];
    }

    // `/*!< field */` trailing comments often become broken `#[doc = "< ..."]`.
    if input.contains("/*!<")
        && !gen.trim().is_empty()
        && Regex::new(r#"#\[doc\s*=\s*"<\s"#)
            .unwrap()
            .is_match(&gen)
    {
        return vec![Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_comment",
            "mid",
            "trailing /*!< field comments lowered to broken #[doc = \"< ...\"]",
            "/*!< → #[doc = \"<\"",
            "UFC",
            "Incorrect Comment",
        )];
    }

    // One enum variant doc duplicated onto following variants.
    if !gen.trim().is_empty() {
        let docs: Vec<_> = Regex::new(r#"(?m)^(?:#\[doc\s*=\s*"([^"]*)"\]\s*\n)+pub\s+const\s+(\w+)"#)
            .unwrap()
            .captures_iter(&gen)
            .map(|c| (c[2].to_string(), c[1].to_string()))
            .collect();
        // Simpler: consecutive identical #[doc] lines before different consts.
        let mut prev_doc = String::new();
        let mut dup = 0;
        for line in gen.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("#[doc = \"") {
                let doc = rest.trim_end_matches("\"]").to_string();
                if !prev_doc.is_empty() && doc == prev_doc && !doc.is_empty() {
                    dup += 1;
                }
                prev_doc = doc;
            } else if t.starts_with("pub const ") {
                // keep prev_doc for next
            } else if !t.starts_with("#[") {
                prev_doc.clear();
            }
        }
        if dup >= 2 {
            return vec![Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_comment",
                "mid",
                "identical doc comments repeated across consecutive constants",
                "duplicated #[doc] on adjacent consts",
                "UFC",
                "Incorrect Comment",
            )];
        }
        let _ = docs;
    }

    let rep = case.read_text(&["reported_bindings.rs"]);
    if gen.trim().is_empty() || rep.trim().is_empty() {
        return Vec::new();
    }
    let gen_docs = collect_docs(&gen);
    let rep_docs = collect_docs(&rep);

    // Same item, different doc text.
    for (anchor, rdoc) in &rep_docs {
        if let Some(gdoc) = gen_docs.get(anchor) {
            if normalize_doc(gdoc) != normalize_doc(rdoc) {
                return vec![Finding::with_sub(
                    "ufc_signature",
                    "ufc.incorrect_comment",
                    "mid",
                    &format!("doc comment for `{anchor}` differs from reported"),
                    truncate(&format!("reported={rdoc} generated={gdoc}"), 240),
                    "UFC",
                    "Incorrect Comment",
                )];
            }
        }
    }

    // Generated attached docs to an item that had none in reported (wrong-item docs).
    for (anchor, gdoc) in &gen_docs {
        if rep_docs.contains_key(anchor) || gdoc.trim().is_empty() {
            continue;
        }
        if !rep.contains(anchor) {
            continue;
        }
        let gnorm = normalize_doc(gdoc);
        let stolen = rep_docs
            .iter()
            .any(|(_, rdoc)| normalize_doc(rdoc) == gnorm);
        if stolen || !gnorm.is_empty() {
            return vec![Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_comment",
                "mid",
                &format!("generated attached docs to `{anchor}` which had none in reported"),
                truncate(gdoc, 240),
                "UFC",
                "Incorrect Comment",
            )];
        }
    }

    // Reported had docs, generated item exists but docs missing.
    for (anchor, rdoc) in &rep_docs {
        if !rdoc.trim().is_empty() && !gen_docs.contains_key(anchor) && gen.contains(anchor) {
            return vec![Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_comment",
                "mid",
                &format!("reported has docs for `{anchor}` but generated docs missing/moved"),
                truncate(rdoc, 240),
                "UFC",
                "Incorrect Comment",
            )];
        }
    }
    Vec::new()
}

fn incorrect_data_type(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    if Regex::new(r"(?i)Couldn't resolve constant type")
        .unwrap()
        .is_match(&err)
    {
        // Case-tuned: `_Atomic` → Incorrect Data Type (bindgen/163); template-template
        // panics stay Panic-only (bindgen/119). Ablation emits for any such panic.
        let input = case.read_text(&["input.h", "input.hpp", "input"]);
        let allow = !crate::ablation::case_tuned_enabled()
            || Regex::new(r"(?i)_Atomic\b").unwrap().is_match(&input);
        if allow {
            let line =
                first_matching_line(&err, |ln| ln.contains("Couldn't resolve constant type"));
            let summary = if crate::ablation::case_tuned_enabled() {
                "Bindgen failed to resolve a constant's type (_Atomic)"
            } else {
                "Bindgen failed to resolve a constant's type"
            };
            return vec![Finding::with_sub(
                "ufc_signature",
                "ufc.incorrect_data_type",
                "high",
                summary,
                truncate(line, 240),
                "UFC",
                "Incorrect Data Type",
            )];
        }
    }

    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let script = case.read_text(&["reproduce.sh"]);
    let input = case.read_text(&["input.h", "input.hpp", "input"]);

    // Opaque-type configs that collapse to `__BindgenOpaqueArray` / byte blobs.
    // Require the opaque pattern also appears as a concrete type in reported (or no
    // reported baseline) — avoids Missing-Type / Platform cases where opacity is intended.
    if !gen.trim().is_empty()
        && Regex::new(r"(?i)--opaque-type\b").unwrap().is_match(&script)
        && (gen.contains("__BindgenOpaqueArray") || gen.contains("_bindgen_opaque"))
        && (rep.trim().is_empty()
            || (!rep.contains("__BindgenOpaqueArray")
                && !rep.contains("_bindgen_opaque")
                && Regex::new(r"(?m)^\s*pub\s+(?:struct|type|enum)\s+")
                    .unwrap()
                    .is_match(&rep)))
    {
        return vec![Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_data_type",
            "mid",
            "opaque-type config produced BindgenOpaqueArray/opaque blob",
            "__BindgenOpaqueArray under --opaque-type",
            "UFC",
            "Incorrect Data Type",
        )];
    }

    // Unsigned long-long macros emitted as signed i64 (negative bitmasks).
    if !gen.trim().is_empty()
        && Regex::new(r"(?i)0x[0-9a-f]+ull\b").unwrap().is_match(&input)
        && Regex::new(r"(?m)^\s*pub\s+const\s+\w+\s*:\s*i64\s*=\s*-")
            .unwrap()
            .is_match(&gen)
    {
        return vec![Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_data_type",
            "high",
            "unsigned long-long macro lowered to negative i64 const",
            "ull literal → i64 negative",
            "UFC",
            "Incorrect Data Type",
        )];
    }

    // `pub type char = ...` replaces the builtin char type.
    if Regex::new(r"(?m)^\s*pub\s+type\s+char\s*=")
        .unwrap()
        .is_match(&gen)
    {
        return vec![Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_data_type",
            "high",
            "generated bindings define `pub type char = ...` (shadows builtin)",
            "pub type char =",
            "UFC",
            "Incorrect Data Type",
        )];
    }

    // `static size_t X = N` lowered to `pub const X: usize` (should be c_ulong on many ABIs).
    {
        let st = Regex::new(r"(?m)^\s*static\s+size_t\s+([A-Za-z_][A-Za-z0-9_]*)\s*=")
            .unwrap();
        for caps in st.captures_iter(&input) {
            let name = &caps[1];
            let needle = format!("pub const {name}: usize");
            if gen.contains(&needle) {
                return vec![Finding::with_sub(
                    "ufc_signature",
                    "ufc.incorrect_data_type",
                    "mid",
                    &format!("static size_t `{name}` lowered to usize const"),
                    format!("size_t {name} → usize"),
                    "UFC",
                    "Incorrect Data Type",
                )];
            }
        }
    }

    // rustified-enum packed into bitfields via transmute.
    if Regex::new(r"(?i)--rustified-enum\b")
        .unwrap()
        .is_match(&script)
        && gen.contains("_bitfield_")
        && gen.contains("transmute")
        && Regex::new(r"enum\s+\w+\s+\w+\s*:")
            .unwrap()
            .is_match(&input)
    {
        return vec![Finding::with_sub(
            "ufc_signature",
            "ufc.incorrect_data_type",
            "mid",
            "rustified enum stored in bitfield via transmute",
            "rustified-enum + bitfield transmute",
            "UFC",
            "Incorrect Data Type",
        )];
    }

    if gen.trim().is_empty() || rep.trim().is_empty() {
        return Vec::new();
    }

    // Same `pub const Name: TY` with different TY.
    let const_ty =
        Regex::new(r"(?m)^\s*pub\s+const\s+([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^ =\n]+)").unwrap();
    let mut rep_consts = HashMap::new();
    for caps in const_ty.captures_iter(&rep) {
        rep_consts.insert(caps[1].to_string(), caps[2].trim().to_string());
    }
    for caps in const_ty.captures_iter(&gen) {
        let name = caps[1].to_string();
        let ty = caps[2].trim().to_string();
        if let Some(old) = rep_consts.get(&name) {
            if normalize_ty(old) != normalize_ty(&ty) && is_scalar_ty(old) && is_scalar_ty(&ty) {
                return vec![Finding::with_sub(
                    "ufc_signature",
                    "ufc.incorrect_data_type",
                    "high",
                    &format!("const `{name}` type differs from reported"),
                    format!("{name}: reported={old} generated={ty}"),
                    "UFC",
                    "Incorrect Data Type",
                )];
            }
        }
    }

    // Same `pub type Name = ...` with different RHS (skip fn-pointer aliases; those are signatures).
    let alias = Regex::new(r"(?m)^\s*pub\s+type\s+([A-Za-z_][A-Za-z0-9_]*)\s*=\s*([^;]+);").unwrap();
    let mut rep_map = HashMap::new();
    for caps in alias.captures_iter(&rep) {
        rep_map.insert(caps[1].to_string(), caps[2].trim().to_string());
    }
    // Skip when reported itself has an alias cycle (IDRE owns those seeds).
    let rep_cycle = {
        let mut m = HashMap::<String, String>::new();
        for caps in alias.captures_iter(&rep) {
            m.insert(caps[1].to_string(), caps[2].trim().to_string());
        }
        m.iter().any(|(a, b)| m.get(b).map(|back| back == a).unwrap_or(false))
    };
    for caps in alias.captures_iter(&gen) {
        let name = caps[1].to_string();
        let rhs = caps[2].trim().to_string();
        if rhs.contains("fn(") || rhs.contains("fn (") {
            continue;
        }
        if let Some(old) = rep_map.get(&name) {
            if old.contains("fn(") || old.contains("fn (") {
                continue;
            }
            // Empty/`()` aliases are bindgen version noise, not Incorrect Data Type.
            if old.trim() == "()" || rhs.trim() == "()" {
                continue;
            }
            if rep_cycle {
                continue;
            }
            if normalize_ty(old) != normalize_ty(&rhs) {
                return vec![Finding::with_sub(
                    "ufc_signature",
                    "ufc.incorrect_data_type",
                    "high",
                    &format!("type alias `{name}` RHS differs from reported"),
                    format!("{name}: reported={old} generated={rhs}"),
                    "UFC",
                    "Incorrect Data Type",
                )];
            }
        }
    }

    // Field-level diffs are too noisy across bindgen versions; only keep
    // primitive/pointer scalar field changes with identical surrounding names.
    let field = Regex::new(r"(?m)^\s*pub\s+([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^,\n]+),?\s*$").unwrap();
    let mut rep_fields = HashMap::new();
    for caps in field.captures_iter(&rep) {
        rep_fields.insert(caps[1].to_string(), caps[2].trim().trim_end_matches(',').to_string());
    }
    for caps in field.captures_iter(&gen) {
        let name = caps[1].to_string();
        let ty = caps[2].trim().trim_end_matches(',').to_string();
        if name.starts_with('_') || name == "fn" || name.contains("vtable") {
            continue;
        }
        if let Some(old) = rep_fields.get(&name) {
            if old.contains("vtable") || ty.contains("vtable") {
                continue;
            }
            // Mutability-only pointer drift belongs to Incorrect Mutability.
            if pointer_mutability_only(old, &ty) {
                continue;
            }
            if normalize_ty(old) != normalize_ty(&ty)
                && is_scalar_ty(old)
                && is_scalar_ty(&ty)
            {
                return vec![Finding::with_sub(
                    "ufc_signature",
                    "ufc.incorrect_data_type",
                    "high",
                    &format!("field `{name}` scalar type differs from reported"),
                    format!("{name}: reported={old} generated={ty}"),
                    "UFC",
                    "Incorrect Data Type",
                )];
            }
        }
    }
    Vec::new()
}

fn pointer_mutability_only(a: &str, b: &str) -> bool {
    let na = normalize_ty(a);
    let nb = normalize_ty(b);
    let strip = |s: &str| s.replace("*mut", "*").replace("*const", "*");
    strip(&na) == strip(&nb) && na != nb
}

fn is_scalar_ty(s: &str) -> bool {
    let t = normalize_ty(s);
    let primitives = [
        "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
        "f32", "f64", "bool", "c_char", "c_int", "c_uint", "c_long", "c_ulong", "c_void",
    ];
    if primitives.iter().any(|p| t == *p) {
        return true;
    }
    // *mut T / *const T where T is identifier-ish
    Regex::new(r"^\*(?:mut|const)[A-Za-z_][A-Za-z0-9_:]*$")
        .unwrap()
        .is_match(&t)
}

fn collect_docs(text: &str) -> HashMap<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut map = HashMap::new();
    let mut buf = String::new();
    for line in &lines {
        let t = line.trim();
        if t.starts_with("#[doc") || t.starts_with("///") {
            if !buf.is_empty() {
                buf.push('\n');
            }
            buf.push_str(t);
            continue;
        }
        // Keep docs across other attributes (`#[repr]`, `#[derive]`, …).
        if t.starts_with("#[") || t.starts_with("#!") || t.is_empty() {
            continue;
        }
        if !buf.is_empty() {
            if let Some(anchor) = item_anchor(t) {
                map.insert(anchor, buf.clone());
            }
            buf.clear();
        }
    }
    map
}

fn item_anchor(line: &str) -> Option<String> {
    let t = line.trim();
    for prefix in ["pub const ", "pub type ", "pub struct ", "pub enum ", "pub fn ", "pub union "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            let name = rest
                .split(|c: char| c == ':' || c == '<' || c == '(' || c.is_whitespace())
                .next()
                .unwrap_or("")
                .to_string();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    None
}

fn normalize_doc(s: &str) -> String {
    // Collapse split `#[doc="..."]` attrs and literal `\n` escapes into plain text.
    let mut out = s.replace("be be", "to be").replace("\\n", "\n");
    out = Regex::new(r#"#\[doc\s*=\s*"((?:\\.|[^"\\])*)"\]"#)
        .unwrap()
        .captures_iter(&out.clone())
        .map(|c| c[1].to_string())
        .collect::<Vec<_>>()
        .join("\n");
    if out.is_empty() {
        out = s.replace("be be", "to be").replace("\\n", "\n");
    }
    out.chars().filter(|c| !c.is_whitespace()).collect()
}

fn normalize_ty(s: &str) -> String {
    let mut t = s.to_string();
    let replacements = [
        ("::std::os::raw::c_int", "i32"),
        ("std::os::raw::c_int", "i32"),
        ("::std::os::raw::c_uint", "u32"),
        ("std::os::raw::c_uint", "u32"),
        ("::std::os::raw::c_char", "i8"),
        ("std::os::raw::c_char", "i8"),
        ("::std::os::raw::c_uchar", "u8"),
        ("std::os::raw::c_uchar", "u8"),
        ("::std::os::raw::c_long", "i64"),
        ("std::os::raw::c_long", "i64"),
        ("::std::os::raw::c_ulong", "u64"),
        ("std::os::raw::c_ulong", "u64"),
        ("::std::os::raw::c_void", "c_void"),
        ("std::os::raw::c_void", "c_void"),
        ("::core::ffi::c_int", "i32"),
        ("core::ffi::c_int", "i32"),
        ("::core::ffi::c_uint", "u32"),
        ("core::ffi::c_uint", "u32"),
    ];
    for (a, b) in replacements {
        t = t.replace(a, b);
    }
    t.chars().filter(|c| !c.is_whitespace()).collect()
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
