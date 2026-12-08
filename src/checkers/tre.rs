use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct TreChecker;

impl Checker for TreChecker {
    fn name(&self) -> &'static str {
        "tre"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let text = case.read_error_log();
        let script = case.read_text(&["reproduce.sh"]);
        let gen = case.read_generated_rs();
        let input = case.read_text(&["input.h", "input.hpp", "input"]);

        let panic_re = Regex::new(
            r"(?i)(thread '.+' panicked|panicked at|assertion failed|RUST_BACKTRACE)",
        )
        .unwrap();
        // Word-ish: "stack overflow" / "stack-overflow" / "stack-overflows".
        let stack_overflow_re =
            Regex::new(r"(?i)\bstack[- ]overflows?\b").unwrap();
        let segv_re =
            Regex::new(r"(?i)(SIGSEGV|segmentation fault|signal:\s*11|invalid memory reference)")
                .unwrap();
        let layout_test =
            Regex::new(r"bindgen_test_layout_|Size of:|Calculated wrong layout").unwrap();

        let mut findings = Vec::new();
        let layout_test_panic = layout_test.is_match(&text);

        if !text.trim().is_empty() && panic_re.is_match(&text) && !layout_test_panic {
            let line = first_matching_line(&text, |ln| panic_re.is_match(ln));
            findings.push(Finding::with_sub(
                self.name(),
                "tre.panic",
                "high",
                "Found panic / assertion failure evidence",
                truncate(line, 240),
                "TRE",
                "Panic",
            ));
        }
        if !text.trim().is_empty()
            && stack_overflow_re.is_match(&text)
            && !layout_test_panic
            && !findings.iter().any(|f| f.sub_cause_hint == "Panic")
        {
            let line = first_matching_line(&text, |ln| stack_overflow_re.is_match(ln));
            findings.push(Finding::with_sub(
                self.name(),
                "tre.panic",
                "high",
                "Found stack overflow evidence",
                truncate(line, 240),
                "TRE",
                "Panic",
            ));
        }
        if !text.trim().is_empty() && segv_re.is_match(&text) {
            // cxx tiny-output crashes are usually labelled Infinite Loop in IT1, not SIGSEGV.
            let cxxish = Regex::new(r"(?i)(--enable-cxx-namespaces|-x\s*c\+\+|std=c\+\+)")
                .unwrap()
                .is_match(&script);
            if !(cxxish && gen.len() < 800) {
                let line = first_matching_line(&text, |ln| segv_re.is_match(ln));
                findings.push(Finding::with_sub(
                    self.name(),
                    "tre.segfault",
                    "high",
                    "Found segfault / SIGSEGV evidence",
                    truncate(line, 240),
                    "TRE",
                    "SIGSEGV",
                ));
            }
        }

        // Offline Panic seeds with empty logs.
        if findings.is_empty() {
            // C typedef-fn + extern symbol emitted with Itanium C++ mangling.
            let cxx_script = Regex::new(r"(?i)(-x\s*c\+\+|std=c\+\+)")
                .unwrap()
                .is_match(&script);
            if !cxx_script
                && Regex::new(r"(?m)^\s*typedef\s+\w+\s*\([^;]+\)\s*;")
                    .unwrap()
                    .is_match(&input)
                && Regex::new(r#"link_name\s*=\s*"[^"]*__Z\d"#)
                    .unwrap()
                    .is_match(&gen)
            {
                findings.push(Finding::with_sub(
                    self.name(),
                    "tre.panic",
                    "mid",
                    "C typedef/extern symbol got C++ Itanium mangling (panic-class seed)",
                    "typedef-fn + __Z mangled link_name without -x c++",
                    "TRE",
                    "Panic",
                ));
            }

            // Recursive union field of the same type under anonymous namespaces,
            // with empty/missing generated output (bindgen abort/panic seed).
            // (regex crate has no backrefs — scan manually.)
            let mut recursive_union = false;
            let union_re = Regex::new(r"union\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{").unwrap();
            for caps in union_re.captures_iter(&input) {
                let name = &caps[1];
                if let Some(m) = caps.get(0) {
                    let after = &input[m.end()..];
                    let end = after.find('}').unwrap_or(after.len().min(200));
                    let body = &after[..end];
                    if Regex::new(&format!(r"\b{name}\b")).unwrap().is_match(body) {
                        recursive_union = true;
                        break;
                    }
                }
            }
            if recursive_union
                && input.contains("namespace")
                && (gen.trim().is_empty() || !case.has_any(&["generated_bindings.rs"]))
            {
                findings.push(Finding::with_sub(
                    self.name(),
                    "tre.panic",
                    "mid",
                    "Recursive union in anonymous namespace with empty generation",
                    "recursive union + empty gen",
                    "TRE",
                    "Panic",
                ));
            }
        }
        findings
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
