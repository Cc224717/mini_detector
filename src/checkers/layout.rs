use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct LayoutChecker;

impl Checker for LayoutChecker {
    fn name(&self) -> &'static str {
        "layout"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let err = case.read_text(&["error_message.txt"]);
        let mut findings = Vec::new();

        if !err.trim().is_empty() {
            let size_fail =
                Regex::new(r"(?i)(Size of[: ]|size_of|left: `\d+`.+right: `\d+`.+Size of)")
                    .unwrap();
            let align_fail = Regex::new(r"(?i)(Alignment of|align_of)").unwrap();
            let offset_fail = Regex::new(r"(?i)(Offset of field|offset_of!)").unwrap();
            let layout_test =
                Regex::new(r"(?i)bindgen_test_layout_.+FAILED|Calculated wrong layout").unwrap();

            if size_fail.is_match(&err) || err.contains("Size of:") {
                let line = first_matching_line(&err, |ln| ln.contains("Size") || ln.contains("size"));
                findings.push(Finding::new(
                    self.name(),
                    "mem.size_mismatch",
                    "high",
                    "Layout size mismatch evidence in error log",
                    truncate(line, 240),
                    "MEM",
                ));
            }
            if align_fail.is_match(&err) && err.contains("Alignment") {
                let line =
                    first_matching_line(&err, |ln| ln.contains("Align") || ln.contains("align"));
                findings.push(Finding::new(
                    self.name(),
                    "mem.align_mismatch",
                    "high",
                    "Layout alignment mismatch evidence in error log",
                    truncate(line, 240),
                    "MEM",
                ));
            }
            if offset_fail.is_match(&err) {
                let line =
                    first_matching_line(&err, |ln| ln.contains("Offset") || ln.contains("offset"));
                findings.push(Finding::new(
                    self.name(),
                    "mem.offset_mismatch",
                    "high",
                    "Field offset mismatch evidence in error log",
                    truncate(line, 240),
                    "MEM",
                ));
            }
            if findings.is_empty() {
                if let Some(_) = layout_test.find(&err) {
                    let line = first_matching_line(&err, |ln| layout_test.is_match(ln));
                    findings.push(Finding::new(
                        self.name(),
                        "mem.layout_test_failed",
                        "high",
                        "bindgen layout test failed",
                        truncate(line, 240),
                        "MEM",
                    ));
                }
            }
        }

        if findings.is_empty() {
            let gen = case.read_text(&["generated_bindings.rs"]);
            let layout_assert = Regex::new(
                r#"\["(Size of|Alignment of|Offset of field:)[^"]+"\]\[::std::mem::(size_of|align_of|offset_of!)"#,
            )
            .unwrap();
            if layout_assert.is_match(&gen) && case.cause_high.contains("MEM") {
                findings.push(Finding::new(
                    self.name(),
                    "mem.layout_asserts_present",
                    "low",
                    "Case labelled MEM and bindings contain layout asserts (no failing log — live re-run needed)",
                    "found size_of/align_of/offset_of layout assert pattern",
                    "MEM",
                ));
            }
        }

        findings
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
