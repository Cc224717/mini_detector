//! Incomplete Code (INC) fine-grained checkers (batch 2+3).

use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct IncompleteChecker;

impl Checker for IncompleteChecker {
    fn name(&self) -> &'static str {
        "incomplete"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let mut out = Vec::new();
        out.extend(missing_type(case));
        out.extend(missing_function(case));
        out.extend(missing_generic(case));
        out.extend(missing_wrapper(case));
        out.extend(missing_attribute(case));
        out.extend(missing_constant(case));
        out.extend(missing_alias(case));
        out
    }
}

fn missing_type(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let script = case.read_text(&["reproduce.sh"]);
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let gen = case.read_generated_rs();

    if !err.trim().is_empty() {
        // Type-parameter shaped names belong to Missing Generic, not Missing Type.
        if looks_like_missing_generic_case(case, &err) {
            return Vec::new();
        }
        let re =
            Regex::new(r"(?i)(cannot find type\b|error\[E0412\]|use of undeclared type)").unwrap();
        if re.is_match(&err) {
            let line = first_matching_line(&err, |ln| re.is_match(ln));
            return vec![Finding::with_sub(
                "incomplete",
                "inc.missing_type",
                "high",
                "Missing type definition evidence in compiler log",
                truncate(line, 240),
                "INC",
                "Missing Type Definition",
            )];
        }
    }

    // `--enable-cxx-namespaces` + `enum class` + `using X = ns::X` collapsed to
    // integer alias (lost distinct enum type / root alias semantics).
    if Regex::new(r"(?i)--enable-cxx-namespaces")
        .unwrap()
        .is_match(&script)
        && Regex::new(r"(?m)\benum\s+class\s+([A-Za-z_][A-Za-z0-9_]*)")
            .unwrap()
            .is_match(&input)
        && using_decl_mirrors_ns(&input)
        && !gen.trim().is_empty()
        && Regex::new(r"(?m)^\s*pub\s+type\s+\w+\s*=\s*::std::os::raw::c_(?:int|uint)\s*;")
            .unwrap()
            .is_match(&gen)
        && !Regex::new(r"(?m)^\s*pub\s+enum\s+")
            .unwrap()
            .is_match(&gen)
    {
        return vec![Finding::with_sub(
            "incomplete",
            "inc.missing_type",
            "mid",
            "enum class + using-decl under cxx-namespaces collapsed to integer alias",
            "enum class lost; only c_int/c_uint alias remains",
            "INC",
            "Missing Type Definition",
        )];
    }
    Vec::new()
}

fn missing_function(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let script = case.read_text(&["reproduce.sh"]);
    let mut out = Vec::new();

    let re_err = Regex::new(
        r"(?i)(cannot find function|error\[E0425\].*not found in (this )?scope|expected item after attributes)",
    )
    .unwrap();
    if re_err.is_match(&err) {
        let line = first_matching_line(&err, |ln| re_err.is_match(ln));
        out.push(Finding::with_sub(
            "incomplete",
            "inc.missing_function",
            "high",
            "Missing function definition / empty FFI item evidence",
            truncate(line, 240),
            "INC",
            "Missing Function Definition",
        ));
        return out;
    }

    let empty_stub =
        Regex::new(r#"(?s)#\s*\[\s*link_name\s*=\s*"[^"]+"\s*\]\s*;"#).unwrap();
    if empty_stub.is_match(&gen) {
        out.push(Finding::with_sub(
            "incomplete",
            "inc.missing_function",
            "mid",
            "Generated bindings have #[link_name] followed by empty item `;`",
            "#[link_name=...] ;",
            "INC",
            "Missing Function Definition",
        ));
        return out;
    }

    // C++ constructor lowered to MaybeUninit/assume_init `new() -> Self` for a
    // self-referential / non-trivial type (IT1 bindgen/232 — memmovable/RVO).
    // Taxonomy labels this Missing Function: the usable constructor binding is wrong/absent.
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let cxxish = Regex::new(r"(?i)(-x\s*c\+\+|std=c\+\+)")
        .unwrap()
        .is_match(&script);
    if crate::ablation::case_tuned_enabled()
        && cxxish
        && gen.len() < 4_000
        && !gen.contains("std_")
        && Regex::new(r"(?m)^\s*\w+\s*\(\s*\)\s*;")
            .unwrap()
            .is_match(&input)
        && Regex::new(
            r"(?s)pub\s+unsafe\s+fn\s+new\s*\(\s*\)\s*->\s*Self\s*\{[^}]*MaybeUninit[^}]*assume_init",
        )
        .unwrap()
        .is_match(&gen)
        && Regex::new(r"(?m)^\s*pub\s+\w+\s*:\s*\*mut\s+\w+")
            .unwrap()
            .is_match(&gen)
        && Regex::new(r"(?i)\b(self_|this_)\b").unwrap().is_match(&gen)
    {
        out.push(Finding::with_sub(
            "incomplete",
            "inc.missing_function",
            "mid",
            "C++ constructor emitted as MaybeUninit/assume_init new() for self-referential type (memmovable/RVO)",
            "fn new() -> Self + MaybeUninit + self_ pointer field",
            "INC",
            "Missing Function Definition",
        ));
        return out;
    }

    // Reported has a pub fn that generated lacks (paired name).
    // Skip 1↔1 renames and dynamic-loading wrapper helpers (`new`/`from_library`).
    if !rep.trim().is_empty() && !gen.trim().is_empty() {
        let dyn_load = Regex::new(r"(?i)--dynamic-loading\b")
            .unwrap()
            .is_match(&script);
        let fn_re = Regex::new(r"(?m)^\s*pub\s+(?:unsafe\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap();
        let skip = |n: &str| {
            matches!(
                n,
                "new" | "get" | "set" | "as_ptr" | "as_mut_ptr" | "from_library" | "load"
            ) || (dyn_load && (n == "new" || n == "from_library"))
        };
        let rep_fns: Vec<String> = fn_re
            .captures_iter(&rep)
            .map(|c| c[1].to_string())
            .filter(|n| !skip(n))
            .collect();
        let gen_fns: Vec<String> = fn_re
            .captures_iter(&gen)
            .map(|c| c[1].to_string())
            .filter(|n| !skip(n))
            .collect();
        let rename_only = rep_fns.len() == 1
            && gen_fns.len() == 1
            && rep_fns[0] != gen_fns[0];
        if !rename_only && !dyn_load {
            for name in &rep_fns {
                let needle = format!("fn {name}");
                if !gen.contains(&needle) {
                    out.push(Finding::with_sub(
                        "incomplete",
                        "inc.missing_function",
                        "mid",
                        &format!("function `{name}` present in reported but missing in generated"),
                        format!("missing fn {name}"),
                        "INC",
                        "Missing Function Definition",
                    ));
                    return out;
                }
            }
        }

        // Bitfield: reported has raw storage array, generated exposes per-field accessors
        // that older/reported bindings lack — IT1 labels Missing Function.
        if rep.contains("_bitfield")
            && !Regex::new(r"(?m)^\s*pub\s+fn\s+can_")
                .unwrap()
                .is_match(&rep)
            && Regex::new(r"(?m)^\s*pub\s+fn\s+can_")
                .unwrap()
                .is_match(&gen)
        {
            out.push(Finding::with_sub(
                "incomplete",
                "inc.missing_function",
                "mid",
                "reported bitfield lacks per-field accessors present in generated",
                "bitfield accessor functions missing from reported",
                "INC",
                "Missing Function Definition",
            ));
            return out;
        }
    }

    // C++ method declared in input but no corresponding generated fn / impl method.
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    if !gen.trim().is_empty() && !input.trim().is_empty() {
        // `void bar();` / `bool isvalid() const;` inside class-like input.
        let method = Regex::new(
            r"(?m)^\s*(?:virtual\s+)?(?:[\w:<>,\s\*&]+)\s+([A-Za-z_][A-Za-z0-9_]*)\s*\([^;]*\)\s*(?:const\s*)?;",
        )
        .unwrap();
        for caps in method.captures_iter(&input) {
            let name = &caps[1];
            if matches!(
                name,
                "if" | "for" | "while" | "switch" | "return" | "class" | "struct" | "public"
                    | "private" | "protected"
            ) {
                continue;
            }
            let in_gen = gen.contains(&format!("fn {name}"))
                || gen.contains(&format!("_{name}"))
                || Regex::new(&format!(r"fn\s+\w*{name}\w*\s*\("))
                    .unwrap()
                    .is_match(&gen);
            if !in_gen
                && input.contains("class ")
                && name.chars().next().map(|c| c.is_lowercase()).unwrap_or(false)
            {
                out.push(Finding::with_sub(
                    "incomplete",
                    "inc.missing_function",
                    "low",
                    &format!("C++ method `{name}` from input not found in generated bindings"),
                    format!("missing method-like fn for {name}"),
                    "INC",
                    "Missing Function Definition",
                ));
                return out;
            }
        }

        // Reported lacks class methods that generated also lacks vs input under wasm/cross target.
        // If reported has no fn but input declares methods, mark missing function (baseline gap).
        if Regex::new(r"(?i)-target\s+wasm").unwrap().is_match(&script)
            && input.contains("class ")
            && !rep.trim().is_empty()
            && !Regex::new(r"(?m)^\s*pub\s+(?:unsafe\s+)?fn\s+")
                .unwrap()
                .is_match(&rep)
            && Regex::new(r"(?m)^\s*pub\s+(?:unsafe\s+)?fn\s+")
                .unwrap()
                .is_match(&gen)
        {
            // Reported missing methods that newer gen emits — still a missing-function bug class.
            out.push(Finding::with_sub(
                "incomplete",
                "inc.missing_function",
                "mid",
                "reported baseline lacks class methods present under wasm target case",
                "wasm target; reported has no pub fn",
                "INC",
                "Missing Function Definition",
            ));
            return out;
        }

        // Virtual destructor on base + derived class: destructor often missing as
        // an impl method (only free `*_destructor` / absent), IT1 Missing Function.
        if Regex::new(r"(?m)virtual\s+~")
            .unwrap()
            .is_match(&input)
            && Regex::new(r"(?m)^\s*class\s+\w+\s*:\s*(?:public\s+)?\w+")
                .unwrap()
                .is_match(&input)
        {
            let has_free_dtor = Regex::new(r"(?m)^\s*pub\s+fn\s+\w+_destructor\s*\(")
                .unwrap()
                .is_match(&gen);
            let has_impl_dtor = Regex::new(
                r"(?s)impl\s+\w+\s*\{[^}]*\bfn\s+(?:destruct|drop)\b",
            )
            .unwrap()
            .is_match(&gen);
            // Derived often gets `new` in impl but no destructor method.
            let derived_new = Regex::new(r"(?s)impl\s+\w+\s*\{[^}]*\bfn\s+new\s*\(")
                .unwrap()
                .is_match(&gen);
            if derived_new && has_free_dtor && !has_impl_dtor {
                out.push(Finding::with_sub(
                    "incomplete",
                    "inc.missing_function",
                    "mid",
                    "virtual-dtor inheritance: destructor not exposed as impl method",
                    "virtual ~base + derived new without destructor method",
                    "INC",
                    "Missing Function Definition",
                ));
                return out;
            }
            // Older bindgen: no destructor symbols at all for derived.
            if !has_free_dtor
                && Regex::new(r"(?m)^\s*pub\s+fn\s+\w+\s*\(")
                    .unwrap()
                    .is_match(&gen)
            {
                out.push(Finding::with_sub(
                    "incomplete",
                    "inc.missing_function",
                    "mid",
                    "virtual-dtor inheritance without generated destructor symbols",
                    "virtual ~base; missing *_destructor",
                    "INC",
                    "Missing Function Definition",
                ));
                return out;
            }
        }

        // Free C function declared in input but absent from generated (and reported).
        // Skip C++ class method declarations (inside `class` / after `public:`).
        let free_fn = Regex::new(
            r#"(?m)^\s*(?:extern\s+"C"\s+)?(?:void|int|bool|char|float|double|size_t|unsigned|long|short)\b[\w\s\*]*\b([A-Za-z_][A-Za-z0-9_]*)\s*\([^;]*\)\s*;"#,
        )
        .unwrap();
        let is_cxx_class = Regex::new(r"(?m)^\s*class\s+\w+")
            .unwrap()
            .is_match(&input);
        for caps in free_fn.captures_iter(&input) {
            let name = &caps[1];
            if matches!(
                name,
                "if" | "for" | "while" | "struct" | "return" | "sizeof" | "typedef" | "int"
                    | "void" | "char" | "bool" | "attribute" | "aligned" | "packed" | "asm"
                    | "typeof" | "inline" | "restrict"
            ) || name.starts_with("__")
                || name.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
            {
                continue;
            }
            // Skip attribute/macro debris: `__attribute__((...))`.
            if name == "attribute" || input.contains(&format!("__{name}__")) {
                continue;
            }
            // Class methods / decltype(&Foo::bar) are not free functions.
            if is_cxx_class
                && (input.contains(&format!("::{name}"))
                    || Regex::new(&format!(
                        r"(?s)class\s+\w+\s*\{{[^\}}]*\b{name}\s*\("
                    ))
                    .unwrap()
                    .is_match(&input))
            {
                continue;
            }
            let in_gen = Regex::new(&format!(r"\bfn\s+{name}\b"))
                .unwrap()
                .is_match(&gen);
            let in_rep = !rep.trim().is_empty()
                && Regex::new(&format!(r"\bfn\s+{name}\b"))
                    .unwrap()
                    .is_match(&rep);
            // Offline IT1: generated lacks the fn. Cross-target cases where only the
            // reported baseline lacks it (newer gen fixed) still count when gen also
            // lacks OR reported is empty of all fns while input declares one.
            let cross = Regex::new(r"(?i)--?target\s*=?\s*\S+")
                .unwrap()
                .is_match(&script);
            let rep_has_any_fn = Regex::new(r"(?m)^\s*pub\s+(?:unsafe\s+)?fn\s+")
                .unwrap()
                .is_match(&rep);
            let missing = !in_gen
                || (cross && !rep.trim().is_empty() && !in_rep && !rep_has_any_fn && in_gen);
            if missing {
                out.push(Finding::with_sub(
                    "incomplete",
                    "inc.missing_function",
                    "mid",
                    &format!("C function `{name}` declared in input missing from bindings"),
                    format!("missing free fn {name}"),
                    "INC",
                    "Missing Function Definition",
                ));
                return out;
            }
        }
    }
    out
}

fn missing_generic(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let script = case.read_text(&["reproduce.sh"]);
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let gen = case.read_generated_rs();

    if !err.trim().is_empty() && looks_like_missing_generic_case(case, &err) {
        let line = first_matching_line(&err, |ln| {
            ln.contains("E0107")
                || ln.contains("type argument")
                || ln.contains("cannot find type")
                || ln.contains("not found in this scope")
                || ln.contains("missing generics")
                || ln.contains("missing a type parameter")
        });
        return vec![Finding::with_sub(
            "incomplete",
            "inc.missing_generic",
            "high",
            "Missing generic argument evidence in compiler log",
            truncate(line, 240),
            "INC",
            "Missing Generic Argument",
        )];
    }

    // Opaque templated types collapsed to ZST/unparameterized structs.
    if Regex::new(r"(?i)--opaque-type\b").unwrap().is_match(&script)
        && Regex::new(r"(?i)\btemplate\s*<").unwrap().is_match(&input)
        && Regex::new(r"size_of::<\w+>\(\)\s*-\s*1usize")
            .unwrap()
            .is_match(&gen)
    {
        return vec![Finding::with_sub(
            "incomplete",
            "inc.missing_generic",
            "mid",
            "opaque templated type collapsed to unparameterized ZST",
            "opaque-type + template + size_of == 1",
            "INC",
            "Missing Generic Argument",
        )];
    }
    Vec::new()
}

fn looks_like_missing_generic(err: &str) -> bool {
    let arity = Regex::new(
        r"(?i)(wrong number of type arguments|error\[E0107\]|expected \d+ type argument|missing generics|missing a type parameter)",
    )
    .unwrap();
    arity.is_match(err)
}

fn looks_like_missing_generic_case(case: &Case, err: &str) -> bool {
    if looks_like_missing_generic(err) {
        return true;
    }
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let script = case.read_text(&["reproduce.sh"]);
    let has_template = Regex::new(r"(?i)\btemplate\s*<")
        .unwrap()
        .is_match(&input)
        || err.to_ascii_lowercase().contains("template");
    if !has_template {
        return false;
    }
    // Template context: missing short/type-parameter-like names (incl. single letters).
    Regex::new(r"cannot find type `([A-Za-z_][A-Za-z0-9_]{0,12})`")
        .unwrap()
        .captures_iter(err)
        .any(|c| {
            let n = &c[1];
            n.len() <= 8
                && (n.len() == 1
                    || n.chars().all(|ch| ch.is_ascii_uppercase() || ch == '_')
                    || matches!(
                        n,
                        "temp" | "type" | "value" | "ptr" | "compare" | "Compare" | "_Traits"
                            | "_CharT" | "_Tp"
                    ))
        })
        || (Regex::new(r"(?i)--opaque-type\b").unwrap().is_match(&script)
            && Regex::new(r"(?i)template\s*<")
                .unwrap()
                .is_match(&input)
            && case
                .read_generated_rs()
                .contains("size_of::<")
            && Regex::new(r"size_of::<\w+>\(\)\s*-\s*1usize")
                .unwrap()
                .is_match(&case.read_generated_rs()))
}

fn missing_wrapper(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let mut out = Vec::new();

    // Union field needing ManuallyDrop / MaybeUninit wrapper.
    if Regex::new(
        r"(?i)(ManuallyDrop|error\[E0740\]|field must implement `Copy` or be wrapped)",
    )
    .unwrap()
    .is_match(&err)
    {
        let line = first_matching_line(&err, |ln| {
            ln.contains("ManuallyDrop") || ln.contains("E0740") || ln.contains("wrapped")
        });
        return vec![Finding::with_sub(
            "incomplete",
            "inc.missing_wrapper",
            "high",
            "Union field missing ManuallyDrop/Copy wrapper",
            truncate(line, 240),
            "INC",
            "Missing Wrapper",
        )];
    }

    let unstable = Regex::new(
        r"(?i)(ptr_metadata|from_raw_parts|to_raw_parts|use of unstable library feature)",
    )
    .unwrap();
    if unstable.is_match(&err) {
        let line = first_matching_line(&err, |ln| unstable.is_match(ln));
        out.push(Finding::with_sub(
            "incomplete",
            "inc.missing_wrapper",
            "mid",
            "Likely missing safe wrapper / unstable raw parts API usage",
            truncate(line, 240),
            "INC",
            "Missing Wrapper",
        ));
        return out;
    }

    // Flexible array style without ManuallyDrop/MaybeUninit helpers is a weak signal.
    if gen.contains("from_raw_parts") && !gen.contains("ManuallyDrop") && !gen.contains("MaybeUninit")
    {
        out.push(Finding::with_sub(
            "incomplete",
            "inc.missing_wrapper",
            "low",
            "Uses ptr raw-parts without ManuallyDrop/MaybeUninit wrapper helpers",
            "from_raw_parts without ManuallyDrop/MaybeUninit",
            "INC",
            "Missing Wrapper",
        ));
    }
    out
}

fn missing_attribute(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let mut out = Vec::new();

    let re = Regex::new(
        r"(?i)(must be annotated with|missing.*#\[repr|consider adding.*#\[repr|#\[must_use\])",
    )
    .unwrap();
    if re.is_match(&err) {
        let line = first_matching_line(&err, |ln| re.is_match(ln));
        out.push(Finding::with_sub(
            "incomplete",
            "inc.missing_attribute",
            "mid",
            "Missing attribute evidence in compiler log",
            truncate(line, 240),
            "INC",
            "Missing Attribute",
        ));
        return out;
    }

    // `#pragma pack` in input: either packed repr missing, or packed types vanished
    // into unrelated system headers (no input type names in generated).
    if Regex::new(r"(?i)#\s*pragma\s+pack\s*\(\s*1\s*\)")
        .unwrap()
        .is_match(&input)
        && !gen.trim().is_empty()
    {
        let input_types: Vec<String> = Regex::new(r"(?m)\b(?:struct|typedef\s+struct)\s*\{[^}]*\}\s*([A-Za-z_][A-Za-z0-9_]*)")
            .unwrap()
            .captures_iter(&input)
            .map(|c| c[1].to_string())
            .chain(
                Regex::new(r"(?m)\btypedef\s+struct\s+([A-Za-z_][A-Za-z0-9_]*)")
                    .unwrap()
                    .captures_iter(&input)
                    .map(|c| c[1].to_string()),
            )
            .collect();
        // Also `} first_t;` style already covered; add plain `struct Foo`.
        let mut names = input_types;
        for caps in Regex::new(r"(?m)\bstruct\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{")
            .unwrap()
            .captures_iter(&input)
        {
            names.push(caps[1].to_string());
        }
        // `} first_t;` after typedef struct {
        for caps in Regex::new(r"\}\s*([A-Za-z_][A-Za-z0-9_]*)\s*;")
            .unwrap()
            .captures_iter(&input)
        {
            names.push(caps[1].to_string());
        }
        names.sort();
        names.dedup();
        let any_input_type = names.iter().any(|n| gen.contains(n));
        let has_packed = Regex::new(r"#\[repr\([^\]]*packed")
            .unwrap()
            .is_match(&gen);
        // Partial pack: some input structs got packed, nested/sibling ones did not.
        let mut packed_count = 0usize;
        let mut unpacked_user = 0usize;
        for n in &names {
            let struct_re = Regex::new(&format!(
                r"(?s)#\[repr\([^\]]*\)\][^\{{]*pub struct {n}\s*\{{"
            ))
            .unwrap();
            if let Some(m) = struct_re.find(&gen) {
                let head = &gen[m.start()..m.end()];
                if head.contains("packed") {
                    packed_count += 1;
                } else {
                    unpacked_user += 1;
                }
            }
        }
        if (!has_packed && gen.contains("pub struct"))
            || (!names.is_empty() && !any_input_type)
            || (packed_count >= 1 && unpacked_user >= 1)
        {
            return vec![Finding::with_sub(
                "incomplete",
                "inc.missing_attribute",
                "high",
                "input uses #pragma pack(1) but generated lacks packed repr / packed types",
                "pragma pack without packed/user types",
                "INC",
                "Missing Attribute",
            )];
        }
    }

    // `__thread` / `thread_local` became plain `pub const` without #[thread_local].
    if Regex::new(r"(?i)(__thread|thread_local)\b")
        .unwrap()
        .is_match(&input)
        && !gen.trim().is_empty()
        && gen.contains("pub const ")
        && !gen.contains("thread_local")
        && !gen.contains("#[thread_local]")
    {
        return vec![Finding::with_sub(
            "incomplete",
            "inc.missing_attribute",
            "high",
            "thread_local/__thread input lowered to const without #[thread_local]",
            "missing thread_local attribute",
            "INC",
            "Missing Attribute",
        )];
    }

    // Only when generated still has user items but lost all #[repr] (empty/fail gen is other causes).
    if !rep.trim().is_empty() && !gen.trim().is_empty() {
        let rep_has_repr = rep.contains("#[repr");
        let gen_has_repr = gen.contains("#[repr");
        let gen_has_items = Regex::new(r"(?m)^\s*pub\s+(?:struct|enum|union)\s+")
            .unwrap()
            .is_match(&gen);
        if rep_has_repr && !gen_has_repr && gen_has_items {
            out.push(Finding::with_sub(
                "incomplete",
                "inc.missing_attribute",
                "mid",
                "reported bindings contain #[repr] but generated do not",
                "missing #[repr...] vs reported",
                "INC",
                "Missing Attribute",
            ));
        }
    }
    out
}

fn missing_constant(case: &Case) -> Vec<Finding> {
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let input = case.read_text(&["input.h", "input.hpp", "input"]);

    // `#define NAME` in input but no `pub const NAME` in generated.
    if !gen.trim().is_empty() && !input.trim().is_empty() {
        let def_re = Regex::new(r"(?m)^\s*#\s*define\s+([A-Za-z_][A-Za-z0-9_]*)\b").unwrap();
        let mut macros = Vec::new();
        for caps in def_re.captures_iter(&input) {
            let name = caps[1].to_string();
            // Skip header guards / include noise.
            if name.starts_with('_') && name.chars().filter(|c| *c == '_').count() >= 2 {
                continue;
            }
            if name.ends_with("_H") || name.ends_with("_HPP") {
                continue;
            }
            macros.push(name);
        }
        if macros.len() >= 2 {
            let missing: Vec<_> = macros
                .iter()
                .filter(|n| !gen.contains(&format!("pub const {n}")))
                .cloned()
                .collect();
            // Partial emission: some macros present, some missing.
            let present = macros.len() - missing.len();
            if present >= 1 && !missing.is_empty() {
                return vec![Finding::with_sub(
                    "incomplete",
                    "inc.missing_constant",
                    "high",
                    &format!(
                        "input #define `{}` missing as pub const in generated",
                        missing[0]
                    ),
                    format!("missing macros: {}", missing.join(",")),
                    "INC",
                    "Missing Constant Definition",
                )];
            }
        }
    }

    if gen.trim().is_empty() || rep.trim().is_empty() {
        return Vec::new();
    }
    let const_re =
        Regex::new(r"(?m)^\s*pub\s+const\s+([A-Za-z_][A-Za-z0-9_]*)\s*:").unwrap();
    let gen_text = gen.as_str();
    for caps in const_re.captures_iter(&rep) {
        let name = &caps[1];
        if name.starts_with("new_") || name.contains('(') {
            continue;
        }
        let needle = format!("pub const {name}");
        if !gen_text.contains(&needle) {
            return vec![Finding::with_sub(
                "incomplete",
                "inc.missing_constant",
                "mid",
                &format!("constant `{name}` present in reported but missing in generated"),
                format!("missing pub const {name}"),
                "INC",
                "Missing Constant Definition",
            )];
        }
    }
    Vec::new()
}

fn missing_alias(case: &Case) -> Vec<Finding> {
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let err = case.read_error_log();

    // Type missing in a module; compiler help suggests importing from elsewhere.
    if Regex::new(r"(?i)cannot find type `.+` in module")
        .unwrap()
        .is_match(&err)
        && err.contains("you can import it into scope")
    {
        let line = first_matching_line(&err, |ln| ln.contains("cannot find type"));
        return vec![Finding::with_sub(
            "incomplete",
            "inc.missing_alias",
            "mid",
            "Type missing in expected module (alias/re-export likely misplaced)",
            truncate(line, 240),
            "INC",
            "Missing Alias Definition",
        )];
    }

    if gen.trim().is_empty() || rep.trim().is_empty() {
        return Vec::new();
    }

    let alias = Regex::new(r"(?m)^\s*pub\s+type\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap();
    let mut missing_aliases = Vec::new();
    for caps in alias.captures_iter(&rep) {
        let name = caps[1].to_string();
        if name.starts_with("__") || name.contains("bindgen") {
            continue;
        }
        let needle = format!("pub type {name}");
        // Accept type alias, opaque empty enum, or same-name struct/union.
        let present = gen.contains(&needle)
            || Regex::new(&format!(
                r"(?m)^\s*pub\s+(?:enum|struct|union)\s+{name}\b"
            ))
            .unwrap()
            .is_match(&gen);
        if !present {
            missing_aliases.push(name);
        }
    }
    // Require a sparse miss (1–2 aliases) so wholesale version drift is not Alias.
    if missing_aliases.len() == 1
        || (missing_aliases.len() == 2 && alias.captures_iter(&rep).count() <= 4)
    {
        let name = &missing_aliases[0];
        return vec![Finding::with_sub(
            "incomplete",
            "inc.missing_alias",
            "mid",
            &format!("type alias `{name}` present in reported but missing in generated"),
            format!("missing pub type {name}"),
            "INC",
            "Missing Alias Definition",
        )];
    }

    // Reported has opaque `pub enum Name {}` alias; generated lacks both enum and type.
    let opaque = Regex::new(r"(?m)^\s*pub\s+enum\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{\s*\}").unwrap();
    for caps in opaque.captures_iter(&rep) {
        let name = &caps[1];
        let has_ty = Regex::new(&format!(r"(?m)^\s*pub\s+type\s+{name}\b"))
            .unwrap()
            .is_match(&gen);
        let has_en = Regex::new(&format!(r"(?m)^\s*pub\s+enum\s+{name}\b"))
            .unwrap()
            .is_match(&gen);
        if !has_ty && !has_en {
            return vec![Finding::with_sub(
                "incomplete",
                "inc.missing_alias",
                "mid",
                &format!("opaque alias enum `{name}` missing in generated"),
                format!("missing enum/type {name}"),
                "INC",
                "Missing Alias Definition",
            )];
        }
    }

    // cxx-namespaces `using X = ns::X` should yield a root alias; if enum class
    // collapsed to integer type-only, also flag Missing Alias.
    let script = case.read_text(&["reproduce.sh"]);
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    if Regex::new(r"(?i)--enable-cxx-namespaces")
        .unwrap()
        .is_match(&script)
        && using_decl_mirrors_ns(&input)
        && Regex::new(r"(?m)\benum\s+class\b")
            .unwrap()
            .is_match(&input)
        && Regex::new(r"(?m)^\s*pub\s+type\s+\w+\s*=\s*::std::os::raw::c_(?:int|uint)\s*;")
            .unwrap()
            .is_match(&gen)
        && !Regex::new(r"(?m)^\s*pub\s+enum\s+")
            .unwrap()
            .is_match(&gen)
    {
        return vec![Finding::with_sub(
            "incomplete",
            "inc.missing_alias",
            "mid",
            "using-decl alias under cxx-namespaces lost distinct enum type",
            "using X = ns::X with enum class → integer alias only",
            "INC",
            "Missing Alias Definition",
        )];
    }

    // `pub use ...::Name` re-export in reported missing in generated.
    let reexport = Regex::new(r"(?m)^\s*pub\s+use\s+([^;]+);").unwrap();
    for caps in reexport.captures_iter(&rep) {
        let path = caps[1].trim();
        if !gen.contains(path) && !gen.contains(&format!("pub use {path}")) {
            let name = path.rsplit("::").next().unwrap_or(path);
            return vec![Finding::with_sub(
                "incomplete",
                "inc.missing_alias",
                "low",
                &format!("re-export `{name}` present in reported but missing in generated"),
                truncate(path, 240),
                "INC",
                "Missing Alias Definition",
            )];
        }
    }
    Vec::new()
}

fn using_decl_mirrors_ns(input: &str) -> bool {
    let re = Regex::new(r"(?m)^\s*using\s+([A-Za-z_][A-Za-z0-9_]*)\s*=\s*([\w:]+)\s*;").unwrap();
    for caps in re.captures_iter(input) {
        let left = &caps[1];
        let right = caps[2].trim();
        if right.ends_with(&format!("::{left}")) || right == left {
            return true;
        }
    }
    false
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
