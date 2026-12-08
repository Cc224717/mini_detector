//! Tool Behavior Error (TBE) — Misbehaving Configuration Option.

use std::collections::{HashMap, HashSet};

use regex::Regex;

use super::Checker;
use crate::models::{Case, Finding};

pub struct TbeChecker;

impl Checker for TbeChecker {
    fn name(&self) -> &'static str {
        "tbe"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let script = case.read_text(&["reproduce.sh"]);
        let gen = case.read_generated_rs();
        let rep = case.read_text(&["reported_bindings.rs"]);
        let input = case.read_text(&["input.h", "input.hpp", "input"]);
        let err = case.read_error_log();
        if script.trim().is_empty() {
            return Vec::new();
        }

        // Reproduce is only `cargo test` / no bindgen CLI with empty generation and a
        // reported baseline — IT1 often labels these Misbehaving Configuration Option.
        // (Panic-only cargo-test cases usually lack reported_bindings.rs.)
        if !Regex::new(r"(?i)\bbindgen\b").unwrap().is_match(&script)
            && Regex::new(r"(?i)\bcargo\s+test\b").unwrap().is_match(&script)
            && gen.trim().is_empty()
            && !rep.trim().is_empty()
        {
            return vec![finding(
                "mid",
                "reproduce runs cargo test without bindgen and generated bindings are empty",
                "cargo test-only reproduce.sh + empty gen",
            )];
        }

        let cfg_flags = Regex::new(
            r"(?i)(--allowlist|--blocklist|--whitelist|--blacklist|allowlist-|blocklist-|opaque-type|no-recursive-allowlist|default-enum-style|rustified-enum|no-copy|size_t-is-usize|impl-debug|no-prepend-enum-name|enable-function-attribute-detection|with-derive-|no-derive-|raw-line|use-core|dynamic-loading|generate=|no-layout-tests|clang-macro-fallback|generate-block|objc-extern-crate|block-extern-crate)",
        )
        .unwrap();
        if !cfg_flags.is_match(&script) {
            return Vec::new();
        }

        // `--no-recursive-allowlist` is a frequent IT1 misbehaving-config seed.
        if Regex::new(r"(?i)--no-recursive-allowlist\b")
            .unwrap()
            .is_match(&script)
        {
            return vec![finding(
                "mid",
                "--no-recursive-allowlist present (shallow allowlist config risk)",
                "no-recursive-allowlist in reproduce.sh",
            )];
        }

        // High-precision config seeds that IT1 labels Misbehaving Configuration Option.
        if Regex::new(r"(?i)(--no-copy\b|--no-prepend-enum-name\b)")
            .unwrap()
            .is_match(&script)
            && !gen.trim().is_empty()
        {
            return vec![finding(
                "mid",
                "reproduce uses --no-copy / --no-prepend-enum-name config",
                "no-copy/no-prepend-enum-name in reproduce.sh",
            )];
        }

        // `--opaque-type` + allowlist that rewrites a reported alias/blob is Config.
        if Regex::new(r"(?i)--opaque-type\b").unwrap().is_match(&script)
            && Regex::new(r"(?i)--allowlist").unwrap().is_match(&script)
            && !rep.trim().is_empty()
            && !gen.trim().is_empty()
        {
            let alias = Regex::new(r"(?m)^\s*pub\s+type\s+(\w+)\s*=\s*([^;]+);").unwrap();
            for caps in alias.captures_iter(&gen) {
                let name = &caps[1];
                let grhs = caps[2].trim();
                if let Some(rc) = Regex::new(&format!(
                    r"(?m)^\s*pub\s+type\s+{name}\s*=\s*([^;]+);"
                ))
                .unwrap()
                .captures(&rep)
                {
                    if rc[1].trim() != grhs {
                        return vec![finding(
                            "mid",
                            "opaque-type/allowlist rewrote type alias vs reported",
                            &format!("opaque alias drift: {name}"),
                        )];
                    }
                }
            }
        }

        // cxx-namespaces + allowlist with missing nested types → Config.
        // Case-tuned: API context (bindgen/135) vs layout-only E0412 (bindgen/96).
        if Regex::new(r"(?i)--enable-cxx-namespaces\b")
            .unwrap()
            .is_match(&script)
            && Regex::new(r"(?i)--allowlist").unwrap().is_match(&script)
            && Regex::new(r"(?i)cannot find type|error\[E0412\]")
                .unwrap()
                .is_match(&err)
        {
            let emit = if crate::ablation::case_tuned_enabled() {
                let layout_only = Regex::new(r"(?i)(size_of|align_of|offset_of)\s*::")
                    .unwrap()
                    .is_match(&err)
                    || Regex::new(r"(?i)(size_of|align_of|offset_of)::<")
                        .unwrap()
                        .is_match(&err);
                let api_ctx = Regex::new(
                    r"(?i)(arg\d+\s*:|fn\s+\w+|pub\s+unsafe\s+fn|parameter|argument)",
                )
                .unwrap()
                .is_match(&err);
                api_ctx || !layout_only
            } else {
                true
            };
            if emit {
                return vec![finding(
                    "mid",
                    "cxx-namespaces allowlist produced missing nested types",
                    "enable-cxx-namespaces + allowlist + E0412",
                )];
            }
        }

        let gen_items = count_pub_items(&gen);
        let input_dense = input
            .lines()
            .filter(|l| {
                let t = l.trim();
                !t.is_empty() && !t.starts_with("//") && !t.starts_with("#")
            })
            .count();

        if input_dense >= 3 && gen_items == 0 {
            return vec![finding(
                "mid",
                "Config filtering/options used but generated bindings have no pub items",
                "config flags present; generated pub items = 0",
            )];
        }

        for token in blocklist_tokens(&script) {
            // Single-letter tokens match almost everything (fields, generics).
            if token.len() >= 2 && gen.contains(&token) {
                return vec![finding(
                    "high",
                    &format!("blocklisted token `{token}` still present in generated bindings"),
                    &format!("blocklist leak: {token}"),
                )];
            }
        }

        if let Some(token) = first_allowlist_token(&script) {
            // Regex allowlists like `(Mutable)?Foo` — take a literal fragment.
            let lit = literal_allowlist_fragment(&token);
            if !lit.is_empty()
                && input_dense > 0
                && !gen.contains(&lit)
                && gen_items > 0
                && !token.contains('(')
            {
                return vec![finding(
                    "low",
                    &format!("allowlist token `{lit}` not found in generated bindings"),
                    &format!("allowlist token missing: {lit}"),
                )];
            }
        }

        // E0412 under allowlist/opaque is usually Missing Type/Generic, not Config.
        // Keep Config only for empty generation or blocklist leaks above.

        if !rep.trim().is_empty() && !gen.trim().is_empty() {
            // size_t-is-usize: same fn, param type c_ulong/size_t vs usize
            if script.to_ascii_lowercase().contains("size_t-is-usize")
                && fn_param_types_differ(&gen, &rep)
            {
                return vec![finding(
                    "high",
                    "--size_t-is-usize changed function parameter types vs reported",
                    "paired fn param type drift under size_t-is-usize",
                )];
            }

            // Attribute detection: #[must_use] etc. appear only on one side.
            if script.contains("enable-function-attribute-detection")
                && attr_presence_differs(&gen, &rep, &["must_use", "deprecated", "noexcept"])
            {
                return vec![finding(
                    "high",
                    "Function attribute detection changed attributes vs reported",
                    "#[must_use]/deprecated attribute drift",
                )];
            }

            // Shape mismatch only for derive/enum/fn-param flags — not bare allowlist/opaque
            // (those are Incomplete), and not when the log already shows E0412 type holes.
            let shape_flags = Regex::new(
                r"(?i)(with-derive-|no-derive-|rustified-enum|impl-debug|impl-partialeq|size_t-is-usize|enable-function-attribute|default-enum-style|raw-line|use-core)",
            )
            .unwrap()
            .is_match(&script);
            let type_hole = Regex::new(r"(?i)cannot find type|error\[E0412\]")
                .unwrap()
                .is_match(&err);
            if shape_flags
                && !type_hole
                && (derive_sets_differ(&gen, &rep)
                    || enum_vs_type_differs(&gen, &rep)
                    || fn_param_types_differ(&gen, &rep)
                    || const_or_type_shape_differs(&gen, &rep))
            {
                return vec![finding(
                    "mid",
                    "Config option present and generated/reported binding shape differs",
                    "derive/type/fn/const shape mismatch under config flags",
                )];
            }

            let ratio = gen.len() as f64 / rep.len().max(1) as f64;
            if ratio >= 8.0
                && Regex::new(r"(?i)(impl-debug|use-core|raw-line|with-derive|no-derive)")
                    .unwrap()
                    .is_match(&script)
            {
                return vec![finding(
                    "mid",
                    "Config options produced generated bindings much larger than reported",
                    &format!("gen/rep size ratio={ratio:.1}"),
                )];
            }

            // Allowlist/opaque configs where pub name overlap is tiny.
            if Regex::new(r"(?i)(allowlist|opaque-type|no-recursive)")
                .unwrap()
                .is_match(&script)
                && pub_name_overlap(&gen, &rep) <= 1
                && count_pub_names(&rep) >= 2
            {
                return vec![finding(
                    "mid",
                    "Allowlist/opaque config yields almost no overlapping pub names vs reported",
                    "low pub-name overlap under filtering config",
                )];
            }
        }

        // clang-macro-fallback with empty/near-empty generation.
        if Regex::new(r"(?i)clang-macro-fallback")
            .unwrap()
            .is_match(&script)
            && gen_items == 0
        {
            return vec![finding(
                "mid",
                "--clang-macro-fallback produced empty bindings",
                "clang-macro-fallback + empty gen",
            )];
        }

        // clang-macro-fallback + extra preprocessor flags (-Wp,-MMD / -include).
        if Regex::new(r"(?i)clang-macro-fallback")
            .unwrap()
            .is_match(&script)
            && Regex::new(r"(?i)(-Wp,|-MMD|-include\b)")
                .unwrap()
                .is_match(&script)
        {
            return vec![finding(
                "mid",
                "--clang-macro-fallback combined with preprocessor dependency flags",
                "clang-macro-fallback + -Wp/-MMD/-include",
            )];
        }

        // HTML rustbindgen derive annotations fighting --no-derive-copy.
        if Regex::new(r"(?i)no-derive-copy").unwrap().is_match(&script)
            && Regex::new(r#"(?i)rustbindgen\s+derive="#)
                .unwrap()
                .is_match(&input)
        {
            return vec![finding(
                "high",
                "--no-derive-copy conflicts with rustbindgen derive annotations in input",
                "no-derive-copy + rustbindgen derive annotation",
            )];
        }

        Vec::new()
    }
}

fn finding(sev: &str, summary: &str, evidence: &str) -> Finding {
    Finding::with_sub(
        "tbe",
        "tbe.misbehaving_config",
        sev,
        summary,
        evidence,
        "TBE",
        "Misbehaving Configuration Option",
    )
}

fn count_pub_items(gen: &str) -> usize {
    gen.lines()
        .filter(|l| {
            let t = l.trim();
            t.starts_with("pub struct ")
                || t.starts_with("pub enum ")
                || t.starts_with("pub type ")
                || t.starts_with("pub fn ")
                || t.starts_with("pub const ")
                || t.starts_with("pub union ")
                || t.contains("pub unsafe fn ")
        })
        .count()
}

fn first_allowlist_token(script: &str) -> Option<String> {
    let re = Regex::new(
        r#"(?i)--(?:allow|white)list-(?:type|function|var)\s+(?:"([^"]+)"|'([^']+)'|([A-Za-z0-9_:*]+))"#,
    )
    .unwrap();
    re.captures(script).map(|c| {
        c.get(1)
            .or_else(|| c.get(2))
            .or_else(|| c.get(3))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default()
    })
}

fn literal_allowlist_fragment(token: &str) -> String {
    Regex::new(r"[A-Za-z_][A-Za-z0-9_]*")
        .unwrap()
        .find(token)
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

fn blocklist_tokens(script: &str) -> Vec<String> {
    let re = Regex::new(
        r#"(?i)--(?:block|black)list-(?:type|function|var)\s+(?:"([^"]+)"|'([^']+)'|([A-Za-z0-9_:*]+))"#,
    )
    .unwrap();
    re.captures_iter(script)
        .filter_map(|c| {
            c.get(1)
                .or_else(|| c.get(2))
                .or_else(|| c.get(3))
                .map(|m| {
                    let full = m.as_str().to_string();
                    full.rsplit("::").next().unwrap_or(&full).to_string()
                })
        })
        .collect()
}

/// Collect `#[derive(...)]` sets keyed by the following pub struct/enum/union name,
/// allowing other attributes (`#[repr]`, …) in any order before the item.
pub(crate) fn collect_derives(text: &str) -> HashMap<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut map = HashMap::new();
    let mut pending: Option<String> = None;
    let derive_re = Regex::new(r"#\[derive\(([^\)]*)\)\]").unwrap();
    for line in lines {
        let t = line.trim();
        // Same-line forms: `#[repr(C)] #[derive(Debug)] pub struct Foo;`
        if let (Some(caps), Some(name)) = (derive_re.captures(t), item_name(t)) {
            map.insert(name, normalize_derive(&caps[1]));
            pending = None;
            continue;
        }
        if let Some(caps) = Regex::new(r"^#\[derive\(([^\)]*)\)\]").unwrap().captures(t) {
            pending = Some(normalize_derive(&caps[1]));
            continue;
        }
        if t.starts_with("#[") || t.starts_with("#!") || t.is_empty() {
            continue;
        }
        if let Some(der) = pending.take() {
            if let Some(name) = item_name(t) {
                map.insert(name, der);
            }
        }
    }
    map
}

fn item_name(line: &str) -> Option<String> {
    let t = line.trim();
    for prefix in ["pub struct ", "pub enum ", "pub union "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            let name = rest
                .split(|c: char| c == '<' || c == '{' || c == '(' || c.is_whitespace())
                .next()
                .unwrap_or("");
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn derive_sets_differ(gen: &str, rep: &str) -> bool {
    let rep_map = collect_derives(rep);
    let gen_map = collect_derives(gen);
    for (name, rder) in &rep_map {
        if let Some(gder) = gen_map.get(name) {
            if gder != rder {
                return true;
            }
        } else {
            // Item still exists but lost derive block entirely.
            if Regex::new(&format!(r"(?m)^\s*pub\s+(?:struct|enum|union)\s+{name}\b"))
                .unwrap()
                .is_match(gen)
            {
                return true;
            }
        }
    }
    // Extra derives on same name only in generated.
    for (name, gder) in &gen_map {
        if let Some(rder) = rep_map.get(name) {
            if gder != rder {
                return true;
            }
        }
    }
    false
}

fn enum_vs_type_differs(gen: &str, rep: &str) -> bool {
    let enum_re = Regex::new(r"(?m)^\s*pub\s+enum\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap();
    let type_re = Regex::new(r"(?m)^\s*pub\s+type\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap();
    let rep_enums: HashSet<_> = enum_re
        .captures_iter(rep)
        .map(|c| c[1].to_string())
        .collect();
    let gen_types: HashSet<_> = type_re
        .captures_iter(gen)
        .map(|c| c[1].to_string())
        .collect();
    let gen_enums: HashSet<_> = enum_re
        .captures_iter(gen)
        .map(|c| c[1].to_string())
        .collect();
    let rep_types: HashSet<_> = type_re
        .captures_iter(rep)
        .map(|c| c[1].to_string())
        .collect();
    for name in &rep_enums {
        if gen_types.contains(name) && !gen_enums.contains(name) {
            return true;
        }
    }
    for name in &gen_enums {
        if rep_types.contains(name) && !rep_enums.contains(name) {
            return true;
        }
    }
    false
}

fn fn_param_types_differ(gen: &str, rep: &str) -> bool {
    let re = Regex::new(
        r#"(?m)^\s*pub\s+(?:unsafe\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(([^)]*)\)"#,
    )
    .unwrap();
    let mut rep_map = HashMap::new();
    for caps in re.captures_iter(rep) {
        rep_map.insert(caps[1].to_string(), normalize_params(&caps[2]));
    }
    for caps in re.captures_iter(gen) {
        if let Some(old) = rep_map.get(&caps[1]) {
            let neu = normalize_params(&caps[2]);
            if *old != neu {
                return true;
            }
        }
    }
    false
}

fn normalize_params(s: &str) -> String {
    s.replace("::std::os::raw::c_ulong", "c_ulong")
        .replace("usize", "usize")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

fn attr_presence_differs(gen: &str, rep: &str, attrs: &[&str]) -> bool {
    for a in attrs {
        let needle = format!("#[{a}");
        let g = gen.contains(&needle);
        let r = rep.contains(&needle);
        if g != r {
            return true;
        }
    }
    false
}

fn const_or_type_shape_differs(gen: &str, rep: &str) -> bool {
    let const_re =
        Regex::new(r"(?m)^\s*pub\s+const\s+([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^ =]+)").unwrap();
    let mut rep_c = HashMap::new();
    for caps in const_re.captures_iter(rep) {
        rep_c.insert(caps[1].to_string(), caps[2].trim().to_string());
    }
    for caps in const_re.captures_iter(gen) {
        if let Some(old) = rep_c.get(&caps[1]) {
            if old != caps[2].trim() {
                return true;
            }
        }
    }
    let ty_re = Regex::new(r"(?m)^\s*pub\s+type\s+([A-Za-z_][A-Za-z0-9_]*)\s*=\s*([^;]+)").unwrap();
    let mut rep_t = HashMap::new();
    for caps in ty_re.captures_iter(rep) {
        rep_t.insert(caps[1].to_string(), caps[2].trim().to_string());
    }
    for caps in ty_re.captures_iter(gen) {
        if let Some(old) = rep_t.get(&caps[1]) {
            if old.replace(' ', "") != caps[2].trim().replace(' ', "") {
                return true;
            }
        }
    }
    false
}

fn pub_name_overlap(gen: &str, rep: &str) -> usize {
    let a = pub_names(gen);
    let b = pub_names(rep);
    a.intersection(&b).count()
}

fn count_pub_names(text: &str) -> usize {
    pub_names(text).len()
}

fn pub_names(text: &str) -> HashSet<String> {
    let re = Regex::new(
        r"(?m)^\s*pub\s+(?:struct|enum|union|type|const|fn|unsafe\s+fn)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )
    .unwrap();
    re.captures_iter(text).map(|c| c[1].to_string()).collect()
}

fn normalize_derive(s: &str) -> String {
    let mut parts: Vec<String> = s
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    parts.sort();
    parts.join(",")
}

fn first_line_matching<'a>(text: &'a str, re: &Regex) -> &'a str {
    text.lines().find(|ln| re.is_match(ln)).unwrap_or("")
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
